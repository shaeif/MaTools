<script lang="ts">
  // The Internet Sharing widget: shares one adapter's internet with the
  // devices on another, through the service (Windows' own sharing).
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import { dhcpState, type DhcpState } from '../dhcp/dhcp';
  import {
    REFRESH_MS,
    firstPair,
    onChanged,
    sharingState,
    startSharing,
    sharedAddress,
    stopSharing,
    type SharingState,
  } from './sharing';

  const t = text.sharing;
  const client = useServiceClient();
  const service = useServiceState();
  const window = useWidgetWindow();
  const id = $props.id();

  let sharing = $state<SharingState | null>(null);
  let adapters = $state<Adapter[]>([]);
  let dhcp = $state<DhcpState | null>(null);
  let chosenFrom = $state<string | undefined>();
  let chosenTo = $state<string | undefined>();
  let busy = $state(false);
  let problem = $state<string | undefined>();

  const connected = $derived(service.status?.state === 'connected');
  const on = $derived(sharing?.on ?? false);
  const guess = $derived(firstPair(adapters));
  const from = $derived((on ? sharing?.from : chosenFrom) ?? guess.from);
  const to = $derived(
    (on ? sharing?.to : chosenTo) ?? (guess.to !== from ? guess.to : guess.from),
  );
  const toAdapter = $derived(adapters.find((a) => a.id === to));
  const toName = $derived(toAdapter?.name ?? '');
  const address = $derived((on ? sharing?.address : null) ?? sharedAddress(toAdapter));
  const dhcpHere = $derived(
    dhcp?.settings?.adapter_id === to && (dhcp?.running || sharing?.dhcp_paused),
  );

  function option(adapter: Adapter): string {
    return t.adapterOption(adapter.name, adapter.addresses[0]?.address);
  }

  function refresh() {
    sharingState(client).then(
      (next) => (sharing = next),
      (reason) => (problem = t.problem(reason instanceof ServiceError ? reason.code : '')),
    );
    readAdapters(client).then(
      (next) => (adapters = next),
      () => {},
    );
    dhcpState(client).then(
      (next) => (dhcp = next),
      () => {},
    );
  }

  async function turnOn() {
    problem = undefined;
    if (!from || !to || from === to) {
      problem = t.sameAdapter;
      return;
    }
    busy = true;
    try {
      sharing = await startSharing(client, from, to);
      dhcpState(client).then(
        (next) => (dhcp = next),
        () => {},
      );
    } catch (reason) {
      problem = t.problem(reason instanceof ServiceError ? reason.code : '');
    } finally {
      busy = false;
    }
  }

  async function turnOff() {
    problem = undefined;
    busy = true;
    try {
      sharing = await stopSharing(client);
      dhcpState(client).then(
        (next) => (dhcp = next),
        () => {},
      );
    } catch (reason) {
      problem = t.problem(reason instanceof ServiceError ? reason.code : '');
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    const stops = [
      onChanged(client, (next) => (sharing = next)),
      onAdaptersChanged(client, (next) => (adapters = next)),
    ];
    const timer = setInterval(() => {
      if (connected && on) {
        sharingState(client).then(
          (next) => (sharing = next),
          () => {},
        );
      }
    }, REFRESH_MS);
    return () => {
      stops.forEach((stop) => stop());
      clearInterval(timer);
    };
  });

  $effect(() => {
    if (connected) refresh();
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="sharing">
  <div class="field">
    <label for="{id}-from">{t.from}</label>
    <div class="select">
      <select
        id="{id}-from"
        value={from ?? ''}
        disabled={on || busy || adapters.length === 0}
        onchange={(event) => (chosenFrom = event.currentTarget.value)}
      >
        {#each adapters as adapter (adapter.id)}
          <option value={adapter.id}>{option(adapter)}</option>
        {/each}
      </select>
      {@render chevron()}
    </div>
  </div>

  <div class="down" aria-hidden="true">
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v16M5 13l7 7 7-7"></path></svg>
  </div>

  <div class="field">
    <label for="{id}-to">{t.to}</label>
    <div class="select">
      <select
        id="{id}-to"
        value={to ?? ''}
        disabled={on || busy || adapters.length === 0}
        onchange={(event) => (chosenTo = event.currentTarget.value)}
      >
        {#each adapters as adapter (adapter.id)}
          <option value={adapter.id}>{option(adapter)}</option>
        {/each}
      </select>
      {@render chevron()}
    </div>
  </div>

  {#if toName}
    <div class="note" role="note">
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2z"></path><path d="M12 10v5M12 18h.01"></path></svg>
      <span>{t.windowsSets(toName, address)}{dhcpHere ? ` ${t.dhcpPaused(toName)}` : ''}</span>
    </div>
  {/if}

  <p class="status" role="status">
    <span class="dot" class:on aria-hidden="true"></span>
    <span class="what">{on ? t.sharingDevices(sharing?.devices ?? 0) : t.off}</span>
    {#if on && sharing?.address}
      <span class="mono">{sharing.address}</span>
    {/if}
  </p>

  {#if on && service.inApp}
    <p class="hint">{t.beforeUninstalling}</p>
  {/if}

  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}

  <div class="footer">
    {#if on}
      <button class="button" disabled={busy} onclick={turnOff}>{t.turnOff}</button>
    {:else}
      <button class="button primary" disabled={busy || !connected || !from || !to} onclick={turnOn}
        >{t.turnOn}</button
      >
    {/if}
    <span class="spacer"></span>
    <button class="link" onclick={() => window.openWidget('dhcp', 'large').catch(() => {})}
      >{t.dhcpServer}</button
    >
  </div>
</div>

<style>
  .sharing {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  label {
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
  select {
    width: 100%;
    height: 30px;
    box-sizing: border-box;
    appearance: none;
    padding: 0 28px 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font-family: inherit;
    font-size: 12.5px;
    font-weight: 600;
  }
  .down {
    display: flex;
    justify-content: center;
    color: var(--sub);
  }
  .note {
    display: flex;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 4px;
    background: var(--warn-soft);
    color: var(--warn-text);
    font-size: 12px;
  }
  .note svg {
    flex: none;
    margin-top: 1px;
  }
  .status {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
  }
  .what {
    flex: 1;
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
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
  }
  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .problem {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
  .footer {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
  }
  .spacer {
    flex: 1;
  }
  .button {
    height: 30px;
    padding: 0 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .button.primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .link {
    border: 0;
    background: transparent;
    padding: 0;
    color: var(--accent-text);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>
