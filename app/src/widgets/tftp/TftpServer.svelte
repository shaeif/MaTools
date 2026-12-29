<script lang="ts">
  // The large File Server widget: the interface, TFTP, FTP, SFTP or HTTP, the
  // root folder, the sign-in (FTP, SFTP and HTTP), whether uploads and
  // replacing files are allowed, start/stop, and the transfers as they happen. Every change
  // is saved at once; the server runs in the MaTools Service and keeps going
  // while this widget is closed.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import { askToShow } from '../dhcp/dhcp';
  import {
    DEFAULT_ROOT,
    PORTS,
    PROTOCOLS,
    formatBytes,
    onTftpChanged,
    onTransfer,
    saveSettings,
    startTftp,
    stopTftp,
    tftpState,
    withTransfer,
    type TftpSettings,
    type TftpState,
    type Transfer,
  } from './tftp';

  const t = text.tftp;
  const client = useServiceClient();
  const service = useServiceState();
  const window = useWidgetWindow();
  const id = $props.id();

  let adapters: Adapter[] = $state([]);
  let server: TftpState | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();
  let rootDraft: string | undefined = $state();
  let userDraft: string | undefined = $state();
  let passwordDraft: string | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const running = $derived(server?.running ?? false);
  const canChange = $derived(service.canChange && !busy && server !== undefined);
  /** The saved settings, or what would be saved first. */
  const settings: TftpSettings | undefined = $derived.by(() => {
    if (server?.settings) return server.settings;
    const adapter =
      adapters.find((a) => a.connected && a.addresses.length > 0) ?? adapters[0];
    return adapter
      ? {
          adapter_id: adapter.id,
          root: DEFAULT_ROOT,
          allow_uploads: false,
          allow_overwrite: false,
          protocol: 'tftp',
          user_name: '',
          password: '',
        }
      : undefined;
  });
  const protocol = $derived(settings?.protocol ?? 'tftp');
  const signsIn = $derived(protocol !== 'tftp');

  function failed(reason: unknown) {
    const code = reason instanceof ServiceError ? reason.code : 'other';
    error =
      code === 'port_in_use'
        ? t.portInUse(t.protocols[protocol], PORTS[protocol])
        : (t.errors[code] ?? t.errors.other);
  }

  async function run(change: () => Promise<TftpState>) {
    busy = true;
    error = undefined;
    try {
      server = await change();
    } catch (reason) {
      failed(reason);
    } finally {
      busy = false;
    }
  }

  function change(partial: Partial<TftpSettings>) {
    if (!settings) return;
    const next = { ...settings, ...partial };
    run(async () => {
      const state = await saveSettings(client, next);
      rootDraft = undefined;
      userDraft = undefined;
      passwordDraft = undefined;
      return state;
    });
  }

  function commitRoot() {
    if (rootDraft === undefined || rootDraft === settings?.root) {
      rootDraft = undefined;
      return;
    }
    change({ root: rootDraft });
  }

  function commitSignIn() {
    const user_name = userDraft ?? settings?.user_name ?? '';
    const password = passwordDraft ?? settings?.password ?? '';
    if (user_name === settings?.user_name && password === settings?.password) {
      userDraft = undefined;
      passwordDraft = undefined;
      return;
    }
    change({ user_name: user_name.trim(), password });
  }

  async function browse() {
    const folder = await window.pickFolder(settings?.root);
    if (folder) change({ root: folder });
  }

  function toggle() {
    if (!settings) return;
    // What the fields show, also when they were never left (a screen reader
    // presses the switch without moving there): never serve another folder.
    const wanted: TftpSettings = {
      ...settings,
      root: rootDraft ?? settings.root,
      user_name: (userDraft ?? settings.user_name).trim(),
      password: passwordDraft ?? settings.password,
    };
    const unsaved =
      !server?.settings ||
      wanted.root !== settings.root ||
      wanted.user_name !== settings.user_name ||
      wanted.password !== settings.password;
    run(async () => {
      if (running) return stopTftp(client);
      if (unsaved) {
        server = await saveSettings(client, wanted);
        rootDraft = undefined;
        userDraft = undefined;
        passwordDraft = undefined;
      }
      return startTftp(client);
    });
  }

  function networkBoot() {
    askToShow('options');
    window.openWidget('dhcp', 'large').catch(() => {});
  }

  function refresh() {
    tftpState(client).then(
      (next) => (server = next),
      () => {},
    );
    readAdapters(client).then(
      (next) => (adapters = next),
      () => {},
    );
  }

  function describe(transfer: Transfer): string {
    if (transfer.status === 'failed') return t.failed(transfer.error ?? '');
    if (transfer.status === 'done') return t.done(formatBytes(transfer.transferred));
    return transfer.size
      ? t.progress(formatBytes(transfer.transferred), formatBytes(transfer.size))
      : formatBytes(transfer.transferred);
  }

  onMount(() => {
    const stops = [
      onTftpChanged(client, (next) => (server = next)),
      onTransfer(client, (transfer) => {
        if (server) server = { ...server, transfers: withTransfer(server.transfers, transfer) };
      }),
      onAdaptersChanged(client, (next) => (adapters = next)),
      client.onServerChanged((name) => {
        if (name === 'tftp') refresh();
      }),
    ];
    return () => stops.forEach((stop) => stop());
  });

  $effect(() => {
    if (connected) refresh();
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="tftp">
  <div class="block">
    <label for="{id}-interface" class="caption">{t.interface}</label>
    <div class="row">
      <div class="select grow">
        <select
          id="{id}-interface"
          value={settings?.adapter_id ?? ''}
          disabled={!canChange || adapters.length === 0}
          onchange={(event) => change({ adapter_id: event.currentTarget.value })}
        >
          {#if adapters.length === 0}
            <option value="">{t.noAdapters}</option>
          {/if}
          {#each adapters as adapter (adapter.id)}
            <option value={adapter.id}
              >{t.adapterOption(adapter.name, adapter.addresses[0]?.address)}</option
            >
          {/each}
        </select>
        {@render chevron()}
      </div>
      <button
        class="switch"
        aria-label={t.server}
        aria-pressed={running}
        disabled={!canChange || !settings}
        onclick={toggle}
      >
        <span aria-hidden="true">{running ? t.running : t.stopped}</span>
        <span class="track" class:on={running}><span class="knob"></span></span>
      </button>
    </div>
    <p class="status">
      <span class="dot" class:on={running} aria-hidden="true"></span>
      <span
        >{running && server?.address
          ? t.serving(t.protocols[protocol], server.address, PORTS[protocol])
          : t.stopped}</span
      >
    </p>
    {#if protocol === 'sftp' && server?.host_key}
      <p class="key mono" title={server.host_key}>{t.hostKey(server.host_key)}</p>
    {/if}
    {#if protocol === 'http' && running && server?.address}
      <p class="key mono" title={t.webAddress}>http://{server.address}/</p>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </div>

  <div class="block">
    <span id="{id}-protocol" class="caption">{t.protocol}</span>
    <div class="segments" role="radiogroup" aria-labelledby="{id}-protocol">
      {#each PROTOCOLS as choice (choice)}
        <label class="segment" class:on={protocol === choice}>
          <input
            type="radio"
            name="{id}-protocol"
            value={choice}
            checked={protocol === choice}
            disabled={!canChange || !settings}
            onchange={() => change({ protocol: choice })}
          />
          <span>{t.protocols[choice]}</span>
        </label>
      {/each}
    </div>
  </div>

  {#if signsIn}
    <div class="block">
      <span class="caption">{t.signIn}</span>
      <div class="row">
        <input
          class="grow"
          aria-label={t.userName}
          placeholder={t.userName}
          autocomplete="off"
          spellcheck="false"
          value={userDraft ?? settings?.user_name ?? ''}
          disabled={!canChange}
          oninput={(event) => (userDraft = event.currentTarget.value)}
          onblur={commitSignIn}
          onkeydown={(event) => event.key === 'Enter' && commitSignIn()}
        />
        <input
          class="grow"
          type="password"
          aria-label={t.password}
          placeholder={t.password}
          autocomplete="new-password"
          value={passwordDraft ?? settings?.password ?? ''}
          disabled={!canChange}
          oninput={(event) => (passwordDraft = event.currentTarget.value)}
          onblur={commitSignIn}
          onkeydown={(event) => event.key === 'Enter' && commitSignIn()}
        />
      </div>
      <p class="hint">{t.anyone}</p>
    </div>
  {/if}

  <div class="block">
    <label for="{id}-root" class="caption">{t.root}</label>
    <div class="row">
      <input
        id="{id}-root"
        class="grow mono"
        value={rootDraft ?? settings?.root ?? DEFAULT_ROOT}
        disabled={!canChange}
        oninput={(event) => (rootDraft = event.currentTarget.value)}
        onblur={commitRoot}
        onkeydown={(event) => event.key === 'Enter' && commitRoot()}
      />
      <button class="button" disabled={!canChange} onclick={browse}>{t.browse}</button>
    </div>
    <div class="row links">
      <button
        class="link"
        disabled={!settings}
        onclick={() => settings && window.openFolder(settings.root).catch(() => {})}
        >{t.openFolder}</button
      >
      {#if protocol === 'tftp'}
        <button class="link" onclick={networkBoot}>{t.networkBoot}</button>
      {/if}
    </div>
    <label class="check">
      <input
        type="checkbox"
        checked={settings?.allow_uploads ?? false}
        disabled={!canChange}
        onchange={(event) => change({ allow_uploads: event.currentTarget.checked })}
      />
      <span>{t.allowUploads}</span>
    </label>
    <label class="check">
      <input
        type="checkbox"
        checked={settings?.allow_overwrite ?? false}
        disabled={!canChange || !settings?.allow_uploads}
        onchange={(event) => change({ allow_overwrite: event.currentTarget.checked })}
      />
      <span>{t.allowOverwrite}</span>
    </label>
  </div>

  <h3 class="caption">{t.transfers}</h3>
  {#if (server?.transfers.length ?? 0) === 0}
    <p class="empty">{t.noTransfers}</p>
  {:else}
    <ul class="transfers" aria-label={t.transfers}>
      {#each server?.transfers ?? [] as transfer (transfer.id)}
        <li class="transfer" class:failed={transfer.status === 'failed'}>
          <span
            class="arrow"
            title={transfer.direction === 'download' ? t.download : t.upload}
            aria-label={transfer.direction === 'download' ? t.download : t.upload}
          >
            {#if transfer.direction === 'download'}
              <svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v16M5 13l7 7 7-7"></path></svg>
            {:else}
              <svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20V4M5 11l7-7 7 7"></path></svg>
            {/if}
          </span>
          <span class="what">
            <span class="file" title={transfer.file}>{transfer.file}</span>
            <span class="sub"
              >{transfer.direction === 'download'
                ? t.to(transfer.client)
                : t.from(transfer.client)} · {describe(transfer)}</span
            >
            {#if transfer.status === 'active' && transfer.size}
              <span
                class="bar"
                role="progressbar"
                aria-label={transfer.file}
                aria-valuemin="0"
                aria-valuemax={transfer.size}
                aria-valuenow={transfer.transferred}
                ><span style:width="{(100 * transfer.transferred) / transfer.size}%"></span></span
              >
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .tftp {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: none;
  }
  .caption {
    margin: 0;
    font-size: 11px;
    font-weight: 400;
    color: var(--sub);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .links {
    justify-content: space-between;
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
  select,
  input:not([type]),
  input[type='password'] {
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
    padding: 0 28px 0 8px;
  }
  input:not([type]),
  input[type='password'] {
    padding: 0 8px;
  }
  .segments {
    display: flex;
    height: 30px;
    box-sizing: border-box;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    overflow: hidden;
  }
  .segment {
    flex: 1;
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12.5px;
    cursor: pointer;
    border-left: 1px solid var(--ctrl-border);
  }
  .segment:first-child {
    border-left: 0;
  }
  .segment input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: inherit;
  }
  .segment.on {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .segment:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .segment:has(input:disabled) {
    cursor: default;
    opacity: 0.6;
  }
  .hint,
  .key {
    margin: 0;
    font-size: 11px;
    color: var(--sub);
  }
  .key {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace !important;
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
    flex: none;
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
    cursor: pointer;
  }
  .link:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .link:hover:not(:disabled) {
    text-decoration: underline;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    cursor: pointer;
  }
  .check input {
    width: 14px;
    height: 14px;
    margin: 0;
    accent-color: var(--accent);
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
  .error {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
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
  .empty {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .transfers {
    list-style: none;
    margin: -6px 0 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    border: 1px solid var(--ctrl-border);
    border-radius: 6px;
  }
  .transfer {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 7px 8px;
    border-bottom: 1px solid var(--ctrl-border);
  }
  .transfer:last-child {
    border-bottom: 0;
  }
  .arrow {
    display: flex;
    padding-top: 2px;
    color: var(--accent-text);
  }
  .failed .arrow {
    color: var(--danger);
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .file {
    font-family: 'JetBrains Mono', Consolas, monospace;
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sub {
    font-size: 11px;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .failed .sub {
    color: var(--danger);
  }
  .bar {
    display: block;
    height: 4px;
    margin-top: 2px;
    border-radius: 2px;
    background: var(--ctrl-border);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
</style>
