<script lang="ts">
  // The route table: read, add, edit and delete. Choosing one adapter shows
  // that adapter's own table.
  import { keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { parseIpv4 } from '../ip-config/form';
  import {
    addRoute,
    MAX_METRIC,
    parseDestination,
    removeRoute,
    routeKey,
    settingsOf,
    updateRoute,
    type Route,
    type RouteSettings,
    type RoutingState,
  } from './routing';

  let {
    now,
    busy,
    run,
  }: {
    now: RoutingState;
    busy: boolean;
    run: (change: () => Promise<RoutingState>) => Promise<boolean>;
  } = $props();

  const t = text.routing;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let only: number | undefined = $state();
  let hideSystem = $state(false);
  keep('routing.hide-system', () => hideSystem, (kept) => (hideSystem = kept));
  /** The route being edited, `'new'`, or nothing. */
  let editing: Route | 'new' | undefined = $state();
  let deleting: string | undefined = $state();
  let destination = $state('');
  let gateway = $state('');
  let adapter: number | undefined = $state();
  let metric = $state('');
  let persistent = $state(true);

  const adapters = $derived(now.interfaces.filter((i) => i.adapter_id !== null));
  const listed = $derived(
    now.routes.filter(
      (r) =>
        (only === undefined || r.interface === only) && !(hideSystem && r.kind === 'system'),
    ),
  );
  const canChange = $derived(service.canChange && !busy);

  const goal = $derived(parseDestination(destination));
  const via = $derived(gateway.trim() === '' ? null : parseIpv4(gateway));
  const number = $derived(/^\d{1,4}$/.test(metric.trim()) ? Number(metric) : NaN);
  const hint = $derived(
    destination.trim() !== '' && goal === null
      ? t.badDestination
      : gateway.trim() !== '' && via === null
        ? t.badGateway
        : !(number <= MAX_METRIC)
          ? t.badMetric
          : undefined,
  );
  const typed: RouteSettings | undefined = $derived(
    goal === null || adapter === undefined || hint !== undefined
      ? undefined
      : { ...goal, gateway: via, interface: adapter, metric: number, persistent },
  );

  const nameOf = (index: number) =>
    now.interfaces.find((i) => i.interface === index)?.name ?? String(index);
  const total = (route: Route) =>
    route.metric + (now.interfaces.find((i) => i.interface === route.interface)?.metric ?? 0);
  const title = (route: RouteSettings) =>
    route.prefix === 0 ? t.defaultRoute : `${route.destination}/${route.prefix}`;

  function edit(route: Route | 'new') {
    editing = route;
    deleting = undefined;
    const from = route === 'new' ? undefined : route;
    destination = from ? `${from.destination}/${from.prefix}` : '';
    gateway = from?.gateway ?? '';
    adapter = from?.interface ?? only ?? (adapters.find((a) => a.connected) ?? adapters[0])?.interface;
    metric = String(from?.metric ?? 1);
    persistent = from?.persistent ?? true;
  }

  async function save() {
    const route = typed;
    const from = editing;
    if (!route || !from) return;
    const saved = await run(() =>
      from === 'new' ? addRoute(client, route) : updateRoute(client, settingsOf(from), route),
    );
    if (saved) editing = undefined;
  }

  async function remove(route: Route) {
    await run(() => removeRoute(client, settingsOf(route)));
    deleting = undefined;
  }
</script>

<div class="bar">
  <label class="grow">
    <span class="caption">{t.table}</span>
    <select bind:value={only}>
      <option value={undefined}>{t.allAdapters}</option>
      {#each now.interfaces as choice (choice.interface)}
        <option value={choice.interface}>{choice.name}</option>
      {/each}
    </select>
  </label>
  <label class="check"><input type="checkbox" bind:checked={hideSystem} />{t.hideSystem}</label>
  <button class="primary" disabled={!canChange || adapters.length === 0} onclick={() => edit('new')}
    >{t.addRoute}</button
  >
</div>

{#if editing}
  <form
    class="form"
    aria-label={editing === 'new' ? t.addRoute : t.editRoute}
    onsubmit={(event) => {
      event.preventDefault();
      save();
    }}
  >
    <div class="fields">
      <label
        ><span class="caption">{t.destination}</span>
        <input class="mono" placeholder="10.0.0.0/8" bind:value={destination} /></label
      >
      <label
        ><span class="caption">{t.gateway}</span>
        <input class="mono" placeholder={t.onLink} bind:value={gateway} /></label
      >
      <label
        ><span class="caption">{t.adapter}</span>
        <select bind:value={adapter}>
          {#each adapters as choice (choice.interface)}
            <option value={choice.interface}>{choice.name}</option>
          {/each}
        </select></label
      >
      <label
        ><span class="caption">{t.metric}</span>
        <input class="mono" inputmode="numeric" bind:value={metric} /></label
      >
    </div>
    {#if hint}<p class="problem">{hint}</p>{/if}
    {#if goal?.prefix === 0}<p class="note">{t.defaultWarning}</p>{/if}
    <div class="bar">
      <label class="check grow"
        ><input type="checkbox" bind:checked={persistent} />{t.persistent}</label
      >
      <button type="button" class="button" onclick={() => (editing = undefined)}>{t.cancel}</button>
      <button type="submit" class="primary" disabled={!canChange || !typed}>{t.save}</button>
    </div>
  </form>
{/if}

<div class="list">
  <table aria-label={t.tabs.routes}>
    <thead>
      <tr>
        <th>{t.destination}</th><th>{t.gateway}</th><th>{t.adapter}</th>
        <th title={t.metricHint}>{t.metric}</th><th>{t.source}</th>
        <th><span class="visually-hidden">{t.actions}</span></th>
      </tr>
    </thead>
    <tbody>
      {#each listed as route (routeKey(route))}
        {@const key = routeKey(route)}
        <tr>
          <td class="mono strong" id="{id}-{key}">{title(route)}</td>
          <td class="mono">{route.gateway ?? t.onLink}</td>
          <td class="cut" title={nameOf(route.interface)}>{nameOf(route.interface)}</td>
          <td class="mono">{total(route)}</td>
          <td title={route.kind === 'manual' && !route.persistent ? t.untilRestartHint : undefined}
            >{route.kind === 'manual' && !route.persistent
              ? t.untilRestart
              : t.kinds[route.kind]}</td
          >
          <td class="actions">
            {#if route.kind !== 'system'}
              <button
                class="link"
                disabled={!canChange}
                aria-label={t.editNamed(title(route))}
                onclick={() => edit(route)}>{t.edit}</button
              >
              <button
                class="link danger"
                disabled={!canChange}
                aria-label={t.deleteNamed(title(route))}
                onclick={() => (deleting = key)}>{t.delete}</button
              >
            {/if}
          </td>
        </tr>
        {#if deleting === key}
          <tr class="ask">
            <td colspan="6">
              <div class="bar">
                <span class="grow"
                  >{route.prefix === 0 ? t.deleteDefault : t.deleteAsk(title(route))}</span
                >
                <button class="button" onclick={() => (deleting = undefined)}>{t.cancel}</button>
                <button class="primary" disabled={!canChange} onclick={() => remove(route)}
                  >{t.deleteYes}</button
                >
              </div>
            </td>
          </tr>
        {/if}
      {:else}
        <tr><td colspan="6" class="quiet">{t.noRoutes}</td></tr>
      {/each}
    </tbody>
  </table>
</div>
