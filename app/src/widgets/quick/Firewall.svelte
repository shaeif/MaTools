<script lang="ts">
  // Quick Actions' "Firewall" section: Allow ping (the same setting as the
  // Toolbox's switch), Windows' own rule groups, and ports opened by name.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { onPingChanged, pingSettings, setPing, type PingSettings } from '../toolbox/ping';
  import {
    MAX_PORT_NAME,
    closePort,
    firewallState,
    onFirewallChanged,
    openPort,
    parsePort,
    portText,
    setGroup,
    type FirewallState,
    type OpenPort,
    type PortProtocol,
    type RuleGroup,
  } from './firewall';

  const t = text.quick;
  const pingText = text.toolbox.ping;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let firewall: FirewallState | undefined = $state();
  let ping: PingSettings | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();
  let port = $state('');
  let protocol: PortProtocol = $state('tcp');
  let name = $state('');

  const connected = $derived(service.status?.state === 'connected');
  const canChange = $derived(service.canChange && !busy);
  const typedPort = $derived(parsePort(port));

  const pingSummary = $derived.by(() => {
    if (!ping) return '';
    if (!ping.allowed) return pingText.blocked;
    const names = (['domain', 'private', 'public'] as const)
      .filter((p) => ping!.profiles[p])
      .map((p) => pingText.profiles[p])
      .join(', ');
    return `${names} · ${ping.ipv6 ? 'IPv4 + IPv6' : 'IPv4'}`;
  });

  async function run(change: () => Promise<void>) {
    busy = true;
    error = undefined;
    try {
      await change();
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      error = t.firewallErrors[code] ?? t.firewallErrors.other;
    } finally {
      busy = false;
    }
  }

  function switchPing() {
    const now = ping;
    if (!now) return;
    run(async () => {
      ping = await setPing(client, { ...$state.snapshot(now), allowed: !now.allowed });
    });
  }

  function switchGroup(group: RuleGroup, enabled: boolean) {
    run(async () => {
      firewall = await setGroup(client, { group, enabled });
    });
  }

  function open() {
    const number = typedPort;
    if (number === undefined) return;
    run(async () => {
      firewall = await openPort(client, { protocol, port: number, name: name.trim() });
      port = '';
      name = '';
    });
  }

  function close(opened: OpenPort) {
    run(async () => {
      firewall = await closePort(client, opened);
    });
  }

  onMount(() => {
    const stopPing = onPingChanged(client, (next) => (ping = next));
    const stopFirewall = onFirewallChanged(client, (next) => (firewall = next));
    return () => {
      stopPing();
      stopFirewall();
    };
  });

  $effect(() => {
    if (!connected) return;
    pingSettings(client).then(
      (next) => (ping = next),
      () => {},
    );
    firewallState(client).then(
      (next) => (firewall = next),
      () => {},
    );
  });
</script>

{#snippet toggle(title: string, sub: string, on: boolean, onclick: () => void)}
  <div class="toggle">
    <div class="words">
      <span class="title">{title}</span>
      <span class="sub">{sub}</span>
    </div>
    <button class="switch" aria-label={title} aria-pressed={on} disabled={!canChange} {onclick}>
      <span aria-hidden="true">{on ? pingText.on : pingText.off}</span>
      <span class="track" class:on><span class="knob"></span></span>
    </button>
  </div>
{/snippet}

<section class="firewall" aria-labelledby="{id}-firewall">
  <h3 id="{id}-firewall" class="label">{t.firewall}</h3>
  <div class="toggles">
    {#if ping}
      {@render toggle(t.allowPing, pingSummary, ping.allowed, switchPing)}
    {/if}
    {#each firewall?.groups ?? [] as group (group.group)}
      {@render toggle(t.groups[group.group].title, t.groups[group.group].sub, group.enabled, () =>
        switchGroup(group.group, !group.enabled),
      )}
    {/each}
  </div>

  <form
    class="row"
    onsubmit={(event) => {
      event.preventDefault();
      open();
    }}
  >
    <div class="field port">
      <label for="{id}-port" class="caption">{t.openPort}</label>
      <input
        id="{id}-port"
        class="mono"
        inputmode="numeric"
        placeholder="8080"
        bind:value={port}
        disabled={!canChange}
      />
    </div>
    <div class="field protocol">
      <label for="{id}-protocol" class="caption">{t.protocol}</label>
      <div class="select">
        <select id="{id}-protocol" bind:value={protocol} disabled={!canChange}>
          <option value="tcp">TCP</option>
          <option value="udp">UDP</option>
        </select>
        <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
      </div>
    </div>
    <div class="field grow">
      <label for="{id}-name" class="caption">{t.portName}</label>
      <input
        id="{id}-name"
        placeholder={t.portNameHint}
        maxlength={MAX_PORT_NAME}
        bind:value={name}
        disabled={!canChange}
      />
    </div>
    <button class="primary" type="submit" disabled={!canChange || typedPort === undefined}
      >{t.open}</button
    >
  </form>

  {#if firewall && firewall.open_ports.length > 0}
    <ul class="ports" aria-label={t.openPorts}>
      {#each firewall.open_ports as opened (portText(opened))}
        <li class="chip">
          <span>{portText(opened)}{opened.name ? ` · ${opened.name}` : ''}</span>
          <button
            class="close"
            disabled={!canChange}
            aria-label={t.closePort(portText(opened))}
            title={t.closePort(portText(opened))}
            onclick={() => close(opened)}
          >
            <svg aria-hidden="true" width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.8" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"></path></svg>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</section>

<style>
  .firewall {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .label {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .toggles {
    display: flex;
    flex-direction: column;
  }
  .toggle {
    height: 42px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .words {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title {
    font-size: 12.5px;
    font-weight: 600;
  }
  .sub {
    font-size: 11px;
    color: var(--sub);
  }
  .switch {
    height: 28px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .track {
    position: relative;
    width: 40px;
    height: 20px;
    box-sizing: border-box;
    border-radius: 10px;
    border: 1px solid var(--ctrl-line);
  }
  .track.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .knob {
    position: absolute;
    top: 4px;
    left: 4px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--ctrl-line);
  }
  .track.on .knob {
    left: 24px;
    background: var(--on-accent);
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    margin: 4px 0 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .port {
    width: 90px;
    flex: none;
  }
  .protocol {
    width: 72px;
    flex: none;
  }
  .grow {
    flex: 1;
    min-width: 0;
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
    right: 8px;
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
    padding: 0 22px 0 8px;
  }
  input {
    padding: 0 8px;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .primary {
    height: 30px;
    padding: 0 14px;
    border-radius: 4px;
    border: 1px solid var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    flex: none;
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .ports {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    height: 24px;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 4px 0 10px;
    border-radius: 12px;
    background: var(--soft);
    color: var(--accent-text);
    font-size: 11.5px;
    font-weight: 500;
  }
  .close {
    width: 18px;
    height: 18px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }
  .close:hover:not(:disabled) {
    background: var(--hover);
  }
  .error {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
</style>
