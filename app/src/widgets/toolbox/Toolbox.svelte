<script lang="ts">
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import type { ServiceStatus } from '../../lib/service/client';

  /** How often the Toolbox checks the service is still there. */
  const STATUS_POLL_MS = 3_000;

  const service = useServiceClient();
  let status: ServiceStatus | undefined = $state();

  onMount(() => {
    let stopped = false;
    const refresh = async () => {
      const next = await service.status();
      if (!stopped) status = next;
    };
    refresh();
    const timer = setInterval(refresh, STATUS_POLL_MS);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  });
</script>

<section class="card" aria-label={text.toolbox.widgetLabel}>
  <header class="title-bar" data-tauri-drag-region>
    <div class="app-icon" aria-hidden="true">
      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
        <rect x="3" y="7" width="18" height="13" rx="2"></rect>
        <path d="M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2M3 13h18"></path>
      </svg>
    </div>
    <h1>{text.toolbox.title}</h1>
  </header>

  <div class="service-status" role="status">
    {#if status === undefined}
      <span class="dot" aria-hidden="true"></span>
      <span>{text.service.connecting}</span>
    {:else if status.state === 'connected'}
      <span class="dot ok" aria-hidden="true"></span>
      <span>{text.service.connected(status.version)}</span>
    {:else}
      <span class="dot off" aria-hidden="true"></span>
      <div>
        <div class="strong">{text.service.notRunning}</div>
        <div class="hint">{text.service.notRunningHint}</div>
      </div>
    {/if}
  </div>
</section>

<style>
  .card {
    width: 376px;
    box-sizing: border-box;
    background: #fbfbfb;
    border: 1px solid rgba(0, 0, 0, 0.08);
    border-radius: 8px;
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.1);
    padding: 12px 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    color: #1b1b1b;
  }
  .title-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
  }
  .app-icon {
    width: 20px;
    height: 20px;
    border-radius: 4px;
    background: #005fb8;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  h1 {
    font-size: 13px;
    font-weight: 600;
    margin: 0;
    flex: 1;
  }
  .service-status {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    font-size: 12px;
    color: #5d5d5d;
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    margin-top: 5px;
    border-radius: 50%;
    background: #8a8a8a;
  }
  .dot.ok {
    background: #0f7b0f;
  }
  .dot.off {
    background: #c42b1c;
  }
  .strong {
    color: #1b1b1b;
    font-weight: 600;
  }
  .hint {
    margin-top: 2px;
  }
</style>
