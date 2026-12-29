<script lang="ts">
  // Speed Test, "Test to a server": runs iperf3 from this PC through the
  // service and follows it second by second.
  import { onMount } from 'svelte';
  import { keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { bytes } from '../traffic/traffic';
  import SecondsChart from './SecondsChart.svelte';
  import {
    DEFAULT_PORT,
    isRunning,
    onChanged,
    runTest,
    speed,
    speedState,
    speedText,
    stopTest,
    type Protocol,
    type Test,
  } from './speed';

  const t = text.speed;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let test: Test | null = $state(null);
  let server = $state('');
  let port = $state(String(DEFAULT_PORT));
  let protocol: Protocol = $state('tcp');
  let seconds = $state(10);
  let streams = $state(4);
  let reverse = $state(false);
  let problem: string | undefined = $state();
  let note: string | undefined = $state();
  /** Whether the settings are the user's own, not to be filled in from the latest test. */
  let filled = keep(
    'speed.client',
    () => ({ server, port, protocol, seconds, streams, reverse }),
    (kept) => ({ server, port, protocol, seconds, streams, reverse } = kept),
  );

  const connected = $derived(service.status?.state === 'connected');
  const running = $derived(isRunning(test));
  const shown = $derived.by(() => {
    if (!test) return null;
    if (test.average_bps !== null) return { ...speed(test.average_bps), what: t.average };
    const last = test.per_second.at(-1);
    return last === undefined ? null : { ...speed(last), what: t.now };
  });
  const chartLabel = $derived.by(() => {
    const values = test?.per_second ?? [];
    if (values.length === 0) return t.chartEmpty;
    return t.chart(values.length, speedText(Math.max(...values)));
  });

  function show(next: Test | null) {
    test = next;
    if (next && !filled) {
      // Start from the settings of the latest test.
      filled = true;
      server = next.request.server;
      port = String(next.request.port);
      protocol = next.request.protocol;
      seconds = next.request.seconds;
      streams = next.request.streams;
      reverse = next.request.reverse;
    }
  }

  async function run() {
    problem = undefined;
    note = undefined;
    const portNumber = Number(port);
    if (!server.trim()) {
      problem = t.needServer;
      return;
    }
    if (!Number.isInteger(portNumber) || portNumber < 1 || portNumber > 65535) {
      problem = t.badPort;
      return;
    }
    filled = true;
    try {
      const state = await runTest(client, {
        server: server.trim(),
        port: portNumber,
        protocol,
        seconds,
        streams,
        reverse,
      });
      test = state.test;
    } catch (reason) {
      problem = t.runProblem(reason instanceof ServiceError ? reason.code : '');
    }
  }

  async function stop() {
    try {
      test = (await stopTest(client)).test;
    } catch {
      // The next change from the service shows where it is.
    }
  }

  function resultText(done: Test): string {
    const r = done.request;
    const parts = [
      t.copyHead(r.server, r.port, r.protocol.toUpperCase(), r.seconds, r.streams, r.reverse),
      `${speedText(done.average_bps ?? 0)} ${t.average}`,
    ];
    if (done.sent_bytes !== null) parts.push(t.sent(bytes(done.sent_bytes)));
    if (done.retransmits !== null) parts.push(t.retransmits(done.retransmits));
    if (done.lost_percent !== null) parts.push(t.lost(done.lost_percent));
    return parts.join(', ');
  }

  async function copy() {
    if (test?.status !== 'done') return;
    await navigator.clipboard.writeText(resultText(test));
    note = t.copied;
  }

  onMount(() => onChanged(client, (state) => show(state.test)));

  $effect(() => {
    if (!connected) return;
    speedState(client).then(
      (state) => show(state.test),
      () => {},
    );
  });
</script>

<div class="client">
  <div class="row">
    <div class="field grow">
      <label for="{id}-server">{t.server}</label>
      <input id="{id}-server" class="mono" bind:value={server} disabled={running} />
    </div>
    <div class="field port">
      <label for="{id}-port">{t.port}</label>
      <input id="{id}-port" class="mono" inputmode="numeric" bind:value={port} disabled={running} />
    </div>
  </div>

  <div class="row">
    <div class="field small">
      <label for="{id}-protocol">{t.protocol}</label>
      <select id="{id}-protocol" bind:value={protocol} disabled={running}>
        <option value="tcp">TCP</option>
        <option value="udp">UDP</option>
      </select>
    </div>
    <div class="field small">
      <label for="{id}-time">{t.time}</label>
      <select id="{id}-time" bind:value={seconds} disabled={running}>
        {#each [10, 30, 60] as choice (choice)}
          <option value={choice}>{choice} s</option>
        {/each}
      </select>
    </div>
    <div class="field small">
      <label for="{id}-streams">{t.streams}</label>
      <select id="{id}-streams" bind:value={streams} disabled={running}>
        {#each [1, 4, 8] as choice (choice)}
          <option value={choice}>{choice}</option>
        {/each}
      </select>
    </div>
  </div>

  <button class="toggle" aria-pressed={reverse} disabled={running} onclick={() => (reverse = !reverse)}>
    <span class="toggle-text">{t.reverse}</span>
    <span class="track" class:on={reverse}><span class="knob"></span></span>
  </button>

  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}

  {#if test}
    <div class="result">
      {#if shown}
        <span class="big">{shown.value}</span>
        <span class="unit">{shown.unit} {shown.what}</span>
      {:else}
        <span class="unit">{t.connecting}</span>
      {/if}
      <span class="spacer"></span>
      <span class="badge {test.status}">{t.status[test.status]}</span>
    </div>
    <SecondsChart values={test.per_second} seconds={test.request.seconds} label={chartLabel} />
    {#if test.status === 'failed'}
      <p class="problem" role="alert">{test.error ?? t.failed}</p>
    {:else}
      <div class="details">
        {#if test.sent_bytes !== null}<span>{t.sent(bytes(test.sent_bytes))}</span>{/if}
        {#if test.retransmits !== null}<span>{t.retransmits(test.retransmits)}</span>{/if}
        {#if test.lost_percent !== null}<span>{t.lost(test.lost_percent)}</span>{/if}
        {#if test.jitter_ms !== null}<span>{t.jitter(test.jitter_ms)}</span>{/if}
        <span>{t.streamCount(test.request.streams)}</span>
      </div>
    {/if}
  {/if}

  <div class="footer">
    {#if running}
      <button class="button primary" onclick={stop}>{t.stop}</button>
    {:else}
      <button class="button primary" onclick={run}>
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M7 5l12 7-12 7z"></path></svg>
        {test ? t.runAgain : t.run}
      </button>
    {/if}
    <button class="button" disabled={test?.status !== 'done'} onclick={copy}>
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"></rect><path d="M5 15V5a2 2 0 0 1 2-2h10"></path></svg>
      {t.copy}
    </button>
    <span class="note" role="status">{note ?? ''}</span>
  </div>
</div>

<style>
  .client {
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
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .grow {
    flex: 1;
  }
  .port {
    width: 64px;
  }
  .small {
    width: 72px;
  }
  label {
    font-size: 11px;
    color: var(--sub);
  }
  input,
  select {
    width: 100%;
    height: 30px;
    box-sizing: border-box;
    padding: 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 4px 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .toggle-text {
    flex: 1;
    font-size: 12.5px;
  }
  .track {
    position: relative;
    flex: none;
    width: 40px;
    height: 20px;
    box-sizing: border-box;
    border-radius: 10px;
    border: 1px solid var(--ctrl-line);
  }
  .track.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .knob {
    position: absolute;
    top: 4px;
    left: 4px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--ctrl-line);
  }
  .track.on .knob {
    left: 24px;
    background: var(--on-accent);
  }
  .problem {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
  .result {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }
  .big {
    font: 600 30px 'JetBrains Mono', Consolas, monospace;
  }
  .unit {
    font-size: 12.5px;
    color: var(--sub);
  }
  .spacer {
    flex: 1;
  }
  .badge {
    padding: 1px 8px;
    border-radius: 10px;
    background: var(--soft);
    color: var(--accent-text);
    font-size: 11px;
    font-weight: 600;
  }
  .badge.done {
    background: var(--ok-soft);
    color: var(--ok-text);
  }
  .badge.failed {
    background: var(--bad-soft);
    color: var(--bad-text);
  }
  .badge.stopped {
    background: var(--plain-soft);
    color: var(--sub);
  }
  .details {
    display: flex;
    gap: 14px;
    font-size: 11.5px;
    color: var(--sub);
  }
  .footer {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
  }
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
  }
  .button.primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .note {
    flex: 1;
    text-align: right;
    font-size: 11.5px;
    color: var(--ok-text);
  }
</style>
