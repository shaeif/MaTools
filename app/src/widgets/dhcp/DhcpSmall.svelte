<script lang="ts">
  // The small DHCP Server widget: whether it runs and how many leases.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { DhcpLive } from './live.svelte';

  const t = text.dhcp;
  const service = useServiceState();
  const live = new DhcpLive(useServiceClient());

  const connected = $derived(service.status?.state === 'connected');
  const running = $derived(live.state?.running ?? false);

  onMount(() => live.listen());

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

{#if live.state}
  <div class="line">
    <span class="dot" class:on={running} aria-hidden="true"></span>
    <span>{running ? t.running : t.stopped}</span>
  </div>
  <div class="count">{live.state.active_leases}</div>
  <div class="sub">{t.leasesWord(live.state.active_leases)}</div>
{/if}

<style>
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    font-size: 12px;
    color: var(--sub);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--off);
    flex: none;
  }
  .dot.on {
    background: var(--ok);
  }
  .count {
    margin-top: 8px;
    font: 500 30px 'JetBrains Mono', Consolas, monospace;
    line-height: 1;
  }
  .sub {
    font-size: 12px;
    color: var(--sub);
  }
</style>
