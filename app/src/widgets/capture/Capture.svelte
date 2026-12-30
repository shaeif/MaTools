<script lang="ts">
  // The Packet Capture widget: pick an interface, what to capture and when
  // to stop, then watch the packets, look into them and sum them up. The
  // capture runs in the MaTools Service (or the app, without it), so it goes
  // on while this widget is closed. Capture files can be opened too.
  import { onMount } from 'svelte';
  import { isText, keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { csvName } from '../../lib/csv';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import {
    DISPLAY_FILTERS,
    allPackets,
    captureState,
    clearCapture,
    formatBytes,
    interfaces as readInterfaces,
    isSettings,
    onCaptureChanged,
    openCapture,
    saveCapture,
    startCapture,
    stopCapture,
    streamFilter,
    toCsv,
    type CaptureSettings,
    type CaptureState,
    type Interface,
    type Stream,
  } from './capture';
  import CaptureOptions from './CaptureOptions.svelte';
  import FollowStream from './FollowStream.svelte';
  import { PacketList } from './list.svelte';
  import Packets from './Packets.svelte';
  import Statistics from './Statistics.svelte';
  import './capture.css';

  /** How long typing a display filter rests before it is used. */
  const TYPING_MS = 300;

  const t = text.capture;
  const client = useServiceClient();
  const service = useServiceState();
  const window = useWidgetWindow();
  const id = $props.id();
  const list = new PacketList(client);
  const tabs = ['packets', 'statistics'] as const;

  let now: CaptureState | undefined = $state();
  let choices: Interface[] = $state([]);
  /** The settings for the next capture, once known. */
  let draft: CaptureSettings | undefined = $state();
  let options = $state(false);
  let tab: (typeof tabs)[number] = $state('packets');
  let shown = $state('');
  let followed: Stream | undefined = $state();
  let busy = $state(false);
  /** A file is being chosen or written. A capture can still be stopped. */
  let filing = $state(false);
  let error: string | undefined = $state();
  let note: string | undefined = $state();
  keep('capture.settings', () => draft, (kept) => (draft = kept), isSettings);
  keep('capture.options', () => options, (kept) => (options = kept));
  keep('capture.tab', () => tab, (kept) => (tab = kept), oneOf(...tabs));
  keep('capture.shown', () => shown, (kept) => (shown = kept), isText);

  const connected = $derived(service.status?.state === 'connected');
  const running = $derived(now?.running ?? false);
  const chosen = $derived(
    choices.find((i) => i.id === (running ? now?.settings : draft)?.interface_id) ?? choices[0],
  );
  const canChange = $derived(service.canChange && !busy && now !== undefined);
  const canFile = $derived(canChange && !filing);

  function name(choice: Interface): string {
    const what = choice.loopback ? t.loopback : (choice.name ?? choice.description);
    return choice.address ? `${what} – ${choice.address}` : what;
  }

  function explain(reason: unknown) {
    const { code, detail } =
      reason instanceof ServiceError ? reason : { code: 'other', detail: String(reason) };
    error =
      code === 'bad_filter'
        ? t.badFilter(detail)
        : code === 'bad_display_filter'
          ? t.badDisplayFilter(detail)
          : (t.errors[code] ?? t.errors.other);
  }

  async function run(action: () => Promise<CaptureState | string | void>) {
    busy = true;
    await attempt(action);
    busy = false;
  }

  /** Never rejects: what goes wrong is shown. */
  async function attempt(action: () => Promise<CaptureState | string | void>) {
    error = undefined;
    note = undefined;
    try {
      const outcome = await action();
      if (typeof outcome === 'string') note = outcome;
      else if (outcome) take(outcome);
    } catch (reason) {
      explain(reason);
    }
  }

  /** Like `run`, for what asks for a file first, however long that takes. */
  async function file(action: () => Promise<CaptureState | string | void>) {
    filing = true;
    await attempt(action);
    filing = false;
  }

  function take(next: CaptureState) {
    if (next.run !== now?.run) followed = undefined;
    now = next;
    draft ??= { ...next.settings };
    if (service.canChange) list.changed(next);
  }

  function toggle() {
    if (running) run(() => stopCapture(client));
    else if (draft && chosen) {
      const settings = { ...$state.snapshot(draft), interface_id: chosen.id };
      run(() => startCapture(client, settings));
    }
  }

  const openFile = () =>
    file(async () => {
      const path = await window.pickFile({
        filter: t.fileKind,
        extensions: ['pcap', 'pcapng', 'cap'],
        start: draft?.folder,
      });
      if (path) return openCapture(client, path);
    });

  const saveShown = () =>
    file(async () => {
      const folder = await window.pickFolder(draft?.folder);
      if (!folder) return;
      const saved = await saveCapture(client, shown, folder);
      return t.savedPackets(saved.packets, saved.file.name);
    });

  const exportCsv = () =>
    file(async () => {
      const path = await window.saveFile({
        name: csvName('packets', new Date()),
        filter: t.csvKind,
        extension: 'csv',
        contents: toCsv(await allPackets(client, shown), (n) => t.notes[n]),
      });
      return path ? t.savedFile(path) : undefined;
    });

  function showOnly(filter: string) {
    shown = filter;
    followed = undefined;
    tab = 'packets';
  }

  $effect(() => {
    const filter = shown;
    const typing = setTimeout(() => list.setFilter(filter), TYPING_MS);
    return () => clearTimeout(typing);
  });

  onMount(() => {
    list.setFilter(shown);
    return onCaptureChanged(client, take);
  });

  // Also once the account is approved, and Npcap may just be installed.
  $effect(() => {
    if (!connected || !service.canChange) {
      if (connected) captureState(client).then((next) => (now = next), () => {});
      return;
    }
    captureState(client).then(take, explain);
    refreshInterfaces();
  });

  function refreshInterfaces() {
    readInterfaces(client).then(
      (next) => (choices = next),
      () => (choices = []),
    );
  }

  async function lookAgain() {
    await captureState(client).then(take, explain);
    refreshInterfaces();
  }
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="capture">
  {#if now && !now.npcap}
    <div class="missing" role="note">
      <p><strong>{t.npcapMissing}</strong> {t.npcapWhy}</p>
      <div class="row">
        <button class="button primary" onclick={() => window.openNpcapDownload().catch(() => {})}
          >{t.npcapDownload}</button
        >
        <button class="button" onclick={lookAgain}>{t.lookAgain}</button>
      </div>
    </div>
  {/if}

  <div class="row">
    <div class="select grow">
      <select
        aria-label={t.interface}
        value={chosen?.id ?? ''}
        disabled={running || choices.length === 0 || !draft}
        onfocus={() => !running && refreshInterfaces()}
        onchange={(event) => draft && (draft.interface_id = event.currentTarget.value)}
      >
        {#if choices.length === 0}<option value="">{t.noInterfaces}</option>{/if}
        {#each choices as choice (choice.id)}
          <option value={choice.id}
            >{choice.connected ? name(choice) : t.notConnected(name(choice))}</option
          >
        {/each}
      </select>
      {@render chevron()}
    </div>
    <button
      class="button primary start"
      class:stop={running}
      disabled={!canChange || (!running && (!chosen || !now?.npcap))}
      onclick={toggle}
    >
      <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="currentColor">
        {#if running}<rect x="4" y="4" width="16" height="16" rx="2"></rect>{:else}<circle cx="12" cy="12" r="9"></circle>{/if}
      </svg>
      {running ? t.stop : t.start}
    </button>
    <button class="button" aria-expanded={options} onclick={() => (options = !options)}
      >{t.options}</button
    >
    <button class="button" disabled={!canFile || running} onclick={openFile}>{t.open}</button>
  </div>

  {#if draft}
    <CaptureOptions
      bind:settings={draft}
      disabled={running || !service.canChange}
      open={options}
      interfaceName={chosen?.name ?? chosen?.description ?? ''}
    />
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <p class="status" role="status">
    {#if note}
      {note}
    {:else if now?.opened}
      {t.showing(now.opened, now.packets)}{now.partial ? ` ${t.partial}` : ''}
    {:else if now && now.run > 0 && (running || now.packets > 0 || now.ended)}
      {#if running}<span class="dot" aria-hidden="true"></span>{/if}
      <span
        >{running ? t.capturing : now.ended ? t.ended[now.ended] : ''}
        {t.counts(now.packets, formatBytes(now.bytes))}{now.dropped > 0
          ? ` · ${t.dropped(now.dropped)}`
          : ''}</span
      >
      {#if now.file}
        {@const file = now.file}
        <button
          class="link"
          title={t.openFolder}
          onclick={() => window.openFolder(file.folder).catch(() => {})}
          >{file.name} ({formatBytes(file.size)})</button
        >
      {/if}
    {:else}
      {t.idle}
    {/if}
  </p>

  <div class="row view">
    <div class="tabs" role="tablist" aria-label={t.views}>
      {#each tabs as choice (choice)}
        <button role="tab" aria-selected={tab === choice} onclick={() => (tab = choice)}
          >{t.tabs[choice]}</button
        >
      {/each}
    </div>
    <input
      class="field mono grow"
      class:wrong={list.wrong !== undefined}
      type="search"
      spellcheck="false"
      autocomplete="off"
      aria-label={t.displayFilter}
      aria-invalid={list.wrong !== undefined}
      aria-describedby="{id}-wrong"
      placeholder={t.displayPlaceholder}
      bind:value={shown}
    />
    <div class="select common">
      <select
        aria-label={t.commonDisplay}
        value=""
        onchange={(event) => {
          shown = event.currentTarget.value;
          event.currentTarget.value = '';
        }}
      >
        <option value="" disabled>{t.common}</option>
        {#each DISPLAY_FILTERS as choice (choice.id)}
          <option value={choice.filter}>{t.displayFilters[choice.id]}</option>
        {/each}
      </select>
      {@render chevron()}
    </div>
  </div>
  <p class="error" id="{id}-wrong" hidden={list.wrong === undefined}>
    {list.wrong ? t.badDisplayFilter(list.wrong) : ''}
  </p>

  {#if followed}
    <FollowStream
      stream={followed}
      onclose={() => (followed = undefined)}
      onfilter={() => followed && showOnly(streamFilter(followed))}
    />
  {:else if tab === 'packets'}
    <Packets
      {list}
      {running}
      empty={now && now.packets > 0 ? t.noMatches : running ? t.waiting : t.nothing}
      onfollow={(stream) => (followed = stream)}
      onfilter={showOnly}
    />
    <div class="row">
      <button class="button" disabled={!canFile || list.rows.length === 0} onclick={saveShown}
        >{shown.trim() ? t.saveShown : t.saveAll}</button
      >
      <button class="button" disabled={!canFile || list.rows.length === 0} onclick={exportCsv}
        >{t.exportCsv}</button
      >
      <button
        class="button"
        disabled={!canChange || running || !now?.kept}
        onclick={() => run(() => clearCapture(client))}>{t.clear}</button
      >
      <span class="grow"></span>
      <span class="caption">{t.matching(list.matching, now?.packets ?? 0)}</span>
    </div>
  {:else}
    <Statistics
      filter={list.wrong === undefined ? shown : ''}
      state={now}
      onfollow={(stream) => (followed = stream)}
      onfilter={showOnly}
    />
  {/if}
</div>
