<script lang="ts">
  // The large IP Scanner widget: what to scan (addresses, ranges, CIDR
  // blocks or this subnet), which ports to try and how many addresses at
  // once, Scan/Stop, and the devices as they are found. The scan runs in
  // the MaTools Service and keeps going while this widget is closed.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import {
    DEFAULT_CONCURRENCY,
    DEFAULT_PORTS,
    MAX_CONCURRENCY,
    formatPorts,
    formatTime,
    onScanEvents,
    parsePorts,
    scanState,
    startScan,
    stopScan,
    subnets,
    withDevice,
    type ScanState,
  } from './scanner';

  const t = text.scanner;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let adapters: Adapter[] = $state([]);
  let scan: ScanState | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();
  let targetDraft: string | undefined = $state();
  let portsDraft: string | undefined = $state();
  let concurrencyDraft: number | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const running = $derived(scan?.running ?? false);
  const canChange = $derived(service.canChange && !busy && scan !== undefined);
  const blocks = $derived(subnets(adapters));
  const target = $derived(targetDraft ?? scan?.settings?.target ?? blocks[0]?.block ?? '');
  const ports = $derived(portsDraft ?? formatPorts(scan?.settings?.ports ?? DEFAULT_PORTS));
  const concurrency = $derived(
    concurrencyDraft ?? scan?.settings?.concurrency ?? DEFAULT_CONCURRENCY,
  );
  const progress = $derived(scan?.progress);
  const status = $derived.by(() => {
    if (!scan || !progress || scan.started_at === null) return undefined;
    const [checked, total] = [count(progress.checked), count(progress.total)];
    if (scan.running) return t.scanning(checked, total, progress.found);
    if (scan.stopped) return t.stopped(checked, total, progress.found);
    return t.done(total, progress.found);
  });

  /** `1,234`, or `≈1.84e+19` for counts too large to read. */
  function count(n: number): string {
    return n < 1e15 ? n.toLocaleString('en-US') : `≈${n.toExponential(2)}`;
  }

  function failed(reason: unknown) {
    const code = reason instanceof ServiceError ? reason.code : 'other';
    error = t.errors[code] ?? t.errors.other;
  }

  async function toggle() {
    error = undefined;
    let request: () => Promise<ScanState>;
    if (running) {
      request = () => stopScan(client);
    } else {
      const parsed = parsePorts(ports);
      if (parsed === null) {
        error = t.errors.invalid_ports;
        return;
      }
      if (!Number.isInteger(concurrency) || concurrency < 1 || concurrency > MAX_CONCURRENCY) {
        error = t.errors.invalid_concurrency;
        return;
      }
      request = () => startScan(client, { target, ports: parsed, concurrency });
    }
    busy = true;
    try {
      scan = await request();
      targetDraft = portsDraft = concurrencyDraft = undefined;
    } catch (reason) {
      failed(reason);
    } finally {
      busy = false;
    }
  }

  function refresh() {
    scanState(client).then(
      (next) => (scan = next),
      () => {},
    );
    readAdapters(client).then(
      (next) => (adapters = next),
      () => {},
    );
  }

  onMount(() => {
    const stops = [
      onScanEvents(client, {
        changed: (next) => (scan = next),
        found: (device) => {
          if (scan) scan = { ...scan, devices: withDevice(scan.devices, device) };
        },
        progress: (next) => {
          if (scan) scan = { ...scan, progress: next };
        },
      }),
      onAdaptersChanged(client, (next) => (adapters = next)),
    ];
    return () => stops.forEach((stop) => stop());
  });

  $effect(() => {
    if (connected) refresh();
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="scanner">
  <div class="block">
    <label for="{id}-target" class="caption">{t.target}</label>
    <div class="row">
      <input
        id="{id}-target"
        class="grow mono"
        title={t.targetHint}
        placeholder="192.168.1.0/24"
        value={target}
        disabled={!canChange || running}
        oninput={(event) => (targetDraft = event.currentTarget.value)}
        onkeydown={(event) => event.key === 'Enter' && !running && toggle()}
      />
      <div class="select subnet">
        <select
          aria-label={t.thisSubnet}
          value=""
          disabled={!canChange || running || blocks.length === 0}
          onchange={(event) => {
            if (event.currentTarget.value) targetDraft = event.currentTarget.value;
            event.currentTarget.value = '';
          }}
        >
          <option value="">{t.thisSubnet}</option>
          {#each blocks as subnet (subnet.name + subnet.block)}
            <option value={subnet.block}>{t.subnetOption(subnet.name, subnet.block)}</option>
          {/each}
        </select>
        {@render chevron()}
      </div>
    </div>
    <div class="row">
      <div class="field grow">
        <label for="{id}-ports" class="caption">{t.ports}</label>
        <input
          id="{id}-ports"
          class="mono"
          title={t.portsHint}
          value={ports}
          disabled={!canChange || running}
          oninput={(event) => (portsDraft = event.currentTarget.value)}
        />
      </div>
      <div class="field at-once">
        <label for="{id}-concurrency" class="caption">{t.concurrency}</label>
        <input
          id="{id}-concurrency"
          type="number"
          min="1"
          max={MAX_CONCURRENCY}
          title={t.concurrencyHint}
          value={concurrency}
          disabled={!canChange || running}
          oninput={(event) => (concurrencyDraft = event.currentTarget.valueAsNumber)}
        />
      </div>
    </div>
    <div class="row">
      <button
        class="primary"
        class:stop={running}
        disabled={!canChange || (!running && target.trim() === '')}
        onclick={toggle}>{running ? t.stop : t.scan}</button
      >
      {#if status}
        <p class="status" aria-live="polite">{status}</p>
      {/if}
    </div>
    {#if running && progress}
      <span
        class="bar"
        role="progressbar"
        aria-label={t.progressLabel}
        aria-valuemin="0"
        aria-valuemax={progress.total}
        aria-valuenow={progress.checked}
        ><span style:width="{progress.total ? (100 * progress.checked) / progress.total : 0}%"
        ></span></span
      >
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </div>

  <h3 class="caption">{t.devices}</h3>
  {#if (scan?.devices.length ?? 0) === 0}
    <p class="empty">
      {scan?.started_at == null ? t.noScan : running ? t.noDevicesYet : t.noDevices}
    </p>
  {:else}
    <ul class="devices" aria-label={t.devices}>
      {#each scan?.devices ?? [] as device (device.address)}
        <li class="device">
          <span class="what">
            <span class="line">
              <span class="address">{device.address}</span>
              <span class="name" title={device.hostname ?? undefined}
                >{device.hostname ?? t.missing}</span
              >
            </span>
            <span class="sub" title={device.vendor ?? undefined}
              >{device.mac ?? t.missing} · {device.vendor ?? t.missing} · {formatTime(
                device.response_ms,
              )}</span
            >
            <span class="sub" title={device.web_title ?? undefined}
              >{t.openPorts(
                device.open_ports.length ? device.open_ports.join(', ') : t.missing,
              )} · {t.page(device.web_title ?? t.missing)}</span
            >
          </span>
          <span class="by" title={t.foundByHint[device.found_by]}
            >{t.foundBy[device.found_by]}</span
          >
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .scanner {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: none;
  }
  .caption {
    margin: 0;
    font-size: 11px;
    font-weight: 400;
    color: var(--sub);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .at-once {
    width: 76px;
    flex: none;
  }
  .select {
    position: relative;
    color: var(--sub);
  }
  .select svg {
    position: absolute;
    right: 10px;
    top: 10px;
    pointer-events: none;
  }
  .subnet {
    width: 118px;
    flex: none;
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
    padding: 0 28px 0 8px;
  }
  input {
    padding: 0 8px;
  }
  input:disabled,
  select:disabled {
    opacity: 0.6;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace !important;
  }
  .primary {
    height: 30px;
    min-width: 76px;
    padding: 0 16px;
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
  .primary.stop {
    border-color: var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
  }
  .primary:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .status {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .bar {
    display: block;
    height: 4px;
    border-radius: 2px;
    background: var(--ctrl-border);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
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
  }
  .devices {
    list-style: none;
    margin: -6px 0 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    border: 1px solid var(--ctrl-border);
    border-radius: 6px;
  }
  .device {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--ctrl-border);
  }
  .device:last-child {
    border-bottom: 0;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .line {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .address {
    font-family: 'JetBrains Mono', Consolas, monospace;
    font-size: 12.5px;
    font-weight: 600;
    flex: none;
  }
  .name {
    font-size: 12px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sub {
    font-size: 11px;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .by {
    font-size: 10.5px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 8px;
    background: var(--ctrl);
    border: 1px solid var(--ctrl-border);
    color: var(--sub);
    flex: none;
  }
</style>
