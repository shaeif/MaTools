<script lang="ts">
  // The small Ping widget: the first target's latest reply time, loss and
  // trend. It follows the same targets as the large widget.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { PingLive } from './live.svelte';
  import { failing, formatMs, lossPercent } from './ping';
  import Sparkline from './Sparkline.svelte';

  const t = text.ping;
  const service = useServiceState();
  const live = new PingLive(useServiceClient());

  const connected = $derived(service.status?.state === 'connected');
  const target = $derived(live.state?.targets[0]);
  const running = $derived(live.state?.running ?? false);
  const bad = $derived(target ? failing(target) : false);
  const loss = $derived(target ? lossPercent(target) : null);

  onMount(() => live.listen());

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

{#if live.state && !target}
  <p class="empty">{t.noTargetSmall}</p>
{:else if target}
  <div class="line">
    <span class="dot" class:on={running && !bad} class:bad={running && bad} aria-hidden="true"
    ></span>
    <span class="name" title={target.target}>{running ? target.target : t.paused}</span>
  </div>
  <div class="time" class:bad>{formatMs(target.last_ms)}</div>
  <div class="row">
    <span class="address">{target.address}</span>
    <span class="loss" class:bad={(loss ?? 0) > 0}>{t.loss(loss === null ? '–' : `${loss}%`)}</span>
  </div>
  <div class="foot">
    <Sparkline values={target.history} width={150} height={22} label={t.trend(target.target)} {bad} />
  </div>
{/if}

<style>
  .empty {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--sub);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
    min-width: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--off);
    flex: none;
  }
  .dot.on {
    background: var(--ok);
  }
  .dot.bad {
    background: var(--danger);
  }
  .time {
    margin-top: 4px;
    font: 500 24px 'JetBrains Mono', Consolas, monospace;
    line-height: 1.15;
    letter-spacing: -0.5px;
    white-space: nowrap;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--sub);
  }
  .address {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .bad {
    color: var(--danger);
  }
  .foot {
    margin-top: auto;
    padding-top: 4px;
    display: flex;
  }
</style>
