<script lang="ts">
  // The medium IP Config widget: the chosen adapter's address, gateway and
  // mode, with one-click Presets (after an inline confirmation) and a way
  // to the full settings.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useResize, useWidgetMemory } from '../../lib/window/context';
  import { apply, checkAddress, describeLink } from './adapters';
  import { IpConfigLive } from './live.svelte';
  import type { Preset } from './presets';

  const t = text.ipConfig;
  const client = useServiceClient();
  const service = useServiceState();
  const resize = useResize();
  const live = new IpConfigLive(client, useWidgetMemory());

  let busy = $state(false);
  let confirming: { preset: Preset; question: string } | undefined = $state();
  let done: string | undefined = $state();
  let error: string | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const chosen = $derived(live.chosen);
  const main = $derived(chosen?.addresses[0]);

  async function pick(preset: Preset) {
    if (!chosen) return;
    done = error = undefined;
    let question = t.confirmPreset(preset.name, chosen.name);
    if (preset.address.mode === 'static') {
      busy = true;
      try {
        const answer = await checkAddress(client, chosen.id, preset.address.address);
        if (answer === 'in_use') question = `${t.inUse(preset.address.address)} ${question}`;
      } catch {
        // The check is a courtesy; applying still works without it.
      }
      busy = false;
    }
    confirming = { preset, question };
  }

  async function confirm() {
    if (!chosen || !confirming) return;
    const { preset } = confirming;
    confirming = undefined;
    busy = true;
    try {
      live.show(await apply(client, chosen.id, { address: preset.address, dns: preset.dns }));
      done = t.appliedPreset(preset.name);
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      error = t.errors[code] ?? t.errors.other;
    } finally {
      busy = false;
    }
  }

  onMount(() => live.listen());

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

{#if live.failed}
  <p class="note" role="alert">{t.unavailable}</p>
{:else if live.adapters && !chosen}
  <p class="note" role="status">{t.noAdapters}</p>
{:else if chosen}
  <div class="summary">
    <div class="main">
      <div class="line">
        <span class="dot" class:ok={chosen.connected} aria-hidden="true"></span>
        <span>{`${chosen.name} · ${describeLink(chosen)}`}</span>
      </div>
      <div class="address">
        <span>{main?.address ?? t.none}</span>{#if main}<span class="prefix">/{main.prefix}</span
          >{/if}
      </div>
      <div class="gateway">
        {t.gateway} <span class="mono">{chosen.gateway ?? t.none}</span>
      </div>
    </div>
    <div class="side">
      <span class="badge">{chosen.dhcp ? t.dhcpBadge : t.staticBadge}</span>
      {#if error}
        <span class="error" role="alert">{error}</span>
      {:else if done}
        <span class="done" role="status">
          <svg
            aria-hidden="true"
            width="12"
            height="12"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2.6"
            stroke-linecap="round"
            stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"></path></svg
          >
          {done}
        </span>
      {/if}
    </div>
  </div>

  <div class="row">
    {#if confirming}
      <div class="confirm">
        <span title={confirming.question}>{confirming.question}</span>
        <button class="secondary" onclick={() => (confirming = undefined)}>{t.cancel}</button>
        <button class="primary" onclick={confirm}>{t.confirm}</button>
      </div>
    {:else}
      <div class="chips" role="group" aria-label={t.presets}>
        {#each live.presets as preset (preset.id)}
          <button class="chip" disabled={busy || !service.canChange} onclick={() => pick(preset)}
            >{preset.name}</button
          >
        {/each}
      </div>
      {#if resize}
        <button class="secondary" aria-label={t.openFull} onclick={() => resize('large')}
          >{t.edit}</button
        >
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
  .summary {
    display: flex;
    align-items: flex-end;
    gap: 12px;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .line,
  .gateway {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--sub);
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
  .address {
    font: 500 24px 'JetBrains Mono', Consolas, monospace;
    letter-spacing: -0.5px;
    white-space: nowrap;
  }
  .prefix {
    color: var(--sub);
    font-size: 16px;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
    color: var(--text);
  }
  .side {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 4px;
    max-width: 130px;
  }
  .badge {
    padding: 2px 10px;
    border-radius: 10px;
    background: var(--soft);
    color: var(--accent-text);
    font-weight: 600;
    font-size: 11px;
  }
  .done,
  .error {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    text-align: right;
  }
  .done {
    color: var(--ok-text);
  }
  .error {
    color: var(--danger);
  }
  .row {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
  }
  .chips {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 6px;
    overflow: hidden;
  }
  .chip {
    flex: none;
    height: 28px;
    padding: 0 12px;
    border-radius: 14px;
    border: 1px solid var(--ctrl-border);
    background: var(--chip);
    color: var(--text);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  .chip:hover:not(:disabled) {
    border-color: var(--accent);
  }
  .chip:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .primary,
  .secondary {
    flex: none;
    height: 28px;
    border-radius: 4px;
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .primary {
    padding: 0 12px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .secondary {
    padding: 0 10px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
  }
  .confirm {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 0 0 10px;
    border-radius: 6px;
    background: var(--soft);
  }
  .confirm span {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
