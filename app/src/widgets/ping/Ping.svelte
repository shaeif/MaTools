<script lang="ts">
  // The large Ping & Traceroute widget: two tabs.
  import { keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import PingTab from './PingTab.svelte';
  import TraceTab from './TraceTab.svelte';

  const t = text.ping;
  let tab: 'ping' | 'trace' = $state('ping');
  keep('ping.tab', () => tab, (kept) => (tab = kept), oneOf('ping', 'trace'));
</script>

<div class="widget">
  <div class="tabs" role="tablist" aria-label={t.sections}>
    {#each ['ping', 'trace'] as const as name (name)}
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
    {#if tab === 'ping'}
      <PingTab />
    {:else}
      <TraceTab />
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
