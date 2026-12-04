<script lang="ts">
  // The large DHCP Server widget: pick the interface, set the pool and the
  // options clients get, Save or Revert, and start or stop the server. The
  // server runs in the MaTools Service and keeps going while this widget is
  // closed.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import {
    defaultForm,
    dhcpState,
    formFromSettings,
    onDhcpChanged,
    poolSummary,
    readForm,
    saveSettings,
    startDhcp,
    startDhcpAnyway,
    stopDhcp,
    type DhcpForm,
    type DhcpState,
  } from './dhcp';

  const t = text.dhcp;
  const client = useServiceClient();
  const service = useServiceState();
  const window = useWidgetWindow();
  const id = $props.id();

  const FIELDS: { key: keyof DhcpForm; placeholder?: string }[] = [
    { key: 'poolStart' },
    { key: 'poolEnd' },
    { key: 'mask' },
    { key: 'lease', placeholder: t.placeholders.lease },
    { key: 'router', placeholder: t.placeholders.router },
    { key: 'dns', placeholder: t.placeholders.dns },
    { key: 'domain', placeholder: t.placeholders.optional },
    { key: 'wins', placeholder: t.placeholders.optional },
  ];

  let adapters: Adapter[] = $state([]);
  let server: DhcpState | undefined = $state();
  let pickedId: string | undefined = $state();
  let form: DhcpForm | undefined = $state();
  let busy = $state(false);
  let starting = $state(false);
  let error: string | undefined = $state();
  let toast: string | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const saved = $derived(server?.settings ?? null);
  const chosen = $derived.by(() => {
    const find = (id: string | null | undefined) => adapters.find((a) => a.id === id);
    return (
      find(pickedId) ??
      find(saved?.adapter_id) ??
      adapters.find((a) => !a.dhcp && a.connected) ??
      adapters.find((a) => !a.dhcp) ??
      adapters[0]
    );
  });
  /** What Revert goes back to: the saved settings on their interface, else the defaults. */
  const baseline = $derived(
    saved && chosen && saved.adapter_id === chosen.id ? formFromSettings(saved) : defaultForm(chosen),
  );
  const dirty = $derived(
    !!form && (!saved || saved.adapter_id !== chosen?.id || JSON.stringify(form) !== JSON.stringify(baseline)),
  );
  const usesDhcp = $derived(!!chosen?.dhcp);
  const canChange = $derived(service.canChange && !busy && server !== undefined);

  // A new interface or newly loaded settings reset the form.
  let formFor: string | undefined;
  $effect(() => {
    const key = `${chosen?.id}|${JSON.stringify(saved)}`;
    if (key !== formFor && chosen) {
      formFor = key;
      form = { ...baseline };
    }
  });

  function failed(reason: unknown) {
    const code = reason instanceof ServiceError ? reason.code : 'other';
    error = t.errors[code] ?? t.errors.other;
  }

  /** Saves the form; false if it can't be read or the service refused. */
  async function save(): Promise<boolean> {
    if (!form || !chosen) return false;
    const result = readForm(form, chosen.id);
    if (!result.ok) {
      error = result.problem;
      return false;
    }
    try {
      server = await saveSettings(client, result.settings);
      pickedId = undefined;
      return true;
    } catch (reason) {
      failed(reason);
      return false;
    }
  }

  async function onSave() {
    busy = true;
    error = undefined;
    toast = undefined;
    if (await save()) toast = server?.running ? t.reloaded : t.saved;
    busy = false;
  }

  function onRevert() {
    error = undefined;
    toast = undefined;
    pickedId = undefined;
    form = { ...(saved ? formFromSettings(saved) : defaultForm(chosen)) };
  }

  async function toggle() {
    if (!server) return;
    busy = true;
    error = undefined;
    toast = undefined;
    try {
      if (server.running) server = await stopDhcp(client);
      else if (!dirty || (await save())) {
        starting = true;
        server = await startDhcp(client);
      }
    } catch (reason) {
      failed(reason);
    } finally {
      busy = false;
      starting = false;
    }
  }

  async function startAnyway() {
    busy = true;
    error = undefined;
    toast = undefined;
    try {
      server = await startDhcpAnyway(client);
    } catch (reason) {
      failed(reason);
    } finally {
      busy = false;
    }
  }

  function pick(event: Event) {
    pickedId = (event.currentTarget as HTMLSelectElement).value;
    toast = undefined;
    error = undefined;
  }

  function edit(key: keyof DhcpForm, value: string) {
    if (!form) return;
    form[key] = value;
    toast = undefined;
  }

  function refresh() {
    dhcpState(client).then(
      (next) => (server = next),
      () => {},
    );
  }

  onMount(() => {
    const stops = [
      onDhcpChanged(client, (next) => (server = next)),
      onAdaptersChanged(client, (next) => (adapters = next)),
      client.onServerChanged((name) => {
        if (name === 'dhcp') refresh();
      }),
    ];
    return () => stops.forEach((stop) => stop());
  });

  $effect(() => {
    if (!connected) return;
    readAdapters(client).then(
      (next) => (adapters = next),
      () => {},
    );
    refresh();
  });
</script>

<div class="dhcp">
  <div class="interface">
    <label for="{id}-interface" class="caption">{t.interface}</label>
    <div class="row">
      <div class="select">
        <select
          id="{id}-interface"
          value={chosen?.id ?? ''}
          onchange={pick}
          disabled={busy || adapters.length === 0}
        >
          {#if adapters.length === 0}
            <option value="">{t.noAdapters}</option>
          {/if}
          {#each adapters as adapter (adapter.id)}
            <option value={adapter.id}
              >{t.adapterOption(adapter.name, adapter.addresses[0]?.address, adapter.dhcp)}</option
            >
          {/each}
        </select>
        <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
      </div>
      <button
        class="switch"
        aria-label={t.server}
        aria-pressed={server?.running ?? false}
        disabled={!canChange || (!server?.running && (usesDhcp || !chosen))}
        onclick={toggle}
      >
        <span aria-hidden="true">{server?.running ? t.running : t.stopped}</span>
        <span class="track" class:on={server?.running}><span class="knob"></span></span>
      </button>
    </div>
    {#if usesDhcp && !server?.running}
      <div class="warning" role="alert">
        <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2z"></path><path d="M12 10v5M12 18h.01"></path></svg>
        <span>{t.usesDhcp}</span>
        <button class="link" onclick={() => window.openWidget('ip-config', 'large')}>{t.setIp}</button>
      </div>
    {:else if starting}
      <p class="status" role="status">
        <span class="dot" aria-hidden="true"></span>
        <span class="grow">{t.checking}</span>
      </p>
    {:else if server?.foreign_server && !server.running}
      <div class="warning" role="alert">
        <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2z"></path><path d="M12 10v5M12 18h.01"></path></svg>
        <span>{t.foreign(server.foreign_server)}</span>
        <button class="link" disabled={!canChange} onclick={startAnyway}>{t.startAnyway}</button>
      </div>
    {:else if server}
      <p class="status">
        <span class="dot" class:on={server.running} aria-hidden="true"></span>
        <span class="grow"
          >{server.running && saved ? t.serving(poolSummary(saved)) : t.stopped}</span
        >
        <span>{t.leases(server.active_leases)}</span>
      </p>
    {/if}
  </div>

  <div class="tabs" role="tablist" aria-label={t.sections}>
    <button role="tab" aria-selected="true" class="tab on">{t.tabs.settings}</button>
  </div>

  {#if form}
    <div class="fields" role="tabpanel" aria-label={t.tabs.settings}>
      {#each FIELDS as field (field.key)}
        <div class="field">
          <label for="{id}-{field.key}">{t.fields[field.key]}</label>
          <input
            id="{id}-{field.key}"
            value={form[field.key]}
            placeholder={field.placeholder ?? ''}
            disabled={busy}
            oninput={(event) => edit(field.key, event.currentTarget.value)}
          />
        </div>
      {/each}
    </div>
  {/if}

  <div class="footer">
    <button class="button primary" disabled={!canChange || !form || !chosen} onclick={onSave}
      >{t.save}</button
    >
    <button class="button" disabled={busy || !dirty} onclick={onRevert}>{t.revert}</button>
    {#if error}
      <span class="error" role="alert">{error}</span>
    {:else if toast}
      <span class="toast" role="status">
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12l5 5L20 7"></path></svg>
        {toast}
      </span>
    {/if}
  </div>
</div>

<style>
  .dhcp {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .interface {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: none;
  }
  .caption,
  .field label {
    font-size: 11px;
    color: var(--sub);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .select {
    position: relative;
    flex: 1;
    min-width: 0;
    color: var(--sub);
  }
  .select svg {
    position: absolute;
    right: 10px;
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
    min-width: 0;
  }
  select {
    appearance: none;
    padding: 0 28px 0 8px;
  }
  input {
    padding: 0 8px;
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .switch {
    height: 28px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 4px;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    flex: none;
  }
  .switch:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .track {
    position: relative;
    width: 36px;
    height: 18px;
    box-sizing: border-box;
    border-radius: 9px;
    border: 1px solid var(--ctrl-line);
  }
  .track.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--ctrl-line);
  }
  .track.on .knob {
    left: 21px;
    background: var(--on-accent);
  }
  .warning {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--warn-soft);
    color: var(--warn-text);
    font-size: 12px;
  }
  .warning svg {
    flex: none;
  }
  .warning span {
    flex: 1;
  }
  .link {
    border: 0;
    background: transparent;
    padding: 0;
    color: var(--accent-text);
    font: inherit;
    font-weight: 600;
    text-decoration: underline;
    cursor: pointer;
    flex: none;
  }
  .status {
    margin: 0;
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
    background: var(--off);
    flex: none;
  }
  .dot.on {
    background: var(--ok);
  }
  .tabs {
    display: flex;
    gap: 16px;
    border-bottom: 1px solid var(--ctrl-border);
    flex: none;
  }
  .tab {
    height: 32px;
    padding: 0 2px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--sub);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }
  .tab.on {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
  .fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px 12px;
    align-content: start;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .footer {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .button {
    height: 30px;
    padding: 0 14px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
    flex: none;
  }
  .button.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .error {
    font-size: 12px;
    color: var(--danger);
    min-width: 0;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--ok-text);
  }
</style>
