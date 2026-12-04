<script lang="ts">
  // The Quick Actions widget: one-click network fixes.
  import FixNetwork from './FixNetwork.svelte';
</script>

<div class="quick">
  <FixNetwork />
</div>

<style>
  .quick {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }
</style>
