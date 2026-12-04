<script lang="ts">
  // A one-time tip for a new user: the tray icon hides and shows widgets.
  // Dismissed for good with Got it (kept in this window's local storage).
  import { text } from '../../lib/text';

  const KEY = 'matools.tip.tray.dismissed';
  let shown = $state(globalThis.localStorage?.getItem(KEY) !== '1');

  function dismiss() {
    globalThis.localStorage?.setItem(KEY, '1');
    shown = false;
  }
</script>

{#if shown}
  <div class="tip" role="note">
    <span>{text.toolbox.tip}</span>
    <button onclick={dismiss}>{text.toolbox.gotIt}</button>
  </div>
{/if}

<style>
  .tip {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--soft);
    color: var(--text);
    font-size: 12px;
    line-height: 1.4;
  }
  .tip span {
    flex: 1;
  }
  button {
    flex: none;
    height: 26px;
    padding: 0 10px;
    border-radius: 4px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
</style>
