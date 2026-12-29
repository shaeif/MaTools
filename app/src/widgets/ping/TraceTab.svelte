<script lang="ts">
  // The Traceroute tab: trace a target with a hop limit and see each hop's
  // address, name and time; hops that don't answer show as no reply.
  import { onMount } from 'svelte';
  import { isNumber, isText, keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { formatMs } from './ping';
  import {
    MAX_HOPS_CHOICES,
    onTraceChanged,
    startTrace,
    stopTrace,
    traceState,
    traceText,
    type TraceState,
  } from './trace';

  const t = text.ping;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let trace: TraceState | undefined = $state();
  let draft: string | undefined = $state();
  let maxHops: number | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();
  let copied = $state(false);
  keep('ping.trace-target', () => draft ?? trace?.target ?? undefined, (kept) => (draft = kept), isText);
  keep('ping.trace-hops', () => maxHops, (kept) => (maxHops = kept), isNumber);

  const connected = $derived(service.status?.state === 'connected');
  const running = $derived(trace?.running ?? false);
  const canChange = $derived(service.canChange && !busy && trace !== undefined);
  const target = $derived(draft ?? trace?.target ?? '');
  const hops = $derived(maxHops ?? trace?.max_hops ?? 30);
  const status = $derived.by(() => {
    if (!trace?.target) return undefined;
    if (trace.running) return t.tracing;
    if (trace.reached) return t.reached(trace.hops.length);
    if (trace.hops.length >= trace.max_hops) return t.notReached(trace.max_hops);
    return t.traceStopped(trace.hops.length);
  });

  async function toggle() {
    busy = true;
    error = undefined;
    try {
      trace = running ? await stopTrace(client) : await startTrace(client, target.trim(), hops);
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      error = t.errors[code] ?? t.errors.other;
    } finally {
      busy = false;
    }
  }

  async function copy() {
    if (!trace) return;
    await navigator.clipboard.writeText(traceText(trace));
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }

  onMount(() => onTraceChanged(client, (next) => (trace = next)));

  $effect(() => {
    if (connected)
      traceState(client).then(
        (next) => (trace = next),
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
      <label for="{id}-to" class="caption">{t.traceTo}</label>
      <input
        id="{id}-to"
        class="mono"
        placeholder={t.targetHint}
        value={target}
        disabled={!canChange || running}
        oninput={(event) => (draft = event.currentTarget.value)}
        onkeydown={(event) => event.key === 'Enter' && !running && target.trim() && toggle()}
      />
    </div>
    <div class="field limit">
      <label for="{id}-hops" class="caption">{t.maxHops}</label>
      <div class="select">
        <select
          id="{id}-hops"
          value={hops}
          disabled={!canChange || running}
          onchange={(event) => (maxHops = Number(event.currentTarget.value))}
        >
          {#each MAX_HOPS_CHOICES as choice (choice)}
            <option value={choice}>{choice}</option>
          {/each}
        </select>
        {@render chevron()}
      </div>
    </div>
    <button
      class="primary"
      disabled={!canChange || (!running && !target.trim())}
      onclick={toggle}
    >
      {#if running}
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="1.5"></rect></svg>
        {t.stopTrace}
      {:else}
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><path d="M7 5l12 7-12 7z"></path></svg>
        {t.trace}
      {/if}
    </button>
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if (trace?.hops.length ?? 0) === 0}
    <p class="empty">{running ? t.tracing : t.noTrace}</p>
  {:else}
    <ol class="hops" aria-label={t.hops}>
      {#each trace?.hops ?? [] as hop (hop.ttl)}
        <li class="hop" class:silent={!hop.address}>
          <span class="ttl">{hop.ttl}</span>
          <span class="address">{hop.address ?? '*'}</span>
          <span class="name" title={hop.name ?? undefined}
            >{hop.address ? (hop.name ?? '') : t.noReply}</span
          >
          <span class="time">{formatMs(hop.time_ms)}</span>
        </li>
      {/each}
    </ol>
  {/if}

  <div class="footer">
    {#if status}
      <span class="status" class:ok={trace?.reached} aria-live="polite">
        <span class="dot" aria-hidden="true"></span>
        {status}
      </span>
    {/if}
    <button
      class="button"
      disabled={(trace?.hops.length ?? 0) === 0}
      onclick={copy}>{copied ? t.copied : t.copyTrace}</button
    >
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
  .limit {
    width: 84px;
    flex: none;
  }
  .caption {
    font-size: 11px;
    color: var(--sub);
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
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace !important;
  }
  .button,
  .primary {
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
  .button:disabled,
  .primary:disabled {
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
  ol.hops {
    width: auto;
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
  .hop {
    height: 30px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--ctrl);
    flex: none;
    font: 12.5px 'JetBrains Mono', Consolas, monospace;
  }
  .ttl {
    width: 18px;
    font-size: 12px;
    color: var(--sub);
    flex: none;
  }
  .address {
    width: 120px;
    overflow: hidden;
    text-overflow: ellipsis;
    flex: none;
  }
  .silent .address {
    color: var(--sub);
  }
  .name {
    flex: 1;
    min-width: 0;
    font: 12px 'Segoe UI Variable Text', 'Segoe UI', sans-serif;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .time {
    flex: none;
  }
  .footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
    flex: none;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--sub);
  }
  .status .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--off);
  }
  .status.ok .dot {
    background: var(--ok);
  }
  .footer .button {
    margin-left: auto;
  }
</style>
