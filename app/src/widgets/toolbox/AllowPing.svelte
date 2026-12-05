<script lang="ts">
  // The Toolbox's Allow ping switch and its Network profiles.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import {
    onPingChanged,
    pingSettings,
    setPing,
    type NetworkProfiles,
    type PingSettings,
  } from './ping';

  const t = text.toolbox.ping;
  const client = useServiceClient();
  const service = useServiceState();

  let settings: PingSettings | undefined = $state();
  let busy = $state(false);
  let error: string | undefined = $state();

  const connected = $derived(service.status?.state === 'connected');
  const chosen = $derived(
    settings
      ? (['domain', 'private', 'public'] as const).filter((p) => settings!.profiles[p])
      : [],
  );
  const summary = $derived.by(() => {
    if (!settings) return '';
    if (!settings.allowed) return t.blocked;
    const names = chosen.map((p) => t.profiles[p]).join(', ');
    return t.answers(names, settings.ipv6);
  });

  async function change(next: PingSettings) {
    busy = true;
    error = undefined;
    try {
      settings = await setPing(client, $state.snapshot(next));
    } catch {
      error = t.failed;
    } finally {
      busy = false;
    }
  }

  function toggleProfile(name: keyof NetworkProfiles) {
    if (!settings) return;
    change({ ...settings, profiles: { ...settings.profiles, [name]: !settings.profiles[name] } });
  }

  onMount(() => onPingChanged(client, (next) => (settings = next)));

  $effect(() => {
    if (!connected) return;
    pingSettings(client).then(
      (next) => (settings = next),
      () => {},
    );
  });
</script>

{#if settings}
  <div class="ping">
    <div class="head">
      <svg
        class:on={settings.allowed}
        aria-hidden="true"
        width="20"
        height="20"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        ><path d="M12 3l8 3v6c0 4.5-3.4 8-8 9-4.6-1-8-4.5-8-9V6l8-3z"></path><path
          d="M8.5 12.5l2.5 2.5 4.5-5"
        ></path></svg
      >
      <div class="words">
        <span class="title">{t.title}</span>
        <span class="sub">{summary}</span>
      </div>
      <button
        class="switch"
        aria-label={t.title}
        aria-pressed={settings.allowed}
        disabled={busy || !service.canChange}
        onclick={() => settings && change({ ...settings, allowed: !settings.allowed })}
      >
        <span aria-hidden="true">{settings.allowed ? t.on : t.off}</span>
        <span class="track" class:on={settings.allowed}><span class="knob"></span></span>
      </button>
    </div>
    <div class="profiles" class:off={!settings.allowed} role="group" aria-label={t.profilesLabel}>
      {#each ['domain', 'private', 'public'] as const as name (name)}
        {@const on = settings.profiles[name]}
        <button
          class="chip"
          class:on
          aria-pressed={on}
          disabled={!settings.allowed ||
            busy ||
            !service.canChange ||
            (on && chosen.length === 1)}
          onclick={() => toggleProfile(name)}>{t.profiles[name]}</button
        >
      {/each}
      <button
        class="chip"
        class:on={settings.ipv6}
        aria-pressed={settings.ipv6}
        disabled={!settings.allowed || busy || !service.canChange}
        onclick={() => settings && change({ ...settings, ipv6: !settings.ipv6 })}>{t.ipv6}</button
      >
    </div>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </div>
{/if}

<style>
  .ping {
    /* At the foot of the Toolbox, below any spare room. */
    margin-top: auto;
    border-top: 1px solid var(--ctrl-border);
    padding-top: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .head svg {
    flex: none;
    color: var(--off);
  }
  .head svg.on {
    color: var(--ok);
  }
  .words {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title {
    font-size: 13px;
    font-weight: 600;
  }
  .sub {
    font-size: 11px;
    color: var(--sub);
  }
  .switch {
    height: 28px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .switch:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .track {
    position: relative;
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
  .profiles {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 30px;
  }
  .profiles.off {
    opacity: 0.5;
  }
  .chip {
    height: 24px;
    padding: 0 10px;
    border-radius: 12px;
    border: 1px solid var(--ctrl-border);
    background: transparent;
    color: var(--sub);
    font: inherit;
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--accent);
    background: var(--soft);
    color: var(--accent-text);
  }
  .chip:disabled {
    cursor: default;
  }
  .error {
    margin: 0;
    padding-left: 30px;
    font-size: 11px;
    color: var(--danger);
  }
</style>
