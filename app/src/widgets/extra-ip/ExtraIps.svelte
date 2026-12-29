<script lang="ts">
  // The Extra IPs widget: more fixed addresses on an adapter whose main
  // address is fixed. The main address is locked here; IP Config changes it.
  import { onMount } from 'svelte';
  import { isText, keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import { parseIpv4, parseMask } from '../ip-config/form';
  import { addAddress, firstChoice, removeAddress, removeExtra } from './extraIps';

  const t = text.extraIp;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let list: Adapter[] | undefined = $state();
  let chosenId: string | undefined = $state();
  keep('extra-ip.adapter', () => chosenId, (kept) => (chosenId = kept), isText);
  let address = $state('');
  let mask = $state('24');
  let busy = $state(false);
  let error: string | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const adapter = $derived(list?.find((a) => a.id === chosenId) ?? firstChoice(list ?? []));
  const canChange = $derived(service.canChange && !busy && adapter !== undefined && !adapter.dhcp);
  const typed = $derived({ address: parseIpv4(address), prefix: parseMask(mask) });
  const extras = $derived(adapter ? adapter.addresses.length - 1 : 0);

  function optionText(a: Adapter): string {
    if (a.dhcp) return t.optionDhcp(a.name);
    const main = a.addresses[0];
    return main ? t.optionStatic(a.name, `${main.address}/${main.prefix}`) : a.name;
  }

  async function run(change: (adapterId: string) => Promise<Adapter[]>): Promise<boolean> {
    if (!adapter) return false;
    busy = true;
    error = undefined;
    try {
      list = await change(adapter.id);
      return true;
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      error = t.errors[code] ?? t.errors.other;
      return false;
    } finally {
      busy = false;
    }
  }

  async function add() {
    const { address: ip, prefix } = typed;
    if (ip === null || prefix === null) return;
    if (await run((adapterId) => addAddress(client, adapterId, ip, prefix))) address = '';
  }

  onMount(() => onAdaptersChanged(client, (next) => (list = next)));

  $effect(() => {
    if (!connected) return;
    readAdapters(client).then(
      (next) => (list = next),
      () => {},
    );
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="extra">
  <div class="field">
    <label for="{id}-adapter" class="caption">{t.interface}</label>
    <div class="select">
      <select
        id="{id}-adapter"
        class="bold"
        value={adapter?.id}
        disabled={!list || list.length === 0}
        onchange={(event) => {
          chosenId = event.currentTarget.value;
          error = undefined;
        }}
      >
        {#each list ?? [] as choice (choice.id)}
          <option value={choice.id}>{optionText(choice)}</option>
        {/each}
      </select>
      {@render chevron()}
    </div>
  </div>

  {#if adapter?.dhcp}
    <div class="note" role="note">
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2L12 3z"></path><path d="M12 10v5M12 18h.01"></path></svg>
      <span>{t.needsFixed(adapter.name)}</span>
    </div>
  {:else if adapter}
    <h3 class="label">{t.addresses}</h3>
    <ul class="addresses" aria-label={t.addresses}>
      {#each adapter.addresses as entry, index (entry.address)}
        <li class="row">
          <span class="ip">{entry.address}</span>
          <span class="prefix">/{entry.prefix}</span>
          <span class="what">{index === 0 ? t.main : t.extra}</span>
          {#if index === 0}
            <span class="lock" title={t.main} aria-label={t.mainLocked}>
              <svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="11" width="14" height="10" rx="2"></rect><path d="M8 11V7a4 4 0 0 1 8 0v4"></path></svg>
            </span>
          {:else}
            <button
              class="icon"
              disabled={!canChange}
              aria-label={t.remove(entry.address)}
              title={t.remove(entry.address)}
              onclick={() => run((adapterId) => removeAddress(client, adapterId, entry.address))}
            >
              <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"></path></svg>
            </button>
          {/if}
        </li>
      {/each}
    </ul>

    <form
      class="add"
      onsubmit={(event) => {
        event.preventDefault();
        add();
      }}
    >
      <div class="field grow">
        <label for="{id}-ip" class="caption">{t.addIp}</label>
        <input id="{id}-ip" class="mono" placeholder="172.16.0.250" bind:value={address} disabled={!canChange} />
      </div>
      <div class="field mask">
        <label for="{id}-mask" class="caption">{t.mask}</label>
        <input id="{id}-mask" class="mono" bind:value={mask} disabled={!canChange} />
      </div>
      <button
        class="primary"
        type="submit"
        disabled={!canChange || typed.address === null || typed.prefix === null}
      >
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round"><path d="M12 5v14M5 12h14"></path></svg>{t.add}
      </button>
    </form>
    {#if (address.trim() && typed.address === null) || typed.prefix === null}
      <p class="hint">{typed.prefix === null ? t.badMask : t.badAddress}</p>
    {/if}

    <div class="note">
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2L12 3z"></path><path d="M12 10v5M12 18h.01"></path></svg>
      <span>{t.kept}</span>
    </div>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if adapter && !adapter.dhcp}
    <div class="footer">
      <button
        class="button"
        disabled={!canChange || extras === 0}
        onclick={() => run((adapterId) => removeExtra(client, adapterId))}
      >
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"></path></svg>{t.removeAll}
      </button>
    </div>
  {/if}
</div>

<style>
  .extra {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .mask {
    width: 110px;
    flex: none;
  }
  .caption {
    font-size: 11px;
    color: var(--sub);
  }
  .label {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .select {
    position: relative;
    color: var(--sub);
  }
  .select svg {
    position: absolute;
    right: 8px;
    top: 10px;
    pointer-events: none;
  }
  select,
  input {
    width: 100%;
    height: 30px;
    box-sizing: border-box;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font-family: inherit;
    font-size: 12.5px;
  }
  select {
    appearance: none;
    padding: 0 22px 0 8px;
  }
  select.bold {
    font-weight: 600;
  }
  input {
    padding: 0 8px;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .addresses {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row {
    height: 36px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 6px;
    border-radius: 4px;
    flex: none;
  }
  .row:nth-child(odd) {
    background: var(--row-alt);
  }
  .ip {
    font: 600 13px 'JetBrains Mono', Consolas, monospace;
  }
  .prefix {
    font: 12.5px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
  }
  .what {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .lock {
    width: 26px;
    display: flex;
    justify-content: center;
    color: var(--sub);
  }
  .icon {
    width: 26px;
    height: 26px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--sub);
    cursor: pointer;
  }
  .icon:hover:not(:disabled) {
    background: var(--hover);
    color: var(--text);
  }
  .add {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    margin: 0;
  }
  .primary,
  .button {
    height: 30px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
    flex: none;
  }
  .primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .hint {
    margin: -4px 0 0;
    font-size: 11.5px;
    color: var(--danger);
  }
  .note {
    display: flex;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 4px;
    background: var(--soft);
    color: var(--accent-text);
    font-size: 12px;
  }
  .note svg {
    flex: none;
    margin-top: 1px;
  }
  .error {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
  .footer {
    margin-top: auto;
    display: flex;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
  }
</style>
