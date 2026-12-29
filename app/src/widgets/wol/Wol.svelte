<script lang="ts">
  // The Wake-on-LAN widget: saved devices, shared by everyone on the PC,
  // each woken in one click; and a form to wake or save another.
  import { onMount } from 'svelte';
  import { keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { adapters as readAdapters } from '../ip-config/adapters';
  import { ago } from '../ping/ping';
  import {
    DEFAULT_PORT,
    PORTS,
    defaultSendTo,
    onWolChanged,
    removeDevice,
    saveDevice,
    wake,
    wolState,
    type WolState,
  } from './wol';

  const t = text.wol;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let wol: WolState | undefined = $state();
  let name = $state('');
  let mac = $state('');
  let sendTo: string | undefined = $state();
  let suggested = $state('');
  let port = $state(DEFAULT_PORT);
  let busy = $state(false);
  let error: string | undefined = $state();
  let sent: string | undefined = $state();
  let now = $state(Date.now());
  keep('wol.new', () => ({ name, mac, port }), (kept) => ({ name, mac, port } = kept));

  const connected = $derived(service.status?.state === 'connected');
  const canChange = $derived(service.canChange && !busy && wol !== undefined);
  const address = $derived((sendTo ?? suggested).trim());

  async function run(change: () => Promise<WolState>): Promise<boolean> {
    busy = true;
    error = undefined;
    sent = undefined;
    try {
      wol = await change();
      return true;
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      error = t.errors[code] ?? t.errors.other;
      return false;
    } finally {
      busy = false;
    }
  }

  async function wakeDevice(target: { name: string; mac: string; address: string; port: number }) {
    if (await run(() => wake(client, target))) sent = target.name || target.mac;
  }

  async function save() {
    const draft = { name: name.trim(), mac: mac.trim(), address, port };
    if (await run(() => saveDevice(client, draft))) {
      name = '';
      mac = '';
    }
  }

  onMount(() => {
    const stop = onWolChanged(client, (next) => (wol = next));
    const tick = window.setInterval(() => (now = Date.now()), 30_000);
    return () => {
      stop();
      window.clearInterval(tick);
    };
  });

  $effect(() => {
    if (!connected) return;
    wolState(client).then(
      (next) => (wol = next),
      () => {},
    );
    readAdapters(client).then(
      (list) => (suggested = defaultSendTo(list)),
      () => {},
    );
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}
{#snippet power()}
  <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v9"></path><path d="M6.3 6.3a8 8 0 1 0 11.4 0"></path></svg>
{/snippet}

<div class="wol">
  <h3 class="label">{t.saved}</h3>
  {#if wol && wol.devices.length === 0}
    <p class="empty">{t.noDevices}</p>
  {:else}
    <ul class="devices" aria-label={t.saved}>
      {#each wol?.devices ?? [] as device (device.id)}
        <li class="device">
          <div class="who">
            <span class="name">{device.name}</span>
            <span class="mac">{device.mac}</span>
          </div>
          <span class="when"
            >{device.last_woken_at ? t.woken(ago(device.last_woken_at, now)) : device.address}</span
          >
          <button
            class="button small"
            disabled={!canChange}
            aria-label={t.wakeDevice(device.name)}
            onclick={() => wakeDevice(device)}>{@render power()}{t.wake}</button
          >
          <button
            class="icon"
            disabled={!canChange}
            aria-label={t.remove(device.name)}
            title={t.remove(device.name)}
            onclick={() => run(() => removeDevice(client, device.id))}
          >
            <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"></path></svg>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="rule"></div>

  <div class="row">
    <div class="field grow">
      <label for="{id}-name" class="caption">{t.name}</label>
      <input id="{id}-name" placeholder={t.nameHint} bind:value={name} disabled={!canChange} />
    </div>
    <div class="field grow">
      <label for="{id}-mac" class="caption">{t.mac}</label>
      <input
        id="{id}-mac"
        class="mono"
        placeholder="70-85-C2-11-22-44"
        bind:value={mac}
        disabled={!canChange}
      />
    </div>
  </div>
  <div class="row">
    <div class="field grow">
      <label for="{id}-to" class="caption">{t.sendTo}</label>
      <input
        id="{id}-to"
        class="mono"
        value={address}
        disabled={!canChange}
        oninput={(event) => (sendTo = event.currentTarget.value)}
      />
    </div>
    <div class="field port">
      <label for="{id}-port" class="caption">{t.port}</label>
      <div class="select">
        <select
          id="{id}-port"
          value={port}
          disabled={!canChange}
          onchange={(event) => (port = Number(event.currentTarget.value))}
        >
          {#each PORTS as choice (choice)}
            <option value={choice}>{choice}</option>
          {/each}
        </select>
        {@render chevron()}
      </div>
    </div>
    <button class="button" disabled={!canChange || !name.trim() || !mac.trim()} onclick={save}
      >{t.save}</button
    >
    <button
      class="primary"
      disabled={!canChange || !mac.trim()}
      onclick={() => wakeDevice({ name: name.trim(), mac: mac.trim(), address, port })}
      >{@render power()}{t.wake}</button
    >
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="footer" aria-live="polite">
    {#if sent}
      <span class="status"><span class="dot" aria-hidden="true"></span>{t.sent(sent)}</span>
    {/if}
  </div>
</div>

<style>
  .wol {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .label {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .empty {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
    flex: 1;
  }
  .devices {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .device {
    height: 46px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 6px 0 10px;
    border-radius: 6px;
    background: var(--ctrl);
    flex: none;
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mac {
    font: 11px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
  }
  .when {
    font-size: 11.5px;
    color: var(--sub);
    white-space: nowrap;
  }
  .rule {
    border-top: 1px solid var(--ctrl-border);
    flex: none;
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    flex: none;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .port {
    width: 64px;
    flex: none;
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
  .button,
  .primary {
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
    flex: none;
  }
  .button.small {
    height: 28px;
    padding: 0 10px;
    background: var(--card);
  }
  .primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .icon {
    width: 26px;
    height: 26px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--sub);
    cursor: pointer;
    flex: none;
  }
  .icon:hover:not(:disabled) {
    background: var(--card);
    color: var(--text);
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .error {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
  .footer {
    min-height: 20px;
    display: flex;
    align-items: center;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
    flex: none;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--sub);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ok);
  }
</style>
