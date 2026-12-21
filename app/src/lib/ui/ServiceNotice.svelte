<script lang="ts">
  // Shown at the top of every widget while the MaTools Service is not
  // running (with a way to start it) or is a different version.
  // Also shown while this Windows account needs an administrator's
  // approval before MaTools changes the PC (ADR 0005), in tools that do.
  import { text } from '../text';
  import type { ApprovalResult, ServiceStatus } from '../service/client';

  let {
    status,
    onstart,
    approval,
    onapprove,
  }: {
    status: ServiceStatus | undefined;
    /** Resolves `false` if the service could not be started. */
    onstart: () => Promise<boolean>;
    /** Which of the tool's actions change the PC; omitted: none. */
    approval?: 'all' | 'some';
    /** Asks an administrator to approve this account. */
    onapprove?: () => Promise<ApprovalResult>;
  } = $props();

  let starting = $state(false);
  let failed = $state(false);
  let approving = $state(false);
  let approvalProblem = $state<ApprovalResult | undefined>();

  async function start() {
    starting = true;
    failed = false;
    failed = !(await onstart());
    starting = false;
  }

  async function approve() {
    if (!onapprove) return;
    approving = true;
    approvalProblem = undefined;
    const result = await onapprove();
    approvalProblem = result === 'approved' ? undefined : result;
    approving = false;
  }

  const needsApproval = $derived(
    approval !== undefined &&
      status?.state === 'connected' &&
      status.permission === 'not_approved',
  );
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
{:else if needsApproval}
  <div class="notice" role="status">
    <span class="dot warn" aria-hidden="true"></span>
    <div class="words">
      <div class="strong">{text.service.needsApproval}</div>
      {#if approvalProblem === 'cancelled'}
        <div>{text.service.approvalCancelled}</div>
      {:else if approvalProblem === 'failed'}
        <div>{text.service.approvalFailed}</div>
      {:else}
        <div>
          {approval === 'all' ? text.service.needsApprovalHint : text.service.someNeedApprovalHint}
        </div>
      {/if}
      <button onclick={approve} disabled={approving}>
        {approving ? text.service.approving : text.service.approve}
      </button>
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
