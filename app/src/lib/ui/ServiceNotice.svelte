<script lang="ts">
  // Shown at the top of every widget while the MaTools Service is not
  // running (with a way to start it) or is a different version.
  import { text } from '../text';
  import type { ServiceStatus } from '../service/client';

  let {
    status,
    onstart,
  }: {
    status: ServiceStatus | undefined;
    /** Resolves `false` if the service could not be started. */
    onstart: () => Promise<boolean>;
  } = $props();

  let starting = $state(false);
  let failed = $state(false);

  async function start() {
    starting = true;
    failed = false;
    failed = !(await onstart());
    starting = false;
  }
</script>

{#if status?.state === 'not_running'}
  <div class="notice" role="status">
    <span class="dot off" aria-hidden="true"></span>
    <div class="words">
      <div class="strong">{text.service.notRunning}</div>
      {#if failed}
        <div>{text.service.startFailed}</div>
      {:else}
        <div>{text.service.notRunningHint}</div>
      {/if}
      <button onclick={start} disabled={starting}>
        {starting ? text.service.starting : text.service.start}
      </button>
    </div>
  </div>
{:else if status?.state === 'version_mismatch'}
  <div class="notice" role="status">
    <span class="dot warn" aria-hidden="true"></span>
    <div class="words">
      <div class="strong">{text.service.versionMismatch(status.version, status.appVersion)}</div>
      <div>{text.service.versionMismatchHint}</div>
    </div>
  </div>
{/if}

<style>
  .notice {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--soft);
    font-size: 12px;
    color: var(--sub);
    flex: none;
  }
  .words {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .strong {
    color: var(--text);
    font-weight: 600;
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    margin-top: 5px;
    border-radius: 50%;
  }
  .dot.off {
    background: var(--danger);
  }
  .dot.warn {
    background: var(--warning);
  }
  button {
    align-self: flex-start;
    margin-top: 6px;
    height: 28px;
    padding: 0 12px;
    border: 0;
    border-radius: 4px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.6;
    cursor: default;
  }
</style>
