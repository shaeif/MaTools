<script lang="ts">
  // The Wi-Fi widget: the current connection's quality, the networks around
  // with a hint when a 2.4 GHz channel is crowded, and the saved password
  // shown inside the card on request. Disconnecting is confirmed first.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { WifiLive } from './live.svelte';
  import LocationNote from './LocationNote.svelte';
  import SignalBars from './SignalBars.svelte';
  import {
    band,
    crowdedChannel,
    disconnect,
    savedPassword,
    scan,
    securityName,
    securityShort,
  } from './wifi';

  const t = text.wifi;
  const client = useServiceClient();
  const service = useServiceState();
  const live = new WifiLive(client);

  let scanning = $state(false);
  let confirming = $state(false);
  let leaving = $state(false);
  /** The password shown, for the network it belongs to. */
  let shown: { ssid: string; password: string | null } | undefined = $state();
  let note: { text: string; bad: boolean } | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const connection = $derived(live.state?.connection ?? null);
  const networks = $derived(live.state?.networks ?? []);
  const crowded = $derived(crowdedChannel(networks));
  const password = $derived(shown && shown.ssid === connection?.ssid ? shown : undefined);

  function signalLine(): string {
    if (!connection) return '';
    const parts = [t.signal(connection.signal)];
    if (connection.frequency_mhz) parts.push(band(connection.frequency_mhz));
    if (connection.channel) parts.push(t.channel(connection.channel, connection.width_mhz));
    return parts.join(' · ');
  }

  function linkLine(): string {
    if (!connection) return '';
    const parts = [t.link(connection.link_mbps), securityName(connection.security)];
    if (connection.generation) parts.push(t.generation(connection.generation));
    return parts.join(' · ');
  }

  async function rescan() {
    scanning = true;
    try {
      live.show(await scan(client));
    } catch {
      note = { text: t.scanFailed, bad: true };
    } finally {
      scanning = false;
    }
  }

  async function togglePassword() {
    note = undefined;
    if (password) {
      shown = undefined;
      return;
    }
    if (!connection) return;
    try {
      shown = { ssid: connection.ssid, password: await savedPassword(client) };
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : '';
      note = { text: t.passwordProblem(code), bad: true };
    }
  }

  async function copyPassword() {
    if (!password?.password) return;
    await navigator.clipboard.writeText(password.password);
    note = { text: t.copied, bad: false };
  }

  async function leave() {
    leaving = true;
    try {
      live.show(await disconnect(client));
      confirming = false;
      shown = undefined;
      note = undefined;
    } catch {
      note = { text: t.disconnectFailed, bad: true };
    } finally {
      leaving = false;
    }
  }

  onMount(() => live.listen());

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

<div class="wifi">
  {#if live.denied || live.waiting}
    <LocationNote denied={live.denied} />
  {:else if live.failed}
    <p class="empty" role="alert">{t.unavailable}</p>
  {:else if live.state && !live.state.adapter}
    <p class="empty" role="status">{t.noWifi}</p>
  {:else if live.state}
    <div class="summary">
      <svg aria-hidden="true" width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 9a15 15 0 0 1 20 0"></path><path d="M5 12.5a10 10 0 0 1 14 0"></path><path d="M8.5 16a5 5 0 0 1 7 0"></path><path d="M12 19.5h.01"></path></svg>
      <div class="lines">
        {#if connection}
          <span class="ssid">{connection.ssid}</span>
          <span>{signalLine()}</span>
          <span>{linkLine()}</span>
        {:else}
          <span class="ssid">{t.notConnected}</span>
          <span>{t.notConnectedWhy}</span>
        {/if}
      </div>
    </div>

    <div class="actions">
      <button class="button" disabled={!connection} onclick={togglePassword}>
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="11" width="14" height="9" rx="1.5"></rect><path d="M8 11V8a4 4 0 0 1 8 0v3"></path></svg>
        {password ? t.hidePassword : t.showPassword}
      </button>
      <button class="button" disabled={!connection || confirming} onclick={() => (confirming = true)}>
        {t.disconnect}
      </button>
      <span class="spacer"></span>
      <button class="button icon" aria-label={t.rescan} title={t.rescan} disabled={scanning} onclick={rescan}>
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class:spin={scanning}><path d="M20 12a8 8 0 1 1-2.34-5.66"></path><path d="M20 4v5h-5"></path></svg>
      </button>
    </div>

    {#if confirming && connection}
      <div class="confirm" role="alertdialog" aria-labelledby="wifi-ask" aria-describedby="wifi-why">
        <p id="wifi-ask" class="ask">{t.disconnectAsk(connection.ssid)}</p>
        <p id="wifi-why" class="why">{t.disconnectWhy}</p>
        <div class="choices">
          <button class="button" onclick={() => (confirming = false)}>{t.cancel}</button>
          <button class="danger" disabled={leaving} onclick={leave}>{t.disconnect}</button>
        </div>
      </div>
    {/if}

    {#if password}
      <div class="password">
        <span class="what">{t.password}</span>
        {#if password.password}
          <span class="key">{password.password}</span>
          <button class="link" onclick={copyPassword}>{t.copy}</button>
        {:else}
          <span class="none">{t.noPassword}</span>
        {/if}
      </div>
    {/if}

    {#if note}
      <p class="note" class:bad={note.bad} role="status">{note.text}</p>
    {/if}

    <h3 class="heading" id="wifi-nearby">{t.nearby}</h3>
    {#if networks.length === 0}
      <p class="empty">{scanning ? t.scanning : t.noNetworks}</p>
    {:else}
      <ul class="networks" aria-labelledby="wifi-nearby">
        {#each networks as network, i (`${network.ssid}|${network.frequency_mhz}|${i}`)}
          <li class:connected={network.connected}>
            <SignalBars signal={network.signal} />
            <span class="name" class:hidden-name={!network.ssid}>{network.ssid || t.hidden}</span>
            {#if network.connected}<span class="badge">{t.connected}</span>{/if}
            <span class="where">{band(network.frequency_mhz)} · ch {network.channel}</span>
            <span class="security">{securityShort(network.security)}</span>
          </li>
        {/each}
      </ul>
    {/if}

    {#if crowded}
      <div class="hint" role="note">
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2L12 3z"></path><path d="M12 10v5M12 18h.01"></path></svg>
        <span>{t.crowded(crowded.channel, crowded.count, crowded.clearer)}</span>
      </div>
    {/if}
  {/if}
</div>

<style>
  .wifi {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .empty {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .summary {
    display: flex;
    gap: 12px;
    align-items: center;
    padding: 10px 12px;
    border-radius: 6px;
    background: var(--soft);
    color: var(--accent);
  }
  .summary svg {
    flex: none;
  }
  .lines {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
    font-size: 12px;
    color: var(--accent-text);
  }
  .ssid {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
  .button,
  .danger {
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
  .button.icon {
    width: 30px;
    padding: 0;
    justify-content: center;
  }
  .danger {
    height: 28px;
    border-color: var(--danger);
    background: var(--danger);
    color: #fff;
    font-weight: 600;
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .spin {
    animation: spin 1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .confirm {
    padding: 10px 12px;
    border-radius: 6px;
    background: var(--warn-soft);
    color: var(--warn-text);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ask {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .why {
    margin: 0;
    font-size: 11.5px;
  }
  .choices {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .choices .button {
    height: 28px;
    background: var(--card);
  }
  .password {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-radius: 4px;
    background: var(--row-alt);
    font-size: 12px;
    min-width: 0;
  }
  .what {
    color: var(--sub);
  }
  .key {
    flex: 1;
    min-width: 0;
    font: 500 12.5px 'JetBrains Mono', Consolas, monospace;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .none {
    flex: 1;
    color: var(--sub);
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-text);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--ok-text);
  }
  .note.bad {
    color: var(--danger);
  }
  .heading {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    color: var(--sub);
  }
  .networks {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    overflow-y: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    padding: 0 6px;
    border-radius: 4px;
    font-size: 12.5px;
  }
  li:nth-child(odd) {
    background: var(--row-alt);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .connected .name {
    font-weight: 600;
  }
  .hidden-name {
    font-style: italic;
    color: var(--sub);
  }
  .badge {
    flex: none;
    padding: 1px 8px;
    border-radius: 10px;
    background: var(--ok-soft);
    color: var(--ok-text);
    font-size: 11px;
    font-weight: 600;
  }
  .where {
    flex: none;
    width: 104px;
    text-align: right;
    font: 11.5px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
  }
  .security {
    flex: none;
    width: 40px;
    text-align: right;
    font-size: 11.5px;
    color: var(--sub);
  }
  .hint {
    display: flex;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 4px;
    background: var(--warn-soft);
    color: var(--warn-text);
    font-size: 12px;
  }
  .hint svg {
    flex: none;
    margin-top: 1px;
  }
</style>
