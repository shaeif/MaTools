<script lang="ts">
  // The large IP Scanner widget: what to scan (addresses, ranges, CIDR
  // blocks or this subnet), which ports to try and how many addresses at
  // once, Scan/Stop, and the devices as they are found, with filters,
  // search, CSV export and IP conflicts flagged; and actions on a chosen
  // device. The scan runs in the MaTools Service and keeps going while this
  // widget is closed.
  import { onMount } from 'svelte';
  import { keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import { copyText, pingDevice, reserveDevice, wakeDevice, webPage } from './actions';
  import {
    DEFAULT_CONCURRENCY,
    DEFAULT_PORTS,
    MAX_CONCURRENCY,
    csvName,
    formatPorts,
    formatTime,
    onScanEvents,
    parsePorts,
    scanState,
    startScan,
    stopScan,
    subnets,
    toCsv,
    visibleRows,
    withDevice,
    type Device,
    type Filters,
    type ScanState,
  } from './scanner';

  const t = text.scanner;
  const client = useServiceClient();
  const service = useServiceState();
  const window = useWidgetWindow();
  const id = $props.id();

  let adapters: Adapter[] = $state([]);
  let scan: ScanState | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();
  let targetDraft: string | undefined = $state();
  let portsDraft: string | undefined = $state();
  let concurrencyDraft: number | undefined = $state();
  let filters: Filters = $state({
    aliveOnly: true,
    openPorts: false,
    unknownVendor: false,
    search: '',
  });
  keep('scanner.filters', () => filters, (kept) => (filters = kept));
  let exported: string | undefined = $state();
  /** The chosen device's address. */
  let selected: string | undefined = $state();
  let acting = $state(false);
  let actionNote: { text: string; ok: boolean } | undefined = $state();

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
  const rows = $derived(scan ? visibleRows(scan, filters) : []);
  const chosen = $derived(scan?.devices.find((d) => d.address === selected));
  const empty = $derived.by(() => {
    if (scan?.started_at == null) return t.noScan;
    if (scan.devices.length > 0 || !filters.aliveOnly) return t.noMatches;
    return running ? t.noDevicesYet : t.noDevices;
  });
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

  async function exportCsv() {
    exported = undefined;
    try {
      const path = await window.saveFile({
        name: csvName(new Date()),
        filter: t.csvFilter,
        extension: 'csv',
        contents: toCsv(rows),
      });
      if (path) exported = t.saved(path);
    } catch {
      exported = t.saveFailed;
    }
  }

  function choose(device: Device) {
    selected = selected === device.address ? undefined : device.address;
    actionNote = undefined;
  }

  /** Runs an action on the chosen device and says how it went. */
  async function act(action: (device: Device) => Promise<string>) {
    if (!chosen) return;
    acting = true;
    actionNote = undefined;
    try {
      actionNote = { text: await action(chosen), ok: true };
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      const detail = reason instanceof ServiceError ? reason.detail : '';
      actionNote = {
        text:
          code === 'invalid_settings' && detail
            ? t.actionErrors.invalid_settings + ` ${detail}`
            : (t.actionErrors[code] ?? t.actionErrors.other),
        ok: false,
      };
    } finally {
      acting = false;
    }
  }

  const actions = {
    browser: (device: Device) =>
      window
        .openDevice({ kind: 'browser', address: device.address, ...webPage(device) })
        .then(() => t.opened),
    ssh: (device: Device) =>
      window.openDevice({ kind: 'ssh', address: device.address }).then(() => t.opened),
    rdp: (device: Device) =>
      window.openDevice({ kind: 'rdp', address: device.address }).then(() => t.opened),
    ping: async (device: Device) => {
      await pingDevice(client, device);
      await window.openWidget('ping', 'large');
      return t.pinging(device.address);
    },
    wake: async (device: Device) => {
      await wakeDevice(client, device, adapters);
      return t.woke(device.hostname ?? device.address);
    },
    reserve: async (device: Device) => {
      await reserveDevice(client, device);
      return t.reserved(device.address, device.mac ?? '');
    },
    copy: async (device: Device) => {
      await navigator.clipboard.writeText(copyText(device));
      return t.copied;
    },
  };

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

  <div class="results-head">
    <h3 class="caption">{t.devices}</h3>
    <button class="link" disabled={rows.length === 0} onclick={exportCsv}>{t.exportCsv}</button>
  </div>
  <div class="filters">
    <input
      type="search"
      aria-label={t.search}
      placeholder={t.search}
      bind:value={filters.search}
    />
    <div class="row checks">
      <label class="check">
        <input type="checkbox" bind:checked={filters.aliveOnly} />
        <span>{t.aliveOnly}</span>
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={filters.openPorts} />
        <span>{t.hasOpenPorts}</span>
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={filters.unknownVendor} />
        <span>{t.unknownVendor}</span>
      </label>
    </div>
    {#if exported}
      <p class="note" role="status">{exported}</p>
    {/if}
    {#if !filters.aliveOnly && scan?.unanswered_capped}
      <p class="note">{t.unansweredCapped}</p>
    {/if}
  </div>
  {#if rows.length === 0}
    <p class="empty">{empty}</p>
  {:else}
    <ul class="devices" aria-label={t.devices}>
      {#each rows as row ('device' in row ? row.device.address : row.silent)}
        {#if 'device' in row}
          {@const device = row.device}
          <li
            class="device"
            class:conflict={device.other_macs.length > 0}
            class:chosen={device.address === selected}
          >
            <button
              class="pick"
              aria-pressed={device.address === selected}
              title={t.choose}
              onclick={() => choose(device)}
            >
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
              {#if device.other_macs.length > 0}
                <span class="warning" role="note">{t.conflict(device.other_macs.join(', '))}</span>
              {/if}
            </span>
            <span class="by" title={t.foundByHint[device.found_by]}
              >{t.foundBy[device.found_by]}</span
            >
            </button>
          </li>
        {:else}
          <li class="device silent">
            <span class="line">
              <span class="address">{row.silent}</span>
              <span class="name">{t.noAnswer}</span>
            </span>
          </li>
        {/if}
      {/each}
    </ul>
  {/if}
  {#if chosen}
    <div class="actions" role="group" aria-label={t.actionsFor(chosen.address)}>
      <span class="chosen-name"
        >{chosen.hostname ? `${chosen.hostname} · ${chosen.address}` : chosen.address}</span
      >
      <div class="buttons">
        <button class="small" disabled={acting} onclick={() => act(actions.browser)}
          >{t.browser}</button
        >
        <button class="small" disabled={acting} onclick={() => act(actions.ssh)}>{t.ssh}</button>
        <button class="small" disabled={acting} onclick={() => act(actions.rdp)}>{t.rdp}</button>
        <button
          class="small"
          disabled={acting || !service.canChange}
          onclick={() => act(actions.ping)}>{t.ping}</button
        >
        <button
          class="small"
          disabled={acting || !service.canChange || !chosen.mac}
          onclick={() => act(actions.wake)}>{t.wake}</button
        >
        <button
          class="small primary"
          disabled={acting || !service.canChange || !chosen.mac || chosen.address.includes(':')}
          onclick={() => act(actions.reserve)}>{t.reserve}</button
        >
        <button
          class="small"
          aria-label={t.copy}
          title={t.copy}
          disabled={acting}
          onclick={() => act(actions.copy)}
        >
          <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"></rect><path d="M5 15V5a2 2 0 0 1 2-2h10"></path></svg>
        </button>
      </div>
      {#if actionNote}
        <p class="action-note" class:bad={!actionNote.ok} role="status">{actionNote.text}</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .pick {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .device.chosen {
    outline: 1px solid var(--accent);
    outline-offset: -1px;
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border-radius: 6px;
    background: var(--soft, var(--ctrl));
    flex: none;
  }
  .chosen-name {
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .small {
    height: 26px;
    display: flex;
    align-items: center;
    padding: 0 8px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--card);
    color: var(--text);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .small.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .small:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .action-note {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .action-note.bad {
    color: var(--danger);
  }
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
  input:not([type='checkbox']) {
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
  input:not([type='checkbox']) {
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
  .results-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: -6px;
  }
  .link {
    border: 0;
    background: transparent;
    padding: 0;
    color: var(--accent-text);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .link:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .link:hover:not(:disabled) {
    text-decoration: underline;
  }
  .filters {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: none;
  }
  .checks {
    gap: 12px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    cursor: pointer;
  }
  .check input {
    width: 13px;
    height: 13px;
    margin: 0;
    padding: 0;
    accent-color: var(--accent);
  }
  .note {
    margin: 0;
    font-size: 11.5px;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .warning {
    font-size: 11px;
    font-weight: 600;
    color: var(--danger);
  }
  .conflict .address {
    color: var(--danger);
  }
  .silent .address,
  .silent .name {
    color: var(--sub);
    font-weight: 400;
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
