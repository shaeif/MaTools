<script lang="ts">
  // The large DHCP Server widget: pick the interface, set the pool and the
  // options clients get, Save or Revert, and start or stop the server. The
  // server runs in the MaTools Service and keeps going while this widget is
  // closed.
  import { onMount } from 'svelte';
  import { keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import {
    COMMON_OPTIONS,
    defaultForm,
    dhcpLeases,
    onShowRequest,
    takeShowRequest,
    dhcpState,
    formFromSettings,
    onDhcpChanged,
    optionName,
    optionProblem,
    poolSummary,
    readForm,
    saveSettings,
    startDhcp,
    startDhcpAnyway,
    stopDhcp,
    timeLeft,
    type DhcpForm,
    type DhcpSettings,
    type LeaseInfo,
    type DhcpState,
    type OptionKind,
  } from './dhcp';

  const t = text.dhcp;
  const client = useServiceClient();
  const service = useServiceState();
  const window = useWidgetWindow();
  const id = $props.id();

  type TextField = Exclude<keyof DhcpForm, 'options' | 'reservedOnly' | 'authoritative'>;
  const FIELDS: { key: TextField; placeholder?: string }[] = [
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
  const asked = takeShowRequest();
  let tab: 'settings' | 'options' | 'leases' = $state('settings');
  keep('dhcp.tab', () => tab, (kept) => (tab = kept), oneOf('settings', 'options', 'leases'));
  if (asked) tab = asked;
  let leases: LeaseInfo[] = $state([]);
  let now = $state(Date.now());
  /** The option being added: a common code, or 'other'. */
  let adding: string = $state(String(COMMON_OPTIONS[0].code));
  let otherCode = $state('');
  let otherKind: OptionKind = $state('text');
  let addValue = $state('');

  const addKind = $derived(
    adding === 'other'
      ? otherKind
      : (COMMON_OPTIONS.find((c) => String(c.code) === adding)?.kind ?? 'text'),
  );
  /** What the server sends from the Settings tab, shown locked. */
  const locked = $derived.by(() => {
    if (!form) return [];
    const rows: { code: number; value: string }[] = [
      { code: 1, value: form.mask },
      { code: 3, value: form.router },
      { code: 6, value: form.dns },
      { code: 15, value: form.domain },
      { code: 44, value: form.wins },
      { code: 51, value: form.lease },
    ];
    return rows.filter((row) => row.value.trim() !== '');
  });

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
    // Reserving from the Leases tab saves at once; it mustn't undo edits.
    const key = `${chosen?.id}|${JSON.stringify({ ...saved, reservations: null })}`;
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
    const result = readForm(form, chosen.id, saved?.reservations ?? []);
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

  function addOption() {
    if (!form) return;
    const option = {
      code: adding === 'other' ? Number(otherCode.trim() || NaN) : Number(adding),
      kind: addKind,
      value: addValue,
    };
    const problem = optionProblem(option, form.options);
    toast = undefined;
    if (problem) {
      error = problem;
      return;
    }
    error = undefined;
    form.options = [...form.options, { ...option, value: option.value.trim() }];
    addValue = '';
    otherCode = '';
  }

  function removeOption(code: number) {
    if (!form) return;
    form.options = form.options.filter((o) => o.code !== code);
    toast = undefined;
    error = undefined;
  }

  function edit(key: TextField, value: string) {
    if (!form) return;
    form[key] = value;
    toast = undefined;
  }

  function refresh() {
    dhcpState(client).then(
      (next) => (server = next),
      () => {},
    );
    refreshLeases();
  }

  function refreshLeases() {
    dhcpLeases(client).then(
      (next) => (leases = next),
      () => {},
    );
  }

  /** Reservations not in use by a lease now. */
  const idleReservations = $derived(
    (saved?.reservations ?? []).filter((r) => !leases.some((l) => l.mac === r.mac)),
  );

  async function saveReservations(reservations: DhcpSettings['reservations']) {
    if (!saved) return;
    busy = true;
    error = undefined;
    toast = undefined;
    try {
      server = await saveSettings(client, { ...saved, reservations });
      refreshLeases();
    } catch (reason) {
      failed(reason);
    } finally {
      busy = false;
    }
  }

  function reserve(lease: LeaseInfo) {
    const others = (saved?.reservations ?? []).filter((r) => r.mac !== lease.mac);
    saveReservations([
      ...others,
      { mac: lease.mac, address: lease.address, name: lease.hostname },
    ]);
  }

  function unreserve(mac: string) {
    saveReservations((saved?.reservations ?? []).filter((r) => r.mac !== mac));
  }

  onMount(() => {
    const stops = [
      onShowRequest((next) => (tab = next)),
      onDhcpChanged(client, (next) => {
        server = next;
        refreshLeases();
      }),
      onAdaptersChanged(client, (next) => (adapters = next)),
      client.onServerChanged((name) => {
        if (name === 'dhcp') refresh();
      }),
    ];
    const ticking = setInterval(() => (now = Date.now()), 30_000);
    return () => {
      clearInterval(ticking);
      stops.forEach((stop) => stop());
    };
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
    {#each ['settings', 'options', 'leases'] as const as name (name)}
      <button
        role="tab"
        aria-selected={tab === name}
        class="tab"
        class:on={tab === name}
        onclick={() => (tab = name)}>{t.tabs[name]}</button
      >
    {/each}
  </div>

  {#if tab === 'leases'}
    <div class="leases" role="tabpanel" aria-label={t.tabs.leases}>
      {#if leases.length === 0 && idleReservations.length === 0}
        <p class="empty">{server?.running ? t.noLeases : t.noLeasesStopped}</p>
      {:else}
        <ul class="lease-list" aria-label={t.leasesList}>
          {#each leases as lease (lease.mac)}
            <li class="lease">
              <span class="who">
                <span class="host">{lease.hostname ?? t.unnamed}</span>
                <span class="mac">{lease.mac}</span>
              </span>
              <span class="where">
                <span class="address">{lease.address}</span>
                <span class="left">{t.timeLeft(timeLeft(lease.expires_at, now))}</span>
              </span>
              <button
                class="pin"
                class:on={lease.reserved}
                aria-pressed={lease.reserved}
                aria-label={t.reserveLabel(lease.address, lease.hostname ?? lease.mac)}
                title={lease.reserved ? t.reserved : t.reserve}
                disabled={!canChange || !saved}
                onclick={() => (lease.reserved ? unreserve(lease.mac) : reserve(lease))}
              >
                <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill={lease.reserved ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4h6l-1 6 4 3v2H6v-2l4-3z"></path><path d="M12 15v6"></path></svg>
              </button>
            </li>
          {/each}
          {#each idleReservations as reservation (reservation.mac)}
            <li class="lease idle">
              <span class="who">
                <span class="host">{reservation.name ?? t.unnamed}</span>
                <span class="mac">{reservation.mac}</span>
              </span>
              <span class="where">
                <span class="address">{reservation.address}</span>
                <span class="left">{t.notConnected}</span>
              </span>
              <button
                class="pin on"
                aria-pressed="true"
                aria-label={t.reserveLabel(reservation.address, reservation.name ?? reservation.mac)}
                title={t.reserved}
                disabled={!canChange}
                onclick={() => unreserve(reservation.mac)}
              >
                <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4h6l-1 6 4 3v2H6v-2l4-3z"></path><path d="M12 15v6"></path></svg>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {:else if form && tab === 'options'}
    <div class="options" role="tabpanel" aria-label={t.tabs.options}>
      <ul class="sent" aria-label={t.optionsSent}>
        {#each locked as row (row.code)}
          <li class="option locked">
            <span class="code">{row.code}</span>
            <span class="name">{t.lockedNames[row.code]}</span>
            <span class="value" title={row.value}>{row.value}</span>
            <span class="lock" title={t.fromSettings} aria-label={t.fromSettings}>
              <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="11" width="14" height="10" rx="2"></rect><path d="M8 11V7a4 4 0 0 1 8 0v4"></path></svg>
            </span>
          </li>
        {/each}
        {#each form.options as option (option.code)}
          <li class="option">
            <span class="code">{option.code}</span>
            <span class="name">{optionName(option.code)}</span>
            <span class="value" title={option.value}>{option.value}</span>
            <button
              class="remove"
              aria-label={t.removeOption(option.code)}
              disabled={busy}
              onclick={() => removeOption(option.code)}
            >
              <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"></path></svg>
            </button>
          </li>
        {/each}
      </ul>
      <div class="add">
        <div class="add-row">
          <div class="select grow">
            <select aria-label={t.optionToAdd} bind:value={adding} disabled={busy}>
              {#each COMMON_OPTIONS as common (common.code)}
                <option value={String(common.code)}>{common.code} · {common.name}</option>
              {/each}
              <option value="other">{t.otherOption}</option>
            </select>
            <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
          </div>
          {#if adding === 'other'}
            <input class="code-input" aria-label={t.optionCode} placeholder={t.placeholders.code} bind:value={otherCode} disabled={busy} />
            <div class="select kind">
              <select aria-label={t.valueType} bind:value={otherKind} disabled={busy}>
                <option value="text">{t.kinds.text}</option>
                <option value="addresses">{t.kinds.addresses}</option>
                <option value="hex">{t.kinds.hex}</option>
              </select>
              <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
            </div>
          {/if}
        </div>
        <div class="add-row">
          <input
            class="grow"
            aria-label={t.optionValue}
            placeholder={t.kindPlaceholders[addKind]}
            bind:value={addValue}
            disabled={busy}
            onkeydown={(event) => event.key === 'Enter' && addOption()}
          />
          <button class="button" disabled={busy} onclick={addOption}>{t.addOption}</button>
        </div>
      </div>
    </div>
  {:else if form}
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
      <label class="check wide">
        <input
          type="checkbox"
          checked={form.reservedOnly}
          disabled={busy}
          onchange={(event) => form && (form.reservedOnly = event.currentTarget.checked)}
        />
        <span>{t.reservedOnly}</span>
      </label>
      <label class="check wide">
        <input
          type="checkbox"
          checked={form.authoritative}
          disabled={busy}
          onchange={(event) => form && (form.authoritative = event.currentTarget.checked)}
        />
        <span>{t.authoritative}</span>
      </label>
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
  .options {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sent {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    border: 1px solid var(--ctrl-border);
    border-radius: 6px;
  }
  .option {
    display: grid;
    grid-template-columns: 28px 1fr minmax(0, 1.1fr) 22px;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    padding: 0 8px;
    font-size: 12px;
    border-bottom: 1px solid var(--ctrl-border);
  }
  .option:last-child {
    border-bottom: 0;
  }
  .option.locked {
    color: var(--sub);
  }
  .code {
    font-family: 'JetBrains Mono', Consolas, monospace;
    font-weight: 600;
  }
  .name,
  .value {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .value {
    font-family: 'JetBrains Mono', Consolas, monospace;
    font-size: 11.5px;
  }
  .lock {
    display: flex;
    justify-content: center;
    color: var(--sub);
  }
  .remove {
    width: 22px;
    height: 22px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--sub);
    cursor: pointer;
  }
  .remove:hover {
    background: var(--ctrl);
    color: var(--text);
  }
  .add {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: none;
  }
  .add-row {
    display: flex;
    gap: 6px;
  }
  .code-input {
    width: 56px;
    flex: none;
  }
  .select.kind {
    width: 104px;
    flex: none;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    cursor: pointer;
  }
  .check.wide {
    grid-column: 1 / -1;
  }
  .check input {
    width: 14px;
    height: 14px;
    margin: 0;
    accent-color: var(--accent);
  }
  .leases {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .empty {
    margin: 24px 8px;
    text-align: center;
    font-size: 12px;
    color: var(--sub);
  }
  .lease-list {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    border: 1px solid var(--ctrl-border);
    border-radius: 6px;
  }
  .lease {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--ctrl-border);
  }
  .lease:last-child {
    border-bottom: 0;
  }
  .lease.idle {
    color: var(--sub);
  }
  .who,
  .where {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .who {
    flex: 1;
  }
  .where {
    align-items: flex-end;
  }
  .host {
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mac,
  .address {
    font-family: 'JetBrains Mono', Consolas, monospace;
    font-size: 11.5px;
  }
  .mac,
  .left {
    font-size: 11px;
    color: var(--sub);
  }
  .pin {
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
  .pin.on {
    color: var(--accent-text);
  }
  .pin:hover:not(:disabled) {
    background: var(--ctrl);
  }
  .pin:disabled {
    cursor: default;
    opacity: 0.5;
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
