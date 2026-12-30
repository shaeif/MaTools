<script lang="ts">
  // The Syslog widget: turn the receiver on UDP 514 on or off, pick the
  // adapter it listens on, and watch messages arrive live (newest first),
  // filtered by severity and device and searched by text. Pause and Clear
  // only change this view. Saving to files happens in the MaTools Service,
  // so it, like the receiver, keeps going while this widget is closed.
  import { onMount } from 'svelte';
  import { isText, keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import {
    formatSize,
    formatTime,
    onSyslogMessage,
    setSaving,
    severityGroup,
    severityTone,
    startSyslog,
    stopSyslog,
    syslogMessages,
    syslogState,
    type NewFile,
    type SaveSettings,
    type SeverityGroup,
    type SyslogMessage,
    type SyslogState,
  } from './syslog';

  /** As many as the service keeps. */
  const KEEP = 5000;
  /** Rows drawn at once. */
  const SHOWN = 300;
  /** How long to wait before reading the file size again after messages. */
  const WRITING_REFRESH_MS = 2000;
  const GROUPS: SeverityGroup[] = ['errors', 'warnings', 'info', 'debug'];
  const NEW_FILES: NewFile[] = ['every_day', 'every_hour', 'at10_mb', 'never'];
  const KEEP_CHOICES = [7, 30, 90];

  const t = text.syslog;
  const client = useServiceClient();
  const service = useServiceState();
  const window = useWidgetWindow();
  const id = $props.id();

  let adapters: Adapter[] = $state([]);
  let receiver: SyslogState | undefined = $state();
  let messages: SyslogMessage[] = $state([]);
  let pickedId: string | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();

  let groups: Record<SeverityGroup, boolean> = $state({
    errors: true,
    warnings: true,
    info: true,
    debug: false,
  });
  let device = $state('');
  let search = $state('');
  keep('syslog.adapter', () => pickedId, (kept) => (pickedId = kept), isText);
  keep('syslog.levels', () => groups, (kept) => (groups = kept));
  keep('syslog.search', () => search, (kept) => (search = kept));
  /** While paused, the view stops at this message id. */
  let pausedAt: number | undefined = $state();
  /** Messages up to this id were cleared from the view. */
  let clearedThrough = $state(0);
  /** The folder as typed, until it is sent. */
  let folderDraft: string | undefined = $state();
  let writingRefresh: ReturnType<typeof setTimeout> | undefined;

  const connected = $derived(service.status?.state === 'connected');
  const canChange = $derived(service.canChange && !busy && receiver !== undefined);
  /** The adapter shown: the running one, else the technician's pick, else the remembered one, else the first that reaches a network. */
  const chosenId = $derived.by(() => {
    const known = (id: string | null | undefined) =>
      id && adapters.some((a) => a.id === id) ? id : undefined;
    if (receiver?.running) return known(receiver.adapter_id) ?? receiver.adapter_id ?? undefined;
    return (
      known(pickedId) ??
      known(receiver?.adapter_id) ??
      (adapters.find((a) => a.connected && a.gateway) ?? adapters.find((a) => a.connected) ?? adapters[0])
        ?.id
    );
  });
  const inView = $derived(
    messages.filter((m) => m.id > clearedThrough && (pausedAt === undefined || m.id <= pausedAt)),
  );
  const devices = $derived([...new Set(inView.map((m) => m.device))].sort());
  const matching = $derived.by(() => {
    const words = search.trim().toLowerCase();
    return inView.filter(
      (m) =>
        groups[severityGroup(m.severity)] &&
        (device === '' || m.device === device) &&
        (words === '' ||
          m.text.toLowerCase().includes(words) ||
          m.device.toLowerCase().includes(words)),
    );
  });
  const shown = $derived(matching.slice(-SHOWN).reverse());
  const waiting = $derived(
    pausedAt === undefined ? 0 : messages.filter((m) => m.id > pausedAt!).length,
  );
  const saving = $derived(receiver?.saving);
  const keepChoices = $derived(
    saving?.keep_days && !KEEP_CHOICES.includes(saving.keep_days)
      ? [...KEEP_CHOICES, saving.keep_days].sort((a, b) => a - b)
      : KEEP_CHOICES,
  );

  function adapterLabel(adapter: Adapter): string {
    const address = adapter.addresses[0]?.address;
    return address ? `${adapter.name} – ${address}` : adapter.name;
  }

  function add(message: SyslogMessage) {
    const last = messages[messages.length - 1];
    if (last && message.id <= last.id) return;
    messages.push(message);
    if (messages.length > KEEP) messages.splice(0, messages.length - KEEP);
    if (receiver?.saving.enabled && writingRefresh === undefined) {
      writingRefresh = setTimeout(() => {
        writingRefresh = undefined;
        refreshState();
      }, WRITING_REFRESH_MS);
    }
  }

  function failed(reason: unknown) {
    const code = reason instanceof ServiceError ? reason.code : 'other';
    error = t.errors[code] ?? t.errors.other;
  }

  async function run(change: () => Promise<SyslogState>) {
    busy = true;
    error = undefined;
    try {
      receiver = await change();
    } catch (reason) {
      failed(reason);
    } finally {
      busy = false;
    }
  }

  function toggle() {
    if (!receiver) return;
    if (receiver.running) run(() => stopSyslog(client));
    else if (chosenId) {
      const adapterId = chosenId;
      run(() => startSyslog(client, adapterId));
    }
  }

  function pick(event: Event) {
    const next = (event.currentTarget as HTMLSelectElement).value;
    pickedId = next;
    // Moving a running receiver restarts it on the new address.
    if (receiver?.running && next !== receiver.adapter_id) run(() => startSyslog(client, next));
  }

  function changeSaving(change: Partial<SaveSettings>) {
    if (!receiver) return;
    const next = { ...$state.snapshot(receiver.saving), ...change };
    run(async () => {
      const state = await setSaving(client, next);
      folderDraft = undefined;
      return state;
    });
  }

  function commitFolder() {
    if (folderDraft === undefined || folderDraft === saving?.folder) {
      folderDraft = undefined;
      return;
    }
    changeSaving({ folder: folderDraft });
  }

  async function browse() {
    const folder = await window.pickFolder(saving?.folder);
    if (folder) changeSaving({ folder });
  }

  function togglePause() {
    pausedAt = pausedAt === undefined ? (messages[messages.length - 1]?.id ?? 0) : undefined;
  }

  function clearView() {
    clearedThrough = messages[messages.length - 1]?.id ?? clearedThrough;
    if (pausedAt !== undefined) pausedAt = clearedThrough;
  }

  function refreshState() {
    syslogState(client).then(
      (next) => (receiver = next),
      () => {},
    );
  }

  onMount(() => {
    const stops = [
      onSyslogMessage(client, add),
      onAdaptersChanged(client, (next) => (adapters = next)),
      client.onServerChanged((server) => {
        if (server === 'syslog') refreshState();
      }),
    ];
    return () => {
      stops.forEach((stop) => stop());
      clearTimeout(writingRefresh);
    };
  });

  $effect(() => {
    if (!connected) return;
    readAdapters(client).then(
      (next) => (adapters = next),
      () => {},
    );
    refreshState();
    // Also once the account is approved: until then the service keeps them.
    if (!service.canChange) return;
    syslogMessages(client).then(
      (received) => {
        // Anything that arrived as an event meanwhile is in the reply too.
        messages = received.slice(-KEEP);
      },
      () => {},
    );
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

{#snippet folderIcon(size: number)}
  <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"></path></svg>
{/snippet}

<div class="syslog">
  <div class="row">
    <div class="select grow">
      <label for="{id}-adapter" class="visually-hidden">{t.adapter}</label>
      <select
        id="{id}-adapter"
        value={chosenId}
        onchange={pick}
        disabled={busy || adapters.length === 0}
      >
        {#if adapters.length === 0}
          <option value="">{t.noAdapters}</option>
        {/if}
        {#each adapters as adapter (adapter.id)}
          <option value={adapter.id}>{adapterLabel(adapter)}</option>
        {/each}
      </select>
      {@render chevron()}
    </div>
    <button
      class="switch"
      aria-label={t.receiver}
      aria-pressed={receiver?.running ?? false}
      disabled={!canChange || (!receiver?.running && !chosenId)}
      onclick={toggle}
    >
      <span aria-hidden="true">{t.port}</span>
      <span class="track" class:on={receiver?.running}><span class="knob"></span></span>
    </button>
  </div>
  <p class="status">
    {#if receiver?.running && receiver.address}
      <span class="dot" aria-hidden="true"></span>{t.listening(receiver.address)}
    {:else if receiver}
      {t.stopped}
    {/if}
  </p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="row">
    <div class="chips" role="group" aria-label={t.severityFilter}>
      {#each GROUPS as group (group)}
        <button
          class="chip"
          class:on={groups[group]}
          aria-pressed={groups[group]}
          onclick={() => (groups[group] = !groups[group])}>{t.groups[group]}</button
        >
      {/each}
    </div>
    <div class="select device">
      <label for="{id}-device" class="visually-hidden">{t.device}</label>
      <select id="{id}-device" bind:value={device}>
        <option value="">{t.allDevices}</option>
        {#each devices as name (name)}
          <option value={name}>{name}</option>
        {/each}
        {#if device && !devices.includes(device)}
          <option value={device}>{device}</option>
        {/if}
      </select>
      {@render chevron()}
    </div>
  </div>
  <label for="{id}-search" class="visually-hidden">{t.search}</label>
  <input
    id="{id}-search"
    class="field"
    type="search"
    placeholder={t.searchPlaceholder}
    bind:value={search}
  />

  <div class="list" role="log" aria-label={t.messages}>
    {#each shown as message, index (message.id)}
      <div class="message" class:alt={index % 2 === 0}>
        <div class="line">
          <span class="time">{formatTime(message.received_at)}</span>
          <span class="device-name" title={message.from}>{message.device}</span>
          <span class="badge {severityTone(message.severity)}">{t.severities[message.severity]}</span>
        </div>
        <span class="text" title={message.text}>{message.text}</span>
      </div>
    {:else}
      <p class="empty">
        {inView.length > 0 ? t.noMatches : receiver?.running ? t.waiting : t.off}
      </p>
    {/each}
  </div>

  {#if saving}
    <section class="save" aria-label={t.save.title}>
      <div class="save-head">
        <span class="save-icon">{@render folderIcon(16)}</span>
        <span class="save-title" id="{id}-save">{t.save.title}</span>
        <button
          class="switch"
          aria-labelledby="{id}-save"
          aria-pressed={saving.enabled}
          disabled={!canChange}
          onclick={() => changeSaving({ enabled: !saving.enabled })}
        >
          <span class="track" class:on={saving.enabled}><span class="knob"></span></span>
        </button>
      </div>
      {#if saving.enabled}
        <div class="row bottom">
          <div class="field-group grow">
            <label for="{id}-folder">{t.save.folder}</label>
            <input
              id="{id}-folder"
              class="field mono"
              value={folderDraft ?? saving.folder}
              disabled={!canChange}
              oninput={(event) => (folderDraft = event.currentTarget.value)}
              onblur={commitFolder}
              onkeydown={(event) => event.key === 'Enter' && commitFolder()}
            />
          </div>
          <button class="button" disabled={!canChange} onclick={browse}
            >{@render folderIcon(14)}{t.save.browse}</button
          >
        </div>
        <div class="row bottom">
          <div class="field-group grow">
            <label for="{id}-new-file">{t.save.newFile}</label>
            <div class="select">
              <select
                id="{id}-new-file"
                value={saving.new_file}
                disabled={!canChange}
                onchange={(event) =>
                  changeSaving({ new_file: event.currentTarget.value as NewFile })}
              >
                {#each NEW_FILES as choice (choice)}
                  <option value={choice}>{t.save.newFiles[choice]}</option>
                {/each}
              </select>
              {@render chevron()}
            </div>
          </div>
          <div class="field-group keep">
            <label for="{id}-keep">{t.save.keep}</label>
            <div class="select">
              <select
                id="{id}-keep"
                value={String(saving.keep_days ?? 'forever')}
                disabled={!canChange}
                onchange={(event) => {
                  const value = event.currentTarget.value;
                  changeSaving({ keep_days: value === 'forever' ? null : Number(value) });
                }}
              >
                {#each keepChoices as days (days)}
                  <option value={String(days)}>{t.save.keepDays(days)}</option>
                {/each}
                <option value="forever">{t.save.forever}</option>
              </select>
              {@render chevron()}
            </div>
          </div>
        </div>
        {#if receiver?.save_failed}
          <p class="error" role="alert">{t.save.failed}</p>
        {/if}
        <div class="writing">
          <span class="caption">{t.save.nowWriting}</span>
          {#if receiver?.writing}
            <span class="file mono" title={receiver.writing.name}>{receiver.writing.name}</span>
            <span class="caption">{formatSize(receiver.writing.size)}</span>
          {:else}
            <span class="file">{t.save.nothingYet}</span>
          {/if}
          <button class="link" onclick={() => window.openFolder(saving.folder).catch(() => {})}
            ><svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 4h6v6M20 4l-9 9"></path><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"></path></svg
            >{t.save.openFolder}</button
          >
        </div>
      {/if}
    </section>
  {/if}

  <div class="row">
    <button class="button" aria-pressed={pausedAt !== undefined} onclick={togglePause}>
      {#if pausedAt === undefined}
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 5v14M16 5v14"></path></svg>{t.pause}
      {:else}
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7 5l12 7-12 7z"></path></svg>{t.resume}
      {/if}
    </button>
    <button class="button" onclick={clearView}>
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"></path></svg>{t.clear}
    </button>
    <span class="grow"></span>
    <span class="count">
      {pausedAt !== undefined ? t.paused(waiting) : t.count(matching.length, new Set(matching.map((m) => m.device)).size)}
    </span>
  </div>
</div>

<style>
  .syslog {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .row.bottom {
    align-items: flex-end;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .select {
    position: relative;
    color: var(--sub);
  }
  .select svg {
    position: absolute;
    right: 9px;
    top: 10px;
    pointer-events: none;
  }
  .device {
    width: 100px;
    flex: none;
  }
  select,
  .field {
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
    padding: 0 26px 0 8px;
  }
  .field {
    padding: 0 8px;
    flex: none;
  }
  .mono {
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
    opacity: 0.6;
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
  .status {
    margin: 0;
    min-height: 16px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--sub);
    flex: none;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
  }
  .error {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
    flex: none;
  }
  .chips {
    display: flex;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }
  .chip {
    height: 24px;
    padding: 0 7px;
    border-radius: 12px;
    border: 1px solid var(--ctrl-border);
    background: transparent;
    color: var(--sub);
    font: inherit;
    font-size: 11px;
    font-weight: 500;
    cursor: pointer;
    flex: none;
  }
  .chip.on {
    border-color: var(--accent);
    background: var(--soft);
    color: var(--accent-text);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .message {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 6px;
    border-radius: 4px;
  }
  .message.alt {
    background: var(--row-alt);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .time {
    font: 11px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
    flex: none;
  }
  .device-name {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .badge {
    padding: 1px 8px;
    border-radius: 10px;
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
    flex: none;
  }
  .badge.bad {
    background: var(--bad-soft);
    color: var(--bad-text);
  }
  .badge.warn {
    background: var(--warn-soft);
    color: var(--warn-text);
  }
  .badge.notice {
    background: var(--soft);
    color: var(--accent-text);
  }
  .badge.plain {
    background: var(--plain-soft);
    color: var(--sub);
  }
  .text {
    font: 11.5px 'JetBrains Mono', Consolas, monospace;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .empty {
    margin: auto 16px;
    text-align: center;
    font-size: 12px;
    color: var(--sub);
  }
  .save {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 12px;
    border-radius: 6px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    flex: none;
  }
  .save-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .save-icon {
    display: flex;
    color: var(--accent);
  }
  .save-title {
    flex: 1;
    font-size: 12.5px;
    font-weight: 600;
  }
  .field-group {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .field-group label,
  .caption {
    font-size: 11px;
    color: var(--sub);
  }
  .keep {
    width: 110px;
    flex: none;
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
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    flex: none;
  }
  .button:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .writing {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .file {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .link {
    height: 24px;
    padding: 0 4px;
    border: 0;
    background: transparent;
    color: var(--accent-text);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    flex: none;
  }
  .count {
    font-size: 11.5px;
    color: var(--sub);
  }
</style>
