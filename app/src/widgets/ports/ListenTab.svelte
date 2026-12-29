<script lang="ts">
  // The Listening on this PC tab: every TCP port waiting for connections
  // and UDP port bound, with its address and the program (and services)
  // that own it. Filter by port or program; refresh on demand.
  import { keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { listening, matchesFilter, programText, type ListeningPort } from './ports';

  const t = text.ports;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let ports: ListeningPort[] | undefined = $state();
  let failed = $state(false);
  let loading = $state(false);
  let filter = $state('');
  let show: 'both' | 'tcp' | 'udp' = $state('both');
  keep('ports.filter', () => filter, (kept) => (filter = kept));
  keep('ports.show', () => show, (kept) => (show = kept), oneOf('both', 'tcp', 'udp'));

  const connected = $derived(service.status?.state === 'connected');
  const shown = $derived(
    (ports ?? []).filter(
      (p) => (show === 'both' || p.protocol === show) && matchesFilter(p, filter),
    ),
  );

  async function refresh() {
    loading = true;
    try {
      ports = await listening(client);
      failed = false;
    } catch {
      failed = true;
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (connected) refresh();
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="tab">
  <div class="row">
    <input
      class="grow"
      type="search"
      aria-label={t.filter}
      placeholder={t.filterHint}
      bind:value={filter}
    />
    <div class="select show">
      <select aria-label={t.show} bind:value={show}>
        <option value="both">{t.both}</option>
        <option value="tcp">TCP</option>
        <option value="udp">UDP</option>
      </select>
      {@render chevron()}
    </div>
    <button
      class="icon"
      aria-label={t.refresh}
      title={t.refresh}
      disabled={!connected || loading}
      onclick={refresh}
    >
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.6-6.4"></path><path d="M21 4v5h-5"></path></svg>
    </button>
  </div>

  {#if failed}
    <p class="error" role="alert">{t.listenFailed}</p>
  {:else if ports === undefined}
    <p class="empty">{t.loadingListening}</p>
  {:else if shown.length === 0}
    <p class="empty">{t.noneMatch}</p>
  {:else}
    <ul class="ports" aria-label={t.listeningPorts} id="{id}-list">
      {#each shown as port, i (`${port.protocol}|${port.address}|${port.port}|${port.pid}|${i}`)}
        {@const program = programText(port)}
        <li class="port-row">
          <span class="port">{port.port}</span>
          <span class="proto">{port.protocol.toUpperCase()}</span>
          <span class="address" title={port.address}>{port.address}</span>
          <span class="program" title={`${program} (PID ${port.pid})`}>{program}</span>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="footer" aria-live="polite">
    {#if ports}
      <span>{t.listeningCount(shown.length, ports.length)}</span>
    {/if}
  </div>
</div>

<style>
  .tab {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .show {
    width: 110px;
    flex: none;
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
  input {
    padding: 0 8px;
  }
  .icon {
    width: 30px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    cursor: pointer;
    flex: none;
  }
  .icon:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .error {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
  .empty {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
    flex: 1;
  }
  .ports {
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
  .port-row {
    height: 30px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 10px;
    border-radius: 6px;
    background: var(--ctrl);
    flex: none;
  }
  .port {
    width: 40px;
    font: 600 12.5px 'JetBrains Mono', Consolas, monospace;
    flex: none;
  }
  .proto {
    width: 30px;
    font: 11.5px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
    flex: none;
  }
  .address {
    width: 92px;
    font: 11.5px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: none;
  }
  .program {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .footer {
    min-height: 18px;
    display: flex;
    align-items: center;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
    font-size: 11.5px;
    color: var(--sub);
    flex: none;
  }
</style>
