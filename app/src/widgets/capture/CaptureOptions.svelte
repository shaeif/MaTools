<script lang="ts">
  // What to capture, how much of it, when to stop and where to save it. The
  // capture filter is always there; the rest only while `open`.
  import { text } from '../../lib/text';
  import { useWidgetWindow } from '../../lib/window/context';
  import { CAPTURE_FILTERS, tcpdumpCommand, type CaptureSettings } from './capture';

  interface Props {
    settings: CaptureSettings;
    disabled: boolean;
    open: boolean;
    interfaceName: string;
  }
  let { settings = $bindable(), disabled, open, interfaceName }: Props = $props();

  /** Enough for the headers, and some of the data. */
  const SNAPSHOTS = [96, 128, 256, 512];

  const t = text.capture;
  const window = useWidgetWindow();
  const id = $props.id();
  const snapshots = $derived(
    settings.snapshot !== null && !SNAPSHOTS.includes(settings.snapshot)
      ? [...SNAPSHOTS, settings.snapshot].sort((a, b) => a - b)
      : SNAPSHOTS,
  );

  type Limit = 'stop_packets' | 'stop_seconds' | 'stop_megabytes';
  const limits: Limit[] = ['stop_packets', 'stop_seconds', 'stop_megabytes'];
  /** What fits the service's numbers. */
  const MOST = 4_000_000_000;

  function limit(which: Limit, input: HTMLInputElement) {
    const number = Math.floor(input.valueAsNumber);
    settings[which] = number >= 1 ? Math.min(number, MOST) : null;
  }

  async function browse() {
    const folder = await window.pickFolder(settings.folder);
    if (folder) settings.folder = folder;
  }
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="row">
  <input
    class="field mono grow"
    type="text"
    spellcheck="false"
    autocomplete="off"
    aria-label={t.captureFilter}
    placeholder={t.capturePlaceholder}
    {disabled}
    bind:value={settings.filter}
  />
  <div class="select common">
    <select
      aria-label={t.commonCapture}
      value=""
      {disabled}
      onchange={(event) => {
        settings.filter = event.currentTarget.value;
        event.currentTarget.value = '';
      }}
    >
      <option value="" disabled>{t.common}</option>
      {#each CAPTURE_FILTERS as choice (choice.id)}
        <option value={choice.filter}>{t.captureFilters[choice.id]}</option>
      {/each}
    </select>
    {@render chevron()}
  </div>
</div>

{#if open}
  <section class="options" aria-label={t.options}>
    <div class="row bottom">
      <div class="labelled">
        <label for="{id}-snapshot">{t.snapshot}</label>
        <div class="select">
          <select
            id="{id}-snapshot"
            value={String(settings.snapshot ?? '')}
            {disabled}
            onchange={(event) => {
              const value = event.currentTarget.value;
              settings.snapshot = value === '' ? null : Number(value);
            }}
          >
            <option value="">{t.wholePackets}</option>
            {#each snapshots as bytes (bytes)}
              <option value={String(bytes)}>{t.firstBytes(bytes)}</option>
            {/each}
          </select>
          {@render chevron()}
        </div>
      </div>
      {#each limits as which (which)}
        <div class="labelled limit">
          <label for="{id}-{which}">{t.limits[which]}</label>
          <input
            id="{id}-{which}"
            class="field"
            type="number"
            min="1"
            placeholder={t.noLimit}
            value={settings[which] ?? ''}
            {disabled}
            onchange={(event) => limit(which, event.currentTarget)}
          />
        </div>
      {/each}
    </div>
    <label class="check"
      ><input type="checkbox" bind:checked={settings.promiscuous} {disabled} />{t.promiscuous}</label
    >
    <div class="row">
      <label class="check"
        ><input type="checkbox" bind:checked={settings.save} {disabled} />{t.save}</label
      >
      <input
        class="field mono grow"
        aria-label={t.folder}
        disabled={disabled || !settings.save}
        bind:value={settings.folder}
      />
      <button class="button" disabled={disabled || !settings.save} onclick={browse}
        >{t.browse}</button
      >
    </div>
    <p class="caption command">{t.sameAs} <code>{tcpdumpCommand(settings, interfaceName)}</code></p>
  </section>
{/if}
