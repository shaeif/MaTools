<script lang="ts">
  // The Routing widget: this PC's routes, forwarding between its adapters
  // and Windows Firewall's rules, each on its own tab.
  import { onMount } from 'svelte';
  import { keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { onAdaptersChanged } from '../ip-config/adapters';
  import Interfaces from './Interfaces.svelte';
  import Routes from './Routes.svelte';
  import Rules from './Rules.svelte';
  import { routing, type RoutingState } from './routing';
  import './routing.css';

  /** Windows says nothing when a route changes, so look now and then. */
  const POLL_MS = 5_000;

  const t = text.routing;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();
  const tabs = ['routes', 'interfaces', 'rules'] as const;

  let tab: (typeof tabs)[number] = $state('routes');
  keep('routing.tab', () => tab, (kept) => (tab = kept), oneOf(...tabs));
  let now: RoutingState | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();
  /** Counts changes, so an answer from before one doesn't undo it. */
  let changes = 0;

  const connected = $derived(service.status?.state === 'connected');

  function explain(reason: unknown) {
    const code = reason instanceof ServiceError ? reason.code : 'other';
    error = t.errors[code] ?? t.errors.other;
  }

  async function refresh() {
    if (!connected || busy || document.visibilityState === 'hidden') return;
    const before = changes;
    try {
      const next = await routing(client);
      if (before === changes) now = next;
    } catch (reason) {
      if (now === undefined) explain(reason);
    }
  }

  /** Makes a change; resolves with whether Windows took it. */
  async function run(change: () => Promise<RoutingState | void>): Promise<boolean> {
    busy = true;
    changes += 1;
    error = undefined;
    try {
      const next = await change();
      if (next) now = next;
      return true;
    } catch (reason) {
      explain(reason);
      return false;
    } finally {
      busy = false;
    }
  }

  function onKey(event: KeyboardEvent) {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (step === 0) return;
    tab = tabs[(tabs.indexOf(tab) + step + tabs.length) % tabs.length];
    error = undefined;
    document.getElementById(`${id}-${tab}`)?.focus();
  }

  onMount(() => {
    const timer = setInterval(refresh, POLL_MS);
    const stop = onAdaptersChanged(client, refresh);
    return () => {
      clearInterval(timer);
      stop();
    };
  });
  $effect(() => {
    if (connected) refresh();
  });
</script>

<div class="routing">
  <div class="tabs" role="tablist" tabindex="-1" aria-label={t.title} onkeydown={onKey}>
    {#each tabs as name (name)}
      <button
        id="{id}-{name}"
        role="tab"
        aria-selected={tab === name}
        aria-controls="{id}-panel"
        tabindex={tab === name ? 0 : -1}
        onclick={() => {
          tab = name;
          error = undefined;
        }}>{t.tabs[name]}</button
      >
    {/each}
  </div>
  <div id="{id}-panel" class="panel" role="tabpanel" aria-labelledby="{id}-{tab}">
    {#if tab === 'rules'}
      <Rules {busy} {run} onproblem={explain} />
    {:else if now && tab === 'routes'}
      <Routes {now} {busy} {run} />
    {:else if now}
      <Interfaces interfaces={now.interfaces} {busy} {run} />
    {:else if connected && !error}
      <p class="quiet">{t.reading}</p>
    {/if}
  </div>
  {#if error}
    <p class="problem" role="alert">{error}</p>
  {/if}
</div>
