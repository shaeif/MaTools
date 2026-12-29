<script lang="ts">
  // The Hosts File widget: the entries as a list to switch on and off,
  // remove and add to. Nothing is written until Save, which backs the file
  // up first and can flush DNS afterwards. Revert reads the file again.
  import { keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import {
    hostsState,
    isAddress,
    isHostName,
    matches,
    sameEntries,
    saveHosts,
    type HostsEntry,
    type HostsState,
  } from './hosts';

  const t = text.hosts;
  const client = useServiceClient();
  const service = useServiceState();
  const widgetWindow = useWidgetWindow();
  const id = $props.id();

  let loaded: HostsState | undefined = $state();
  let draft: HostsEntry[] = $state([]);
  let failed = $state(false);
  let query = $state('');
  let address = $state('');
  let name = $state('');
  let addProblem: string | undefined = $state();
  let flushDns = $state(true);
  keep('hosts.search', () => query, (kept) => (query = kept));
  keep('hosts.flush', () => flushDns, (kept) => (flushDns = kept));
  let saving = $state(false);
  let status: { text: string; tone: 'ok' | 'warn' | 'error' } | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const changed = $derived(loaded !== undefined && !sameEntries(draft, loaded.entries));
  const shown = $derived(draft.filter((entry) => matches(entry, query)));

  function load() {
    hostsState(client).then(
      (state) => {
        loaded = state;
        draft = state.entries.map((e) => ({ ...e }));
        failed = false;
      },
      (reason) => {
        if (!(reason instanceof ServiceError && reason.code === 'not_running')) failed = true;
      },
    );
  }

  function toggle(entry: HostsEntry) {
    draft = draft.map((e) => (e === entry ? { ...e, enabled: !e.enabled } : e));
    status = undefined;
  }

  function remove(entry: HostsEntry) {
    draft = draft.filter((e) => e !== entry);
    status = undefined;
  }

  function add(event: SubmitEvent) {
    event.preventDefault();
    const a = address.trim();
    const n = name.trim();
    if (!isAddress(a)) {
      addProblem = t.badAddress;
      return;
    }
    if (!isHostName(n)) {
      addProblem = t.badName;
      return;
    }
    draft = [...draft, { line: null, enabled: true, address: a, names: [n], comment: null }];
    address = '';
    name = '';
    addProblem = undefined;
    status = undefined;
  }

  async function save() {
    if (!loaded) return;
    saving = true;
    try {
      const reply = await saveHosts(client, loaded.version, draft, flushDns);
      loaded = reply.state;
      draft = reply.state.entries.map((e) => ({ ...e }));
      status =
        reply.dns_flushed === false
          ? { text: t.savedNoFlush(reply.backup), tone: 'warn' }
          : { text: t.saved(reply.backup), tone: 'ok' };
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : '';
      status = { text: t.saveProblem(code), tone: 'error' };
    } finally {
      saving = false;
    }
  }

  function revert() {
    status = undefined;
    load();
  }

  async function openInNotepad() {
    try {
      await widgetWindow.openHostsFile();
    } catch {
      status = { text: t.notepadFailed, tone: 'error' };
    }
  }

  $effect(() => {
    if (connected) load();
  });
</script>

<div class="hosts">
  {#if failed}
    <p class="empty" role="alert">{t.unavailable}</p>
  {:else}
    <div class="top">
      <label for="{id}-search" class="hidden">{t.search}</label>
      <input id="{id}-search" type="search" placeholder={t.searchPlaceholder} bind:value={query} />
      <button class="button" onclick={openInNotepad}>
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 4h6v6M20 4l-9 9"></path><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"></path></svg>
        {t.openInNotepad}
      </button>
    </div>

    {#if loaded && draft.length === 0}
      <p class="empty">{t.noEntries}</p>
    {:else if loaded && shown.length === 0}
      <p class="empty">{t.noMatches}</p>
    {:else}
      <ul class="entries" aria-label={t.entries}>
        {#each shown as entry, i (entry.line ?? `new-${i}-${entry.names[0]}`)}
          {@const label = entry.names.join(' ')}
          <li class:off={!entry.enabled} class:added={entry.line === null}>
            <input
              id="{id}-on-{i}"
              type="checkbox"
              checked={entry.enabled}
              onchange={() => toggle(entry)}
            />
            <label for="{id}-on-{i}" class="hidden">{t.enable(label)}</label>
            <span class="address">{entry.address}</span>
            <span class="name" title={label}>{label}</span>
            {#if entry.comment}<span class="comment" title={entry.comment}>{entry.comment}</span>{/if}
            <button class="remove" aria-label={t.remove(label)} title={t.remove(label)} onclick={() => remove(entry)}>
              <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 6l12 12M18 6L6 18"></path></svg>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    <form class="add" onsubmit={add}>
      <div class="field address-field">
        <label for="{id}-address">{t.address}</label>
        <input id="{id}-address" class="mono" bind:value={address} aria-invalid={addProblem === t.badAddress} />
      </div>
      <div class="field">
        <label for="{id}-name">{t.hostname}</label>
        <input id="{id}-name" class="mono" bind:value={name} aria-invalid={addProblem === t.badName} />
      </div>
      <button class="button" type="submit" disabled={!loaded}>
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M5 12h14"></path></svg>
        {t.add}
      </button>
    </form>
    {#if addProblem}<p class="problem" role="alert">{addProblem}</p>{/if}

    <button class="toggle" aria-pressed={flushDns} onclick={() => (flushDns = !flushDns)}>
      <span class="toggle-text">{t.flushDns}</span>
      <span class="track" class:on={flushDns}><span class="knob"></span></span>
    </button>

    <div class="footer">
      <button class="button primary" disabled={!changed || saving} onclick={save}>{t.save}</button>
      <button class="button" disabled={saving || !loaded} onclick={revert}>{t.revert}</button>
      <span class="status {status?.tone ?? ''}" role="status">
        {#if status}
          {#if status.tone === 'ok'}
            <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"></path></svg>
          {:else}
            <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2L12 3z"></path><path d="M12 10v5M12 18h.01"></path></svg>
          {/if}
          {status.text}
        {:else if changed}
          {t.unsaved}
        {/if}
      </span>
    </div>
  {/if}
</div>

<style>
  .hosts {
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
  .hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  .top,
  .add {
    display: flex;
    gap: 8px;
  }
  .top {
    align-items: center;
  }
  .add {
    align-items: flex-end;
  }
  .top input {
    flex: 1;
  }
  input:not([type='checkbox']) {
    min-width: 0;
    width: 100%;
    height: 30px;
    box-sizing: border-box;
    padding: 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  input.mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  input[aria-invalid='true'] {
    border-color: var(--danger);
  }
  .field {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .address-field {
    flex: none;
    width: 130px;
  }
  .field label {
    font-size: 11px;
    color: var(--sub);
  }
  .problem {
    margin: -4px 0 0;
    font-size: 12px;
    color: var(--danger);
  }
  .button {
    flex: none;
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
  .button.primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .entries {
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
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 34px;
    padding: 0 6px;
    border-radius: 4px;
    font-size: 12.5px;
  }
  li:nth-child(odd) {
    background: var(--row-alt);
  }
  li input {
    flex: none;
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--accent);
  }
  .address {
    flex: none;
    width: 112px;
    font-family: 'JetBrains Mono', Consolas, monospace;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name {
    flex: 1;
    min-width: 0;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .comment {
    flex: none;
    max-width: 96px;
    font-size: 11px;
    color: var(--sub);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  li.off .address,
  li.off .name {
    color: var(--sub);
    font-weight: 400;
  }
  li.added .name::after {
    content: ' •';
    color: var(--accent);
  }
  .remove {
    flex: none;
    width: 26px;
    height: 26px;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--accent-text);
    cursor: pointer;
  }
  .remove:hover {
    background: var(--hover);
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 4px 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .toggle-text {
    flex: 1;
    font-size: 12.5px;
  }
  .track {
    position: relative;
    flex: none;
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
  .footer {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
  }
  .status {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 5px;
    font-size: 12px;
    color: var(--sub);
    text-align: right;
  }
  .status svg {
    flex: none;
  }
  .status.ok {
    color: var(--ok-text);
  }
  .status.warn {
    color: var(--warning);
  }
  .status.error {
    color: var(--danger);
  }
</style>
