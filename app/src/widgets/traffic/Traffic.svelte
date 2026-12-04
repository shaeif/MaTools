<script lang="ts">
  // The Traffic widget: one adapter's download and upload speed every
  // second, its last minute, today's totals and its address. The public IP
  // is asked of an outside service only when the user clicks.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import {
    adapters as readAdapters,
    formatSpeed,
    onAdaptersChanged,
    type Adapter,
  } from '../ip-config/adapters';
  import TrafficGraph from './TrafficGraph.svelte';
  import {
    bytes,
    firstChoice,
    onSample,
    publicIp,
    rate,
    trafficState,
    withSample,
    type AdapterTraffic,
  } from './traffic';

  const t = text.traffic;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let list: Adapter[] = $state([]);
  let chosenId: string | undefined = $state();
  let traffic: Record<string, AdapterTraffic> = $state({});
  let publicAddress: string | undefined = $state();
  let asking = $state(false);
  let note: string | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const adapter = $derived(list.find((a) => a.id === chosenId) ?? firstChoice(list));
  const watched = $derived(adapter ? traffic[adapter.id] : undefined);
  const down = $derived(rate(watched?.now?.received_bps ?? 0));
  const up = $derived(rate(watched?.now?.sent_bps ?? 0));
  const localIp = $derived(adapter?.addresses[0]?.address ?? '—');

  function optionText(a: Adapter): string {
    return a.connected && a.speed_bps ? `${a.name} – ${formatSpeed(a.speed_bps)}` : a.name;
  }

  async function showPublicIp() {
    asking = true;
    note = undefined;
    try {
      publicAddress = await publicIp(client);
    } catch {
      note = t.publicIpUnknown;
    } finally {
      asking = false;
    }
  }

  async function copyPublicIp() {
    if (!publicAddress) return;
    await navigator.clipboard.writeText(publicAddress);
    note = t.copied;
  }

  onMount(() => {
    const stopSamples = onSample(client, (samples) => (traffic = withSample(traffic, samples)));
    const stopAdapters = onAdaptersChanged(client, (next) => (list = next));
    return () => {
      stopSamples();
      stopAdapters();
    };
  });

  $effect(() => {
    if (!connected) return;
    readAdapters(client).then(
      (next) => (list = next),
      () => {},
    );
    trafficState(client).then(
      (state) => (traffic = Object.fromEntries(state.adapters.map((a) => [a.adapter_id, a]))),
      () => {},
    );
  });
</script>

{#snippet big(label: string, value: { value: string; unit: string }, icon: string, kind: string)}
  <div class="big {kind}">
    <span class="what">
      <svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">{@html icon}</svg>
      {label}
    </span>
    <span class="speed"><span class="number mono">{value.value}</span> <span class="unit">{value.unit}</span></span>
  </div>
{/snippet}

<div class="traffic">
  <div class="field">
    <label for="{id}-adapter" class="hidden">{t.adapter}</label>
    <div class="select">
      <select
        id="{id}-adapter"
        value={adapter?.id}
        disabled={list.length === 0}
        onchange={(event) => (chosenId = event.currentTarget.value)}
      >
        {#each list as choice (choice.id)}
          <option value={choice.id}>{optionText(choice)}</option>
        {/each}
      </select>
      <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
    </div>
  </div>

  <div class="speeds" aria-live="off">
    {@render big(t.download, down, '<path d="M12 4v14M6 12l6 6 6-6"></path>', 'down')}
    {@render big(t.upload, up, '<path d="M12 20V6M6 12l6-6 6 6"></path>', 'up')}
  </div>

  <div class="chart">
    <TrafficGraph
      history={watched?.history ?? []}
      label={t.graph(`${down.value} ${down.unit}`, `${up.value} ${up.unit}`)}
    />
    <div class="axis"><span>{t.minuteAgo}</span><span>{t.now}</span></div>
  </div>

  <dl class="facts">
    <div class="fact">
      <dt>{t.receivedToday}</dt>
      <dd class="mono">{bytes(watched?.received_today ?? 0)}</dd>
    </div>
    <div class="fact">
      <dt>{t.sentToday}</dt>
      <dd class="mono">{bytes(watched?.sent_today ?? 0)}</dd>
    </div>
    <div class="fact">
      <dt>{t.publicIp}</dt>
      <dd class="mono">
        {#if publicAddress}
          {publicAddress}
        {:else}
          <button class="link" disabled={!connected || asking} onclick={showPublicIp}
            >{asking ? t.asking : t.showPublicIp}</button
          >
        {/if}
      </dd>
    </div>
    <div class="fact">
      <dt>{t.localIp}</dt>
      <dd class="mono">{localIp}</dd>
    </div>
  </dl>

  <div class="footer">
    <button class="button" disabled={!publicAddress} onclick={copyPublicIp}>
      <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"></rect><path d="M5 15V5a2 2 0 0 1 2-2h10"></path></svg>{t.copyPublicIp}
    </button>
    <span class="note" aria-live="polite">{note ?? t.everySecond}</span>
  </div>
</div>

<style>
  .traffic {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }
  .hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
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
  select {
    width: 100%;
    height: 30px;
    box-sizing: border-box;
    appearance: none;
    padding: 0 22px 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .speeds {
    display: flex;
    gap: 8px;
  }
  .big {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .what {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    color: var(--sub);
  }
  .down .what svg {
    color: var(--accent);
  }
  .up .what svg {
    color: var(--upload);
  }
  .number {
    font-size: 24px;
    font-weight: 600;
  }
  .unit {
    font-size: 12px;
    color: var(--sub);
  }
  .chart {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .axis {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--sub);
  }
  .facts {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 2px 12px;
  }
  .fact {
    display: flex;
    flex-direction: column;
    padding: 5px 8px;
    border-radius: 4px;
    background: var(--row-alt);
  }
  dt {
    font-size: 11px;
    color: var(--sub);
  }
  dd {
    margin: 0;
    font-size: 12.5px;
    font-weight: 500;
    min-height: 18px;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-text);
    font: inherit;
    font-family: 'Segoe UI Variable Text', 'Segoe UI', sans-serif;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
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
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .footer {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
  }
  .note {
    flex: 1;
    text-align: right;
    font-size: 11.5px;
    color: var(--sub);
  }
</style>
