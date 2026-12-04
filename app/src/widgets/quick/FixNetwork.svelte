<script lang="ts">
  // Quick Actions' "Fix network" section: a tile per fix, each reporting
  // its result on the status line below. Reset network asks first.
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { FIXES, clock, runFix, type Fix, type FixReply } from './quick';

  const t = text.quick;
  const client = useServiceClient();
  const service = useServiceState();

  let running: Fix | undefined = $state();
  let confirming = $state(false);
  let result: { tone: 'ok' | 'warn' | 'error'; text: string; at: string } | undefined = $state();

  const canRun = $derived(service.canChange && running === undefined);

  const icons: Record<Fix, string> = {
    flush_dns:
      '<circle cx="12" cy="12" r="9"></circle><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"></path>',
    renew_dhcp: '<path d="M20 12a8 8 0 1 1-2.34-5.66"></path><path d="M20 4v5h-5"></path>',
    clear_arp: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"></path>',
    reset_network: '<path d="M12 3l10 18H2L12 3z"></path><path d="M12 10v5M12 18h.01"></path>',
  };

  function done(reply: FixReply): string {
    return reply.fix === 'renew_dhcp' ? t.done.renew_dhcp(reply.adapters) : t.done[reply.fix];
  }

  async function run(fix: Fix) {
    confirming = false;
    running = fix;
    result = undefined;
    try {
      const reply = await runFix(client, fix);
      result = { tone: reply.restart_needed ? 'warn' : 'ok', text: done(reply), at: clock(new Date()) };
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      const detail = reason instanceof ServiceError ? reason.detail : '';
      const message = code === 'renew_failed' ? t.renewFailed(detail) : (t.errors[code] ?? t.errors.other);
      result = { tone: 'error', text: message, at: clock(new Date()) };
    } finally {
      running = undefined;
    }
  }

  function press(fix: Fix) {
    if (fix === 'reset_network') {
      confirming = true;
      result = undefined;
    } else {
      run(fix);
    }
  }
</script>

<section class="fix" aria-labelledby="fix-network">
  <h3 id="fix-network" class="label">{t.fixNetwork}</h3>
  <div class="tiles">
    {#each FIXES as fix (fix)}
      <button
        class="tile"
        class:warn={fix === 'reset_network'}
        disabled={!canRun}
        aria-describedby="fix-{fix}-hint"
        onclick={() => press(fix)}
      >
        <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{@html icons[fix]}</svg>
        <span class="words">
          <span class="title">{t.fixes[fix].title}</span>
          <span id="fix-{fix}-hint" class="hint">{running === fix ? t.working : t.fixes[fix].hint}</span>
        </span>
      </button>
    {/each}
  </div>

  {#if confirming}
    <div class="confirm" role="alertdialog" aria-labelledby="reset-ask" aria-describedby="reset-why">
      <p id="reset-ask" class="ask">{t.resetAsk}</p>
      <p id="reset-why" class="why">{t.resetWhy}</p>
      <div class="choices">
        <button class="button" onclick={() => (confirming = false)}>{t.cancel}</button>
        <button class="danger" onclick={() => run('reset_network')}>{t.resetConfirm}</button>
      </div>
    </div>
  {/if}

  <p class="status {result?.tone ?? ''}" role="status">
    {#if result}
      <span class="dot" aria-hidden="true"></span>{result.text} · {result.at}
    {/if}
  </p>
</section>

<style>
  .fix {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .label {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .tile {
    height: 58px;
    box-sizing: border-box;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--accent);
    display: flex;
    align-items: center;
    gap: 10px;
    text-align: left;
    font: inherit;
    cursor: pointer;
  }
  .tile.warn {
    color: var(--warning);
  }
  .tile:hover:not(:disabled) {
    background: var(--card);
  }
  .words {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text);
  }
  .hint {
    font-size: 11px;
    color: var(--sub);
  }
  .confirm {
    padding: 10px 12px;
    border-radius: 6px;
    background: var(--warn-soft);
    color: var(--warn-text);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ask {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .why {
    margin: 0;
    font-size: 11.5px;
  }
  .choices {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .button,
  .danger {
    height: 28px;
    padding: 0 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--card);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: #fff;
    font-weight: 600;
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .status {
    margin: 0;
    min-height: 18px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--sub);
  }
  .status.error {
    color: var(--danger);
  }
  .status.warn {
    color: var(--warning);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ok);
    flex: none;
  }
  .warn .dot {
    background: var(--warning);
  }
  .error .dot {
    background: var(--danger);
  }
</style>
