<script lang="ts">
  // The large IP Config widget: pick an adapter, see its link and address
  // settings, kept live by the service's adapters-changed events.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import {
    adapters as readAdapters,
    formatSpeed,
    maskFromPrefix,
    onAdaptersChanged,
    type Adapter,
  } from './adapters';

  const t = text.ipConfig;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  /** `undefined` until the service first answers. */
  let adapters: Adapter[] | undefined = $state();
  let failed = $state(false);
  let chosenId: string | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const chosen = $derived(adapters?.find((a) => a.id === chosenId) ?? adapters?.[0]);
  const main = $derived(chosen?.addresses[0]);
  const link = $derived(
    chosen?.connected
      ? `${t.connected} · ${chosen.speed_bps ? formatSpeed(chosen.speed_bps) : '—'}`
      : `${t.disconnected} · ${t.noLink}`,
  );
  const isStatic = $derived(chosen ? !chosen.dhcp : false);
  const dnsAutomatic = $derived(chosen ? chosen.dhcp && chosen.dns_automatic : false);

  function show(next: Adapter[]) {
    adapters = next;
    failed = false;
    // Keep the adapter the technician picked while it exists. Start on the
    // one that reaches a network (link and a gateway), not a virtual switch.
    if (!next.some((a) => a.id === chosenId)) {
      chosenId = (
        next.find((a) => a.connected && a.gateway) ??
        next.find((a) => a.connected) ??
        next[0]
      )?.id;
    }
  }

  onMount(() => onAdaptersChanged(client, show));

  // Ask again each time the service (re)connects.
  $effect(() => {
    if (!connected) return;
    readAdapters(client).then(show, (error) => {
      if (!(error instanceof ServiceError && error.code === 'not_running')) failed = true;
    });
  });
</script>

{#if adapters === undefined}
  {#if failed}
    <p class="note" role="alert">{t.unavailable}</p>
  {:else if connected}
    <p class="note" role="status">{t.loading}</p>
  {/if}
{:else if adapters.length === 0 || !chosen}
  <p class="note" role="status">{t.noAdapters}</p>
{:else}
  <div class="adapter">
    <label for="{id}-adapter" class="visually-hidden">{t.adapter}</label>
    <div class="select">
      <select id="{id}-adapter" bind:value={chosenId}>
        {#each adapters as adapter (adapter.id)}
          <option value={adapter.id}>{t.adapterOption(adapter.name, adapter.description)}</option>
        {/each}
      </select>
      <svg
        aria-hidden="true"
        width="12"
        height="12"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2.4"
        stroke-linecap="round"
        stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg
      >
    </div>
    <div class="live" role="status">
      <span class="dot" class:ok={chosen.connected} aria-hidden="true"></span>
      <span>{link}</span>
      {#if main}
        <span aria-hidden="true">·</span>
        <span class="mono strong">{main.address}/{main.prefix}</span>
      {/if}
      <span class="badge">{chosen.dhcp ? t.dhcpBadge : t.staticBadge}</span>
    </div>
    {#if chosen.mac}
      <div class="mac">
        <span>{t.mac}</span>
        <span class="mono">{chosen.mac}</span>
      </div>
    {/if}
  </div>

  <div class="segments" role="group" aria-label={t.addressMode}>
    <button class:on={!isStatic} aria-pressed={!isStatic} disabled>{t.dhcp}</button>
    <button class:on={isStatic} aria-pressed={isStatic} disabled>{t.static}</button>
  </div>

  <div class="fields">
    <div class="field" class:off={!isStatic}>
      <label for="{id}-ip">{t.ipAddress}</label>
      <input id="{id}-ip" value={main?.address ?? ''} disabled={!isStatic} readonly />
    </div>
    <div class="field" class:off={!isStatic}>
      <label for="{id}-mask">{t.mask}</label>
      <input
        id="{id}-mask"
        value={main ? maskFromPrefix(main.prefix) : ''}
        disabled={!isStatic}
        readonly
      />
    </div>
    <div class="field" class:off={!isStatic}>
      <label for="{id}-gw">{t.gateway}</label>
      <input
        id="{id}-gw"
        value={chosen.gateway ?? ''}
        placeholder={t.none}
        disabled={!isStatic}
        readonly
      />
    </div>
    <div class="field" class:off={isStatic}>
      <label for="{id}-dns-auto">{t.dns}</label>
      <button id="{id}-dns-auto" class="toggle" aria-pressed={dnsAutomatic} disabled>
        <span class="track" class:on={dnsAutomatic}><span class="knob"></span></span>
        {dnsAutomatic ? t.dnsAutomatic : t.dnsManual}
      </button>
    </div>
    <div class="field" class:off={dnsAutomatic}>
      <label for="{id}-dns1">{t.preferredDns}</label>
      <input
        id="{id}-dns1"
        value={chosen.dns[0] ?? ''}
        placeholder={t.none}
        disabled={dnsAutomatic}
        readonly
      />
    </div>
    <div class="field" class:off={dnsAutomatic}>
      <label for="{id}-dns2">{t.alternateDns}</label>
      <input
        id="{id}-dns2"
        value={chosen.dns[1] ?? ''}
        placeholder={t.optional}
        disabled={dnsAutomatic}
        readonly
      />
    </div>
  </div>
{/if}

<style>
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  .adapter {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .select {
    position: relative;
    color: var(--sub);
  }
  .select svg {
    position: absolute;
    right: 11px;
    top: 10px;
    pointer-events: none;
  }
  select {
    width: 100%;
    height: 32px;
    appearance: none;
    box-sizing: border-box;
    padding: 0 32px 0 10px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font-family: inherit;
    font-size: 13px;
    font-weight: 600;
  }
  .live,
  .mac {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--sub);
    min-height: 18px;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--off);
  }
  .dot.ok {
    background: var(--ok);
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .strong {
    color: var(--text);
  }
  .badge {
    margin-left: auto;
    padding: 1px 8px;
    border-radius: 10px;
    background: var(--soft);
    color: var(--accent-text);
    font-weight: 600;
    font-size: 11px;
  }
  .segments {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px;
    padding: 3px;
    border-radius: 6px;
    background: var(--seg);
  }
  .segments button {
    height: 28px;
    border: 0;
    border-radius: 4px;
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    background: transparent;
    color: var(--sub);
  }
  .segments button.on {
    background: var(--seg-on);
    color: var(--text);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.12);
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    column-gap: 10px;
    row-gap: 8px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .field.off {
    opacity: 0.55;
  }
  .field label {
    font-size: 11px;
    color: var(--sub);
  }
  input {
    height: 30px;
    min-width: 0;
    box-sizing: border-box;
    padding: 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font: 13px 'JetBrains Mono', Consolas, monospace;
  }
  .toggle {
    height: 30px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .track {
    position: relative;
    flex: none;
    width: 36px;
    height: 18px;
    box-sizing: border-box;
    border-radius: 9px;
    border: 1px solid var(--ctrl-line);
  }
  .track.on {
    background: var(--accent);
    border-color: var(--accent);
  }
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--ctrl-line);
  }
  .track.on .knob {
    left: 21px;
    background: var(--on-accent);
  }
</style>
