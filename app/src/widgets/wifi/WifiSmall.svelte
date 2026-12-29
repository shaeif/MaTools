<script lang="ts">
  // The small Wi-Fi widget: the connected network, its signal and where it
  // is (band and channel), kept live.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { WifiLive } from './live.svelte';
  import LocationNote from './LocationNote.svelte';
  import SignalBars from './SignalBars.svelte';
  import { band } from './wifi';

  const t = text.wifi;
  const service = useServiceState();
  const live = new WifiLive(useServiceClient());

  const connected = $derived(service.status?.state === 'connected');
  const connection = $derived(live.state?.connection ?? null);
  const where = $derived(
    connection?.frequency_mhz && connection.channel
      ? `${band(connection.frequency_mhz)} · ch ${connection.channel}`
      : null,
  );

  onMount(() => live.listen());

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

{#if live.denied || live.waiting}
  <LocationNote denied={live.denied} brief />
{:else if live.failed}
  <p class="note" role="alert">{t.unavailable}</p>
{:else if live.state && !live.state.adapter}
  <p class="note" role="status">{t.noWifi}</p>
{:else if live.state}
  <div class="line">
    <span class="dot" class:ok={connection} aria-hidden="true"></span>
    <span>{connection ? t.connected : t.notConnected}</span>
  </div>
  {#if connection}
    <div class="name" title={connection.ssid}>{connection.ssid}</div>
    <div class="signal">
      <SignalBars signal={connection.signal} />
      <span class="percent">{connection.signal}%</span>
      <span class="unit">{t.signalWord}</span>
    </div>
    {#if where}
      <div class="foot"><span class="badge">{where}</span></div>
    {/if}
  {/if}
{/if}

<style>
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    min-width: 0;
    font-size: 12px;
    color: var(--sub);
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
  .line,
  .name,
  .signal {
    flex: none;
  }
  .name {
    font-size: 17px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .signal {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .percent {
    font: 500 19px 'JetBrains Mono', Consolas, monospace;
    letter-spacing: -0.5px;
  }
  .unit {
    font-size: 12px;
    color: var(--sub);
  }
  .foot {
    margin-top: auto;
    display: flex;
    min-width: 0;
  }
  .badge {
    padding: 2px 10px;
    border-radius: 10px;
    background: var(--soft);
    color: var(--accent-text);
    font-weight: 600;
    font-size: 11px;
    white-space: nowrap;
  }
</style>
