<script lang="ts">
  // Forwarding and metric for each adapter.
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import {
    MAX_METRIC,
    setInterface,
    type RoutingInterface,
    type RoutingState,
  } from './routing';

  let {
    interfaces,
    busy,
    run,
  }: {
    interfaces: RoutingInterface[];
    busy: boolean;
    run: (change: () => Promise<RoutingState>) => Promise<boolean>;
  } = $props();

  const t = text.routing;
  const client = useServiceClient();
  const service = useServiceState();

  let editing: number | undefined = $state();
  let metric = $state('');

  const adapters = $derived(interfaces.filter((i) => i.adapter_id !== null));
  const canChange = $derived(service.canChange && !busy);
  const typed = $derived(metric.trim() === '' ? null : Number(metric));
  const valid = $derived(
    typed === null || (Number.isInteger(typed) && typed >= 1 && typed <= MAX_METRIC),
  );

  const forward = (adapter: RoutingInterface) =>
    run(() =>
      setInterface(client, {
        interface: adapter.interface,
        forwarding: !adapter.forwarding,
        metric: adapter.automatic_metric ? null : adapter.metric,
      }),
    );

  async function saveMetric(adapter: RoutingInterface) {
    if (!valid) return;
    const chosen = typed;
    const saved = await run(() =>
      setInterface(client, {
        interface: adapter.interface,
        forwarding: adapter.forwarding,
        metric: chosen,
      }),
    );
    if (saved) editing = undefined;
  }
</script>

<p class="note">{t.forwardingNote}</p>
<div class="list">
  <table aria-label={t.tabs.interfaces}>
    <thead>
      <tr><th>{t.adapter}</th><th>{t.link}</th><th>{t.metric}</th><th>{t.forwarding}</th></tr>
    </thead>
    <tbody>
      {#each adapters as adapter (adapter.interface)}
        <tr>
          <td class="strong cut" title={adapter.name}>{adapter.name}</td>
          <td>{adapter.connected ? t.connected : t.notConnected}</td>
          <td>
            {#if editing === adapter.interface}
              <form
                class="inline"
                onsubmit={(event) => {
                  event.preventDefault();
                  saveMetric(adapter);
                }}
              >
                <input
                  class="mono short"
                  placeholder={t.automatic}
                  aria-label={t.metricOf(adapter.name)}
                  bind:value={metric}
                />
                <button class="link" type="submit" disabled={!canChange || !valid}>{t.save}</button>
                <button class="link" type="button" onclick={() => (editing = undefined)}
                  >{t.cancel}</button
                >
              </form>
            {:else}
              <button
                class="link"
                disabled={!canChange}
                aria-label={t.changeMetric(adapter.name)}
                onclick={() => {
                  editing = adapter.interface;
                  metric = adapter.automatic_metric ? '' : String(adapter.metric);
                }}
                >{adapter.automatic_metric
                  ? t.automaticMetric(adapter.metric)
                  : adapter.metric}</button
              >
            {/if}
          </td>
          <td>
            <button
              class="switch"
              role="switch"
              aria-checked={adapter.forwarding}
              aria-label={t.forwardOn(adapter.name)}
              disabled={!canChange}
              onclick={() => forward(adapter)}><span></span></button
            >
          </td>
        </tr>
      {:else}
        <tr><td colspan="4" class="quiet">{t.noAdapters}</td></tr>
      {/each}
    </tbody>
  </table>
</div>
