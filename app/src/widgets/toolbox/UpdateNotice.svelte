<script lang="ts">
  // "Update available" in the Toolbox: shown when the daily check found a
  // newer MaTools. Installing restarts the MaTools Service, so it happens
  // only on click, after saying which running servers will be interrupted.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import type { ServerName } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useWidgetWindow } from '../../lib/window/context';
  import type { AvailableUpdate } from '../../lib/window/widget-window';

  const t = text.toolbox.update;
  const client = useServiceClient();
  const window = useWidgetWindow();

  let update = $state<AvailableUpdate | null>(null);
  /** The servers that will be interrupted, while the technician decides. */
  let interrupted = $state<ServerName[] | undefined>();
  let installing = $state(false);
  let problem = $state<string | undefined>();

  onMount(() => {
    window.availableUpdate().then(
      (found) => (update = found),
      () => {},
    );
    return window.onUpdateAvailable((found) => (update = found));
  });

  async function ask() {
    problem = undefined;
    interrupted = await client.runningServers().catch(() => []);
  }

  async function install() {
    installing = true;
    problem = undefined;
    try {
      await window.installUpdate();
    } catch (reason) {
      installing = false;
      interrupted = undefined;
      problem = t.failed(reason instanceof Error ? reason.message : String(reason));
    }
  }
</script>

{#if update}
  <div class="update">
    {#if installing}
      <p class="installing" role="status" aria-label={t.status}>{t.installing(update.version)}</p>
    {:else if interrupted}
      <div class="confirm" role="group" aria-label={t.confirmLabel(update.version)}>
        <p>
          {interrupted.length
            ? t.interrupts(interrupted.map((server) => t.servers[server]).join(', '))
            : t.nothingInterrupted}
          {t.permission}
        </p>
        <div class="buttons">
          <button class="button primary" onclick={install}>{t.install}</button>
          <button class="button" onclick={() => (interrupted = undefined)}>{t.notNow}</button>
        </div>
      </div>
    {:else}
      <button class="available" onclick={ask}>
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11"></path><path d="M7 10l5 5 5-5"></path><path d="M5 20h14"></path></svg>
        <span>{t.available(update.version)}</span>
      </button>
    {/if}
    {#if problem}
      <p class="problem" role="alert">{problem}</p>
    {/if}
  </div>
{/if}

<style>
  .update {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .available {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 10px;
    border: 0;
    border-radius: 4px;
    background: var(--soft);
    color: var(--accent-text);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .confirm {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: 4px;
    background: var(--soft);
    font-size: 12px;
  }
  .confirm p,
  .installing,
  .problem {
    margin: 0;
  }
  .installing {
    font-size: 12px;
    color: var(--sub);
  }
  .problem {
    font-size: 12px;
    color: var(--danger);
  }
  .buttons {
    display: flex;
    gap: 8px;
  }
  .button {
    height: 28px;
    padding: 0 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .button.primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
</style>
