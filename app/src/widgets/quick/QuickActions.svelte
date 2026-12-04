<script lang="ts">
  // The Quick Actions widget: one-click network fixes and firewall switches.
  import Firewall from './Firewall.svelte';
  import FixNetwork from './FixNetwork.svelte';
</script>

<div class="quick">
  <FixNetwork />
  <div class="rule"></div>
  <Firewall />
</div>

<style>
  .quick {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    overflow-y: auto;
  }
  .rule {
    border-top: 1px solid var(--ctrl-border);
    flex: none;
  }
</style>
