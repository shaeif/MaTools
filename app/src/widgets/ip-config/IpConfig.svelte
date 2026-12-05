<script lang="ts">
  // The large IP Config widget: pick an adapter, see its link and address
  // settings (kept live by the service's adapters-changed events), and
  // switch it between DHCP and a fixed address after an inline
  // confirmation.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import {
    apply,
    checkAddress,
    formatSpeed,
    renew,
    type Adapter,
    type Ipv4Settings,
  } from './adapters';
  import { formFor, formFromSettings, freeAddress, readForm, type AddressForm } from './form';
  import { useWidgetMemory } from '../../lib/window/context';
  import { IpConfigLive } from './live.svelte';
  import { onScanEvents, scanState, type ScanState } from '../scanner/scanner';
  import {
    deletePreset,
    renamePreset,
    savePreset,
    type Preset,
  } from './presets';

  const t = text.ipConfig;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  const live = new IpConfigLive(client, useWidgetMemory(), (now, choiceChanged) => {
    if (choiceChanged) edited = false;
    if (now && !edited) form = formFor(now);
  });
  let form: AddressForm | undefined = $state();
  /** The technician changed the form: live updates no longer overwrite it. */
  let edited = $state(false);
  let busy: 'checking' | 'applying' | 'renewing' | undefined = $state();
  let confirming: { settings: Ipv4Settings; question: string; warning?: string } | undefined =
    $state();
  let done: string | undefined = $state();
  /** The footer's Preset editor: saving a new one, or renaming/deleting one. */
  let editor: { kind: 'save' } | { kind: 'edit'; id?: string } | undefined = $state();
  let presetName = $state('');
  let error: string | undefined = $state();
  /** The IP Scanner's latest scan, for offering a free address. */
  let scan: ScanState | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const chosen = $derived(live.chosen);
  const main = $derived(chosen?.addresses[0]);
  const link = $derived(
    chosen?.connected
      ? `${t.connected} · ${chosen.speed_bps ? formatSpeed(chosen.speed_bps) : '—'}`
      : `${t.disconnected} · ${t.noLink}`,
  );
  const isStatic = $derived(form?.mode === 'static');
  const free = $derived(form && isStatic ? freeAddress(form, scan) : null);
  const dnsAutomatic = $derived(form ? form.mode === 'dhcp' && form.dnsAutomatic : false);
  const result = $derived(form ? readForm(form) : undefined);
  const locked = $derived(
    !service.canChange || busy !== undefined || confirming !== undefined || editor !== undefined,
  );

  function pick(event: Event) {
    live.choose((event.currentTarget as HTMLSelectElement).value);
    edited = false;
    confirming = undefined;
    done = error = undefined;
    if (chosen) form = formFor(chosen);
  }

  function change(patch: Partial<AddressForm>) {
    if (!form) return;
    form = { ...form, ...patch };
    edited = true;
    done = error = undefined;
  }

  function failure(reason: unknown): string {
    const code = reason instanceof ServiceError ? reason.code : 'other';
    return t.errors[code] ?? t.errors.other;
  }

  async function startApply(preset?: Preset) {
    if (!chosen) return;
    let settings: Ipv4Settings;
    if (preset) {
      settings = { address: preset.address, dns: preset.dns };
      if (form) form = formFromSettings(settings, form);
      edited = true;
    } else if (result?.ok) {
      settings = result.settings;
    } else {
      return;
    }
    const name = chosen.name;
    done = error = undefined;
    let warning: string | undefined;
    if (settings.address.mode === 'static') {
      busy = 'checking';
      try {
        const answer = await checkAddress(client, chosen.id, settings.address.address);
        if (answer === 'in_use') warning = t.inUse(settings.address.address);
      } catch {
        // The check is a courtesy; applying still works without it.
      }
      busy = undefined;
    }
    const question = preset
      ? t.confirmPreset(preset.name, name)
      : settings.address.mode === 'static'
        ? t.confirmStatic(
            name,
            `${settings.address.address}/${settings.address.prefix}`,
            settings.address.gateway,
          )
        : chosen.dhcp && settings.dns !== null
          ? t.confirmDns(name)
          : t.confirmDhcp(name);
    confirming = { settings, question, warning };
  }

  async function confirmApply() {
    if (!chosen || !confirming) return;
    const { settings } = confirming;
    confirming = undefined;
    busy = 'applying';
    try {
      const next = await apply(client, chosen.id, settings);
      edited = false;
      live.show(next);
      done = t.applied;
    } catch (reason) {
      error = failure(reason);
    } finally {
      busy = undefined;
    }
  }

  async function renewLease() {
    if (!chosen) return;
    done = error = undefined;
    busy = 'renewing';
    try {
      live.show(await renew(client, chosen.id));
      done = t.renewed;
    } catch (reason) {
      error = failure(reason);
    } finally {
      busy = undefined;
    }
  }

  function openEditor(next: typeof editor) {
    editor = next;
    presetName = '';
    done = error = undefined;
  }

  function pickPreset(preset: Preset) {
    if (editor?.kind === 'edit') {
      editor = { kind: 'edit', id: preset.id };
      presetName = preset.name;
    } else {
      startApply(preset);
    }
  }

  async function presetChange(change: () => Promise<Preset[]>, message: string) {
    done = error = undefined;
    try {
      live.presets = await change();
      editor = undefined;
      done = message;
    } catch (reason) {
      error = failure(reason);
    }
  }

  function saveAsPreset() {
    if (!result?.ok) return;
    const settings = result.settings;
    presetChange(() => savePreset(client, presetName.trim(), settings), t.saved);
  }

  function renameChosenPreset() {
    if (editor?.kind !== 'edit' || !editor.id) return;
    const id = editor.id;
    presetChange(() => renamePreset(client, id, presetName.trim()), t.renamed);
  }

  function deleteChosenPreset() {
    if (editor?.kind !== 'edit' || !editor.id) return;
    const id = editor.id;
    presetChange(() => deletePreset(client, id), t.deleted);
  }

  onMount(() => {
    const stops = [
      live.listen(),
      onScanEvents(client, {
        changed: (next) => (scan = next),
        found: () => {},
        progress: () => {},
      }),
    ];
    return () => stops.forEach((stop) => stop());
  });

  // Ask again each time the service (re)connects.
  $effect(() => {
    if (!connected) return;
    live.refresh();
    scanState(client).then(
      (next) => (scan = next),
      () => {},
    );
  });
</script>

{#if live.adapters === undefined}
  {#if live.failed}
    <p class="note" role="alert">{t.unavailable}</p>
  {:else if connected}
    <p class="note" role="status">{t.loading}</p>
  {/if}
{:else if live.adapters.length === 0 || !chosen || !form}
  <p class="note" role="status">{t.noAdapters}</p>
{:else}
  <div class="adapter">
    <label for="{id}-adapter" class="visually-hidden">{t.adapter}</label>
    <div class="select">
      <select id="{id}-adapter" value={chosen.id} onchange={pick} disabled={busy !== undefined}>
        {#each live.adapters as adapter (adapter.id)}
          <option value={adapter.id}>{t.adapterOption(adapter.name, adapter.description)}</option>
        {/each}
      </select>
      <svg
        aria-hidden="true"
        width="12"
        height="12"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2.4"
        stroke-linecap="round"
        stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg
      >
    </div>
    <div class="live" role="status">
      <span class="dot" class:ok={chosen.connected} aria-hidden="true"></span>
      <span>{link}</span>
      {#if main}
        <span aria-hidden="true">·</span>
        <span class="mono strong">{main.address}/{main.prefix}</span>
      {/if}
      <span class="badge">{chosen.dhcp ? t.dhcpBadge : t.staticBadge}</span>
    </div>
    {#if chosen.mac}
      <div class="mac">
        <span>{t.mac}</span>
        <span class="mono">{chosen.mac}</span>
      </div>
    {/if}
  </div>

  <div class="segments" role="group" aria-label={t.addressMode}>
    <button
      class:on={!isStatic}
      aria-pressed={!isStatic}
      disabled={locked}
      onclick={() => change({ mode: 'dhcp', dnsAutomatic: true })}>{t.dhcp}</button
    >
    <button
      class:on={isStatic}
      aria-pressed={isStatic}
      disabled={locked}
      onclick={() => change({ mode: 'static', dnsAutomatic: false })}>{t.static}</button
    >
  </div>

  <div class="fields">
    <div class="field" class:off={!isStatic}>
      <div class="label-row">
        <label for="{id}-ip">{t.ipAddress}</label>
        {#if free && !locked}
          <button
            class="free"
            title={t.freeHint}
            aria-label={t.useFree(free)}
            onclick={() => change({ ip: free })}>{t.free(free)}</button
          >
        {/if}
      </div>
      <input
        id="{id}-ip"
        value={form.ip}
        oninput={(e) => change({ ip: e.currentTarget.value })}
        disabled={!isStatic || locked}
      />
    </div>
    <div class="field" class:off={!isStatic}>
      <label for="{id}-mask">{t.mask}</label>
      <input
        id="{id}-mask"
        value={form.mask}
        oninput={(e) => change({ mask: e.currentTarget.value })}
        disabled={!isStatic || locked}
      />
    </div>
    <div class="field" class:off={!isStatic}>
      <label for="{id}-gw">{t.gateway}</label>
      <input
        id="{id}-gw"
        value={form.gateway}
        placeholder={t.none}
        oninput={(e) => change({ gateway: e.currentTarget.value })}
        disabled={!isStatic || locked}
      />
    </div>
    <div class="field" class:off={isStatic}>
      <span class="label" id="{id}-dns-label">{t.dns}</span>
      <button
        class="toggle"
        aria-labelledby="{id}-dns-label"
        aria-pressed={dnsAutomatic}
        disabled={isStatic || locked}
        onclick={() => change({ dnsAutomatic: !dnsAutomatic })}
      >
        <span class="track" class:on={dnsAutomatic}><span class="knob"></span></span>
        {dnsAutomatic ? t.dnsAutomatic : t.dnsManual}
      </button>
    </div>
    <div class="field" class:off={dnsAutomatic}>
      <label for="{id}-dns1">{t.preferredDns}</label>
      <input
        id="{id}-dns1"
        value={form.dns1}
        placeholder={t.none}
        oninput={(e) => change({ dns1: e.currentTarget.value })}
        disabled={dnsAutomatic || locked}
      />
    </div>
    <div class="field" class:off={dnsAutomatic}>
      <label for="{id}-dns2">{t.alternateDns}</label>
      <input
        id="{id}-dns2"
        value={form.dns2}
        placeholder={t.optional}
        oninput={(e) => change({ dns2: e.currentTarget.value })}
        disabled={dnsAutomatic || locked}
      />
    </div>
  </div>

  {#if result && !result.ok}
    <p class="problem" id="{id}-problem">{result.problem}</p>
  {/if}

  <div class="presets" role="group" aria-label={t.presets}>
    <span class="presets-label" aria-hidden="true">{t.presets}</span>
    {#each live.presets as preset (preset.id)}
      <button
        class="chip"
        class:on={editor?.kind === 'edit' && editor.id === preset.id}
        aria-pressed={editor?.kind === 'edit' ? editor.id === preset.id : undefined}
        disabled={!service.canChange ||
          busy !== undefined ||
          confirming !== undefined ||
          editor?.kind === 'save'}
        onclick={() => pickPreset(preset)}>{preset.name}</button
      >
    {/each}
    {#if !editor}
      <button
        class="chip add"
        disabled={locked || !result?.ok}
        onclick={() => openEditor({ kind: 'save' })}>{t.savePreset}</button
      >
      {#if live.presets.length > 0}
        <button class="chip add" disabled={locked} onclick={() => openEditor({ kind: 'edit' })}
          >{t.editPresets}</button
        >
      {/if}
    {/if}
  </div>

  <div class="footer">
    {#if editor}
      <div class="editor">
        {#if editor.kind === 'edit' && !editor.id}
          <span class="hint">{t.pickPreset}</span>
        {:else}
          <input
            class="name"
            aria-label={t.presetName}
            placeholder={t.presetName}
            bind:value={presetName}
            maxlength="40"
          />
        {/if}
        {#if editor.kind === 'save'}
          <button class="secondary small" onclick={() => (editor = undefined)}>{t.cancel}</button>
          <button class="primary small" disabled={!presetName.trim()} onclick={saveAsPreset}
            >{t.save}</button
          >
        {:else}
          {#if editor.id}
            <button class="secondary small" onclick={deleteChosenPreset}>{t.delete}</button>
            <button
              class="primary small"
              disabled={!presetName.trim()}
              onclick={renameChosenPreset}>{t.rename}</button
            >
          {/if}
          <button class="secondary small" onclick={() => (editor = undefined)}>{t.done}</button>
        {/if}
      </div>
      {#if error}
        <span class="error editor-error" role="alert">{error}</span>
      {/if}
    {:else if confirming}
      <div class="confirm">
        {#if confirming.warning}
          <p class="warning" role="alert">{confirming.warning}</p>
        {/if}
        <div class="question">
          <span>{confirming.question}</span>
          <button class="secondary small" onclick={() => (confirming = undefined)}
            >{t.cancel}</button
          >
          <button class="primary small" onclick={confirmApply}>{t.confirm}</button>
        </div>
      </div>
    {:else}
      <button
        class="primary"
        disabled={locked || !result?.ok}
        aria-describedby={result && !result.ok ? `${id}-problem` : undefined}
        onclick={() => startApply()}>{t.apply}</button
      >
      <button
        class="secondary"
        disabled={locked || !chosen.dhcp || !chosen.connected || isStatic}
        onclick={renewLease}>{t.renew}</button
      >
      {#if busy}
        <span class="progress" role="status">{t[busy]}</span>
      {:else if error}
        <span class="error" role="alert">{error}</span>
      {:else if done}
        <span class="done" role="status">
          <svg
            aria-hidden="true"
            width="14"
            height="14"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2.4"
            stroke-linecap="round"
            stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"></path></svg
          >
          {done}
        </span>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  .adapter {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .select {
    position: relative;
    color: var(--sub);
  }
  .select svg {
    position: absolute;
    right: 11px;
    top: 10px;
    pointer-events: none;
  }
  select {
    width: 100%;
    height: 32px;
    appearance: none;
    box-sizing: border-box;
    padding: 0 32px 0 10px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font-family: inherit;
    font-size: 13px;
    font-weight: 600;
  }
  .live,
  .mac {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--sub);
    min-height: 18px;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--off);
  }
  .dot.ok {
    background: var(--ok);
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .strong {
    color: var(--text);
  }
  .badge {
    margin-left: auto;
    padding: 1px 8px;
    border-radius: 10px;
    background: var(--soft);
    color: var(--accent-text);
    font-weight: 600;
    font-size: 11px;
  }
  .segments {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px;
    padding: 3px;
    border-radius: 6px;
    background: var(--seg);
  }
  .segments button {
    height: 28px;
    border: 0;
    border-radius: 4px;
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    background: transparent;
    color: var(--sub);
  }
  .segments button.on {
    background: var(--seg-on);
    color: var(--text);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.12);
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    column-gap: 10px;
    row-gap: 8px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .field.off {
    opacity: 0.55;
  }
  .label-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
    min-width: 0;
  }
  .free {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--accent-text);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .field label {
    font-size: 11px;
    color: var(--sub);
  }
  input {
    height: 30px;
    min-width: 0;
    box-sizing: border-box;
    padding: 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font: 13px 'JetBrains Mono', Consolas, monospace;
  }
  .toggle {
    height: 30px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
  }
  .track {
    position: relative;
    flex: none;
    width: 36px;
    height: 18px;
    box-sizing: border-box;
    border-radius: 9px;
    border: 1px solid var(--ctrl-line);
  }
  .track.on {
    background: var(--accent);
    border-color: var(--accent);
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
  .field .label {
    font-size: 11px;
    color: var(--sub);
  }
  input:disabled,
  button:disabled {
    cursor: default;
  }
  .problem {
    margin: -4px 0 0;
    font-size: 12px;
    color: var(--danger);
  }
  .presets {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .presets-label {
    margin-right: 2px;
    font-size: 11px;
    color: var(--sub);
  }
  .chip {
    height: 26px;
    padding: 0 10px;
    border-radius: 13px;
    border: 1px solid var(--ctrl-border);
    background: var(--chip);
    color: var(--text);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  .chip.add {
    border: 1px dashed var(--ctrl-line);
    background: transparent;
    color: var(--sub);
    font-weight: 400;
  }
  .chip:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .editor {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .editor .name {
    flex: 1;
    min-width: 0;
    height: 28px;
    font: inherit;
    font-size: 12.5px;
  }
  .hint {
    flex: 1;
    font-size: 12px;
    color: var(--sub);
  }
  .footer {
    position: relative;
    margin-top: auto;
    min-height: 34px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .primary,
  .secondary {
    height: 32px;
    border-radius: 4px;
    font: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .primary {
    padding: 0 18px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .secondary {
    padding: 0 12px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
  }
  .primary:disabled,
  .secondary:disabled {
    opacity: 0.5;
  }
  .small {
    height: 28px;
    font-size: 12px;
  }
  .confirm {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px 4px 4px 10px;
    border-radius: 6px;
    background: var(--soft);
  }
  .question {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .question span {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .warning {
    margin: 2px 0 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--warning);
  }
  .editor-error {
    position: absolute;
    left: 0;
    bottom: 100%;
    margin-bottom: 2px;
  }
  .progress,
  .error,
  .done {
    margin-left: auto;
    font-size: 12px;
    min-width: 0;
  }
  .progress {
    color: var(--sub);
  }
  .error {
    color: var(--danger);
  }
  .done {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--ok-text);
  }
</style>
