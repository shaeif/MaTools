<script lang="ts">
  import { text } from '../../lib/text';
  import { useServiceState } from '../../lib/service/state.svelte';

  // WidgetHost checks the service and shows the not-running and
  // version-mismatch notices; the Toolbox only adds the connected line.
  const service = useServiceState();
</script>

<div class="service-status" role="status">
  {#if service.status === undefined}
    <span class="dot" aria-hidden="true"></span>
    <span>{text.service.connecting}</span>
  {:else if service.status.state === 'connected'}
    <span class="dot ok" aria-hidden="true"></span>
    <span>{text.service.connected(service.status.version)}</span>
  {/if}
</div>

<style>
  .service-status {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    font-size: 12px;
    color: var(--sub);
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    margin-top: 5px;
    border-radius: 50%;
    background: var(--off);
  }
  .dot.ok {
    background: var(--ok);
  }
</style>
