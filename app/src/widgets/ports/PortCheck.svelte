<script lang="ts">
  // The large Port Check widget: check ports on a host, or list the ports
  // this PC listens on.
  import { keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import CheckTab from './CheckTab.svelte';
  import ListenTab from './ListenTab.svelte';

  const t = text.ports;
  let tab: 'check' | 'listen' = $state('check');
  keep('ports.tab', () => tab, (kept) => (tab = kept), oneOf('check', 'listen'));
</script>

<div class="widget">
  <div class="tabs" role="tablist" aria-label={t.sections}>
    {#each ['check', 'listen'] as const as name (name)}
      <button
        role="tab"
        aria-selected={tab === name}
        class="tab"
        class:on={tab === name}
        onclick={() => (tab = name)}>{t.tabs[name]}</button
      >
    {/each}
  </div>
  <div class="panel" role="tabpanel" aria-label={t.tabs[tab]}>
    {#if tab === 'check'}
      <CheckTab />
    {:else}
      <ListenTab />
    {/if}
  </div>
</div>

<style>
  .widget {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }
  .tabs {
    display: flex;
    gap: 16px;
    border-bottom: 1px solid var(--ctrl-border);
    flex: none;
  }
  .tab {
    height: 32px;
    padding: 0 2px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--sub);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }
  .tab.on {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
  .panel {
    flex: 1;
    min-height: 0;
  }
</style>
