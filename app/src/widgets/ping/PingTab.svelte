<script lang="ts">
  // The Ping tab: add targets, choose how often they are pinged, and watch
  // each one's latency graph, average and loss. Pinging runs in the MaTools
  // Service, so it keeps going while this widget is closed.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { PingLive } from './live.svelte';
  import {
    INTERVALS,
    addTarget,
    ago,
    failing,
    formatInterval,
    formatMs,
    lossPercent,
    removeTarget,
    resultsText,
    setInterval,
    setRunning,
    type PingState,
  } from './ping';
  import Sparkline from './Sparkline.svelte';

  const t = text.ping;
  const client = useServiceClient();
  const service = useServiceState();
  const live = new PingLive(client);
  const id = $props.id();

  let draft = $state('');
  let busy = $state(false);
  let error: string | undefined = $state();
  let copied = $state(false);
  let now = $state(Date.now());

  const connected = $derived(service.status?.state === 'connected');
  const pings = $derived(live.state);
  const canChange = $derived(service.canChange && !busy && pings !== undefined);
  const running = $derived(pings?.running ?? false);
  const sent = $derived(pings?.targets.reduce((sum, target) => sum + target.sent, 0) ?? 0);
  const started = $derived(
    pings && pings.targets.length > 0
      ? Math.min(...pings.targets.map((target) => target.started_at))
      : undefined,
  );
  const intervals = $derived(
    pings && !INTERVALS.includes(pings.interval_ms) ? [...INTERVALS, pings.interval_ms] : INTERVALS,
  );

  async function run(change: () => Promise<PingState>): Promise<boolean> {
    busy = true;
    error = undefined;
    try {
      live.state = await change();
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
    const target = draft.trim();
    if (!target) return;
    if (await run(() => addTarget(client, target))) draft = '';
  }

  async function copy() {
    if (!pings) return;
    await navigator.clipboard.writeText(resultsText(pings));
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }

  onMount(() => {
    const stop = live.listen();
    const tick = window.setInterval(() => (now = Date.now()), 30_000);
    return () => {
      stop();
      window.clearInterval(tick);
    };
  });

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="tab">
  <div class="row add">
    <div class="field grow">
      <label for="{id}-target" class="caption">{t.addTarget}</label>
      <input
        id="{id}-target"
        class="mono"
        placeholder={t.targetHint}
        bind:value={draft}
        disabled={!canChange}
        onkeydown={(event) => event.key === 'Enter' && add()}
      />
    </div>
    <div class="field every">
      <label for="{id}-every" class="caption">{t.every}</label>
      <div class="select">
        <select
          id="{id}-every"
          value={pings?.interval_ms ?? 1000}
          disabled={!canChange}
          onchange={(event) => {
            const value = Number(event.currentTarget.value);
            run(() => setInterval(client, value));
          }}
        >
          {#each intervals as interval (interval)}
            <option value={interval}>{formatInterval(interval)}</option>
          {/each}
        </select>
        {@render chevron()}
      </div>
    </div>
    <button class="button" disabled={!canChange || !draft.trim()} onclick={add}>
      <svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M12 5v14M5 12h14"></path></svg>
      {t.add}
    </button>
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if (pings?.targets.length ?? 0) === 0}
    <p class="empty">{t.noTargets}</p>
  {:else}
    <ul class="targets" aria-label={t.targets}>
      {#each pings?.targets ?? [] as target (target.id)}
        {@const loss = lossPercent(target)}
        {@const bad = failing(target)}
        <li class="target">
          <span class="dot" class:ok={running && target.sent > 0 && !bad} class:bad={running && bad}
          ></span>
          <span class="name">
            <span class="title" title={target.target}>{target.target}</span>
            {#if target.address !== target.target}
              <span class="address">{target.address}</span>
            {/if}
          </span>
          <Sparkline
            values={target.history}
            width={90}
            height={24}
            label={t.trend(target.target)}
            {bad}
          />
          <span class="numbers">
            <span class="average" title={t.averageHint}>{formatMs(target.average_ms)}</span>
            <span class="loss" class:bad>{t.loss(loss === null ? '–' : `${loss}%`)}</span>
          </span>
          <button
            class="remove"
            aria-label={t.remove(target.target)}
            title={t.remove(target.target)}
            disabled={!canChange}
            onclick={() => run(() => removeTarget(client, target.id))}
          >
            <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"></path></svg>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="footer">
    <button
      class="primary"
      disabled={!canChange || (pings?.targets.length ?? 0) === 0}
      onclick={() => run(() => setRunning(client, !running))}
    >
      {#if running}
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="5" width="4" height="14" rx="1"></rect><rect x="14" y="5" width="4" height="14" rx="1"></rect></svg>
        {t.stopAll}
      {:else}
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><path d="M7 5l12 7-12 7z"></path></svg>
        {t.startAll}
      {/if}
    </button>
    <button
      class="button"
      disabled={(pings?.targets.length ?? 0) === 0}
      onclick={copy}>{copied ? t.copied : t.copy}</button
    >
    <span class="summary">
      {#if started !== undefined}
        {t.summary(sent, ago(started, now))}
      {/if}
    </span>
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
  .every {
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
  .targets {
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
  .target {
    height: 46px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--ctrl);
    flex: none;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--off);
    flex: none;
  }
  .dot.ok {
    background: var(--ok);
  }
  .dot.bad {
    background: var(--danger);
  }
  .name {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title {
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .address {
    font: 11.5px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
  }
  .numbers {
    width: 58px;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    flex: none;
  }
  .average {
    font: 12.5px 'JetBrains Mono', Consolas, monospace;
  }
  .loss {
    font-size: 11px;
    color: var(--sub);
  }
  .loss.bad {
    color: var(--danger);
  }
  .remove {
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
    flex: none;
  }
  .remove:hover:not(:disabled) {
    background: var(--ctrl-border);
  }
  .footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
    flex: none;
  }
  .summary {
    margin-left: auto;
    font-size: 11.5px;
    color: var(--sub);
    white-space: nowrap;
  }
</style>
