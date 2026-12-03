<script lang="ts">
  // The Syslog widget: turn the receiver on UDP 514 on or off, pick the
  // adapter it listens on, and watch messages arrive live (newest first).
  // The receiver runs in the MaTools Service, so it keeps going while this
  // widget is closed; opening it again shows what came in meanwhile.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import {
    formatTime,
    onSyslogMessage,
    severityTone,
    startSyslog,
    stopSyslog,
    syslogMessages,
    syslogState,
    type SyslogMessage,
    type SyslogState,
  } from './syslog';

  /** As many as the service keeps. */
  const KEEP = 5000;
  /** Rows drawn at once; the rest stay in memory for filters and saving. */
  const SHOWN = 300;

  const t = text.syslog;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let adapters: Adapter[] = $state([]);
  let receiver: SyslogState | undefined = $state();
  let messages: SyslogMessage[] = $state([]);
  let pickedId: string | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  /** The adapter shown: the running one, else the technician's pick, else the remembered one, else the first that reaches a network. */
  const chosenId = $derived.by(() => {
    const known = (id: string | null | undefined) =>
      id && adapters.some((a) => a.id === id) ? id : undefined;
    if (receiver?.running) return known(receiver.adapter_id) ?? receiver.adapter_id ?? undefined;
    return (
      known(pickedId) ??
      known(receiver?.adapter_id) ??
      (adapters.find((a) => a.connected && a.gateway) ?? adapters.find((a) => a.connected) ?? adapters[0])
        ?.id
    );
  });
  const shown = $derived(messages.slice(-SHOWN).reverse());
  const devices = $derived(new Set(messages.map((m) => m.device)).size);

  function adapterLabel(adapter: Adapter): string {
    const address = adapter.addresses[0]?.address;
    return address ? `${adapter.name} – ${address}` : adapter.name;
  }

  function add(message: SyslogMessage) {
    const last = messages[messages.length - 1];
    if (last && message.id <= last.id) return;
    messages.push(message);
    if (messages.length > KEEP) messages.splice(0, messages.length - KEEP);
  }

  function failed(reason: unknown) {
    const code = reason instanceof ServiceError ? reason.code : 'other';
    error = t.errors[code] ?? t.errors.other;
  }

  async function run(change: () => Promise<SyslogState>) {
    busy = true;
    error = undefined;
    try {
      receiver = await change();
    } catch (reason) {
      failed(reason);
    } finally {
      busy = false;
    }
  }

  function toggle() {
    if (!receiver) return;
    if (receiver.running) run(() => stopSyslog(client));
    else if (chosenId) {
      const adapterId = chosenId;
      run(() => startSyslog(client, adapterId));
    }
  }

  function pick(event: Event) {
    const next = (event.currentTarget as HTMLSelectElement).value;
    pickedId = next;
    // Moving a running receiver restarts it on the new address.
    if (receiver?.running && next !== receiver.adapter_id) run(() => startSyslog(client, next));
  }

  function refreshState() {
    syslogState(client).then(
      (next) => (receiver = next),
      () => {},
    );
  }

  onMount(() => {
    const stops = [
      onSyslogMessage(client, add),
      onAdaptersChanged(client, (next) => (adapters = next)),
      client.onServerChanged((server) => {
        if (server === 'syslog') refreshState();
      }),
    ];
    return () => stops.forEach((stop) => stop());
  });

  $effect(() => {
    if (!connected) return;
    readAdapters(client).then(
      (next) => (adapters = next),
      () => {},
    );
    refreshState();
    syslogMessages(client).then(
      (received) => {
        // Anything that arrived as an event meanwhile is in the reply too.
        messages = received.slice(-KEEP);
      },
      () => {},
    );
  });
</script>

<div class="syslog">
  <div class="top">
    <div class="select">
      <label for="{id}-adapter" class="visually-hidden">{t.adapter}</label>
      <select
        id="{id}-adapter"
        value={chosenId}
        onchange={pick}
        disabled={busy || adapters.length === 0}
      >
        {#if adapters.length === 0}
          <option value="">{t.noAdapters}</option>
        {/if}
        {#each adapters as adapter (adapter.id)}
          <option value={adapter.id}>{adapterLabel(adapter)}</option>
        {/each}
      </select>
      <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
    </div>
    <button
      class="switch"
      aria-label={t.receiver}
      aria-pressed={receiver?.running ?? false}
      disabled={!receiver || busy || !service.canChange || (!receiver.running && !chosenId)}
      onclick={toggle}
    >
      <span aria-hidden="true">{t.port}</span>
      <span class="track" class:on={receiver?.running}><span class="knob"></span></span>
    </button>
  </div>
  <p class="status" class:on={receiver?.running}>
    {#if receiver?.running && receiver.address}
      <span class="dot" aria-hidden="true"></span>{t.listening(receiver.address)}
    {:else if receiver}
      {t.stopped}
    {/if}
  </p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="list" role="log" aria-label={t.messages}>
    {#each shown as message, index (message.id)}
      <div class="row" class:alt={index % 2 === 0}>
        <div class="line">
          <span class="time">{formatTime(message.received_at)}</span>
          <span class="device" title={message.from}>{message.device}</span>
          <span class="badge {severityTone(message.severity)}">{t.severities[message.severity]}</span>
        </div>
        <span class="text" title={message.text}>{message.text}</span>
      </div>
    {:else}
      <p class="empty">{receiver?.running ? t.waiting : t.off}</p>
    {/each}
  </div>

  <p class="count">{t.count(messages.length, devices)}</p>
</div>

<style>
  .syslog {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: none;
  }
  .select {
    position: relative;
    flex: 1;
    min-width: 0;
    color: var(--sub);
  }
  .select svg {
    position: absolute;
    right: 10px;
    top: 10px;
    pointer-events: none;
  }
  select {
    width: 100%;
    height: 30px;
    appearance: none;
    box-sizing: border-box;
    padding: 0 28px 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font-family: inherit;
    font-size: 12.5px;
  }
  .switch {
    height: 28px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 4px;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    flex: none;
  }
  .switch:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .track {
    position: relative;
    width: 36px;
    height: 18px;
    box-sizing: border-box;
    border-radius: 9px;
    border: 1px solid var(--ctrl-line);
  }
  .track.on {
    border-color: var(--accent);
    background: var(--accent);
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
  .status {
    margin: 0;
    min-height: 16px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--sub);
    flex: none;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
  }
  .error {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
    flex: none;
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 6px;
    border-radius: 4px;
  }
  .row.alt {
    background: var(--row-alt);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .time {
    font: 11px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
    flex: none;
  }
  .device {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .badge {
    padding: 1px 8px;
    border-radius: 10px;
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
    flex: none;
  }
  .badge.bad {
    background: var(--bad-soft);
    color: var(--bad-text);
  }
  .badge.warn {
    background: var(--warn-soft);
    color: var(--warn-text);
  }
  .badge.notice {
    background: var(--soft);
    color: var(--accent-text);
  }
  .badge.plain {
    background: var(--plain-soft);
    color: var(--sub);
  }
  .text {
    font: 11.5px 'JetBrains Mono', Consolas, monospace;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .empty {
    margin: auto 16px;
    text-align: center;
    font-size: 12px;
    color: var(--sub);
  }
  .count {
    margin: 0;
    font-size: 11.5px;
    color: var(--sub);
    text-align: right;
    flex: none;
  }
</style>
