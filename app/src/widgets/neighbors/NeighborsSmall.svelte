<script lang="ts">
  // The small Neighbor Discovery widget: the switch and port this PC is
  // plugged into, kept live.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import { NeighborsLive } from './live.svelte';
  import { heardAgo, nameOf, upstream, via } from './neighbors';

  const t = text.neighbors;
  const client = useServiceClient();
  const service = useServiceState();
  const live = new NeighborsLive(client);

  let adapters = $state<Adapter[]>([]);
  let now = $state(Date.now());

  const connected = $derived(service.status?.state === 'connected');
  const current = $derived(live.state);
  const neighbor = $derived(current ? upstream(current.neighbors) : null);
  const adapterName = $derived(
    adapters.find((a) => a.id === current?.adapter_id)?.name ?? t.smallAdapter,
  );

  onMount(() => {
    const stops = [live.listen(), onAdaptersChanged(client, (next) => (adapters = next))];
    const clock = setInterval(() => (now = Date.now()), 1000);
    return () => {
      stops.forEach((stop) => stop());
      clearInterval(clock);
    };
  });

  $effect(() => {
    if (!connected) return;
    live.refresh();
    readAdapters(client).then(
      (next) => (adapters = next),
      () => {},
    );
  });
</script>

{#if live.failed}
  <p class="note" role="alert">{t.smallUnavailable}</p>
{:else if current}
  <div class="line">
    <span class="dot" class:ok={current.listening} aria-hidden="true"></span>
    <span class="state">
      {#if !current.listening}
        {t.smallOff}
      {:else if neighbor}
        {t.smallVia(adapterName, via(neighbor.protocols))}
      {:else}
        {t.smallListening(adapterName)}
      {/if}
    </span>
  </div>
  {#if neighbor}
    <div class="name" title={nameOf(neighbor)}>{nameOf(neighbor)}</div>
    <div class="port">
      <span class="label">{t.smallPort}</span>
      <span class="big" title={neighbor.port_description ?? undefined}
        >{neighbor.port ?? neighbor.port_description ?? '—'}</span
      >
    </div>
    <div class="foot">
      {#if neighbor.native_vlan !== null}
        <span class="badge">{t.smallVlan(neighbor.native_vlan)}</span>
      {/if}
      <span class="ago">{heardAgo(neighbor.last_heard_ms, now)}</span>
    </div>
  {:else}
    <p class="note">{current.listening ? t.smallWaiting : t.smallStart}</p>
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
    margin-top: 2px;
    min-width: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .state {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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
  .port {
    flex: none;
  }
  .name {
    font-size: 17px;
    line-height: 1.2;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .port {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .label {
    font-size: 11px;
    line-height: 1.3;
    color: var(--sub);
  }
  .big {
    font: 500 19px/1.15 'JetBrains Mono', Consolas, monospace;
    letter-spacing: -0.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .foot {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 6px;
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
  .ago {
    font-size: 11px;
    color: var(--sub);
    white-space: nowrap;
  }
</style>
