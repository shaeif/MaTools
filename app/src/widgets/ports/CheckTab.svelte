<script lang="ts">
  // The Check a port tab: a host, ports (lists and ranges) and TCP or UDP;
  // each port shows as open, closed or filtered with what it is. The check
  // runs in the MaTools Service.
  import { onMount } from 'svelte';
  import { isText, keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { parsePorts } from '../scanner/scanner';
  import {
    COMMON,
    MAX_PORTS,
    checkPorts,
    describeResult,
    onPortsChanged,
    portsState,
    stopCheck,
    withPorts,
    type PortCheckState,
    type Transport,
  } from './ports';

  const t = text.ports;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let check: PortCheckState | undefined = $state();
  let hostDraft: string | undefined = $state();
  let portsDraft: string | undefined = $state();
  let protocolDraft: Transport | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();
  keep('ports.host', () => hostDraft ?? check?.host ?? undefined, (kept) => (hostDraft = kept), isText);
  keep(
    'ports.ports',
    () => portsDraft ?? (check?.ports.length ? check.ports.join(', ') : undefined),
    (kept) => (portsDraft = kept),
    isText,
  );
  keep(
    'ports.protocol',
    () => protocolDraft ?? (check?.host ? check.protocol : undefined),
    (kept) => (protocolDraft = kept),
    oneOf('tcp', 'udp'),
  );

  const connected = $derived(service.status?.state === 'connected');
  const running = $derived(check?.running ?? false);
  const canChange = $derived(service.canChange && !busy && check !== undefined);
  const host = $derived(hostDraft ?? check?.host ?? '');
  const ports = $derived(portsDraft ?? (check?.ports.length ? check.ports.join(', ') : ''));
  const protocol = $derived(protocolDraft ?? check?.protocol ?? 'tcp');
  const status = $derived.by(() => {
    if (!check?.host) return undefined;
    const done = check.results.length;
    if (check.running) return t.checking(done, check.ports.length);
    const open = check.results.filter((r) => r.status === 'open').length;
    return check.results.length < check.ports.length
      ? t.stopped(done, check.ports.length, open)
      : t.done(done, open);
  });

  async function toggle() {
    error = undefined;
    let request: () => Promise<PortCheckState>;
    if (running) {
      request = () => stopCheck(client);
    } else {
      const parsed = parsePorts(ports);
      if (parsed === null || parsed.length === 0) {
        error = t.errors.invalid_ports;
        return;
      }
      if (parsed.length > MAX_PORTS) {
        error = t.errors.too_many;
        return;
      }
      request = () => checkPorts(client, host.trim(), parsed, protocol);
    }
    busy = true;
    try {
      check = await request();
      hostDraft = portsDraft = protocolDraft = undefined;
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      error = t.errors[code] ?? t.errors.other;
    } finally {
      busy = false;
    }
  }

  onMount(() => onPortsChanged(client, (next) => (check = next)));

  $effect(() => {
    if (connected)
      portsState(client).then(
        (next) => (check = next),
        () => {},
      );
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="tab">
  <div class="row">
    <div class="field grow">
      <label for="{id}-host" class="caption">{t.host}</label>
      <input
        id="{id}-host"
        class="mono"
        placeholder="192.168.1.20"
        value={host}
        disabled={!canChange || running}
        oninput={(event) => (hostDraft = event.currentTarget.value)}
        onkeydown={(event) => event.key === 'Enter' && !running && toggle()}
      />
    </div>
    <div class="field grow">
      <label for="{id}-ports" class="caption">{t.ports}</label>
      <input
        id="{id}-ports"
        class="mono"
        placeholder="80, 443, 3389"
        title={t.portsHint}
        value={ports}
        disabled={!canChange || running}
        oninput={(event) => (portsDraft = event.currentTarget.value)}
        onkeydown={(event) => event.key === 'Enter' && !running && toggle()}
      />
    </div>
    <div class="field protocol">
      <label for="{id}-protocol" class="caption">{t.protocol}</label>
      <div class="select">
        <select
          id="{id}-protocol"
          value={protocol}
          disabled={!canChange || running}
          onchange={(event) => (protocolDraft = event.currentTarget.value as Transport)}
        >
          <option value="tcp">TCP</option>
          <option value="udp">UDP</option>
        </select>
        {@render chevron()}
      </div>
    </div>
  </div>
  <div class="row center">
    <button
      class="primary"
      disabled={!canChange || (!running && (!host.trim() || !ports.trim()))}
      onclick={toggle}
    >
      {#if running}
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="1.5"></rect></svg>
        {t.stop}
      {:else}
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><path d="M7 5l12 7-12 7z"></path></svg>
        {t.check}
      {/if}
    </button>
    <span class="hint" aria-live="polite">{status ?? t.fromHere}</span>
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if (check?.results.length ?? 0) === 0}
    <p class="empty">{running ? t.checkingFirst : t.noCheck}</p>
  {:else}
    <ul class="results" aria-label={t.results}>
      {#each check?.results ?? [] as result (result.port)}
        {@const description = describeResult(result, check?.protocol ?? 'tcp')}
        <li class="result">
          <span class="port">{result.port}</span>
          <span class="badge {result.status}">{t.status[result.status]}</span>
          <span class="what" title={description}>{description}</span>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="footer">
    <span class="caption">{t.common}</span>
    {#each COMMON as group (group.name)}
      <button
        class="chip"
        disabled={!canChange || running}
        aria-label={t.addGroup(group.name, group.ports.join(', '))}
        onclick={() => (portsDraft = withPorts(ports, group.ports))}
        >{group.name} {group.ports.join(', ')}</button
      >
    {/each}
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
    align-items: flex-end;
    gap: 8px;
    flex: none;
  }
  .row.center {
    align-items: center;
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
  .protocol {
    width: 72px;
    flex: none;
  }
  .caption {
    font-size: 11px;
    color: var(--sub);
  }
  .hint {
    font-size: 11.5px;
    color: var(--sub);
    margin-left: auto;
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
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .primary {
    height: 30px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 14px;
    border-radius: 4px;
    border: 1px solid var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    flex: none;
  }
  button:disabled {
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
  .results {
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
  .result {
    height: 34px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 10px;
    border-radius: 6px;
    background: var(--ctrl);
    flex: none;
  }
  .port {
    width: 44px;
    font: 600 13px 'JetBrains Mono', Consolas, monospace;
    flex: none;
  }
  .badge {
    min-width: 52px;
    box-sizing: border-box;
    text-align: center;
    padding: 1px 8px;
    border-radius: 8px;
    font-size: 11px;
    font-weight: 600;
    flex: none;
  }
  .badge.open {
    background: color-mix(in srgb, var(--ok) 18%, transparent);
    color: var(--ok-text);
  }
  .badge.closed {
    background: var(--bad-soft);
    color: var(--bad-text);
  }
  .badge.filtered {
    background: var(--warn-soft);
    color: var(--warn-text);
  }
  .what {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .footer {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
    flex: none;
  }
  .chip {
    height: 24px;
    padding: 0 10px;
    border-radius: 12px;
    border: 1px solid var(--ctrl-border);
    background: var(--chip, var(--ctrl));
    color: var(--text);
    font: inherit;
    font-size: 11.5px;
    cursor: pointer;
  }
</style>
