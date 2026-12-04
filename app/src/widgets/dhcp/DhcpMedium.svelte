<script lang="ts">
  // The medium DHCP Server widget: whether it runs (with the switch), the
  // interface and pool, the lease count and the last client.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useResize } from '../../lib/window/context';
  import { poolSummary } from './dhcp';
  import { DhcpLive } from './live.svelte';

  const t = text.dhcp;
  const service = useServiceState();
  const resize = useResize();
  const live = new DhcpLive(useServiceClient());

  const connected = $derived(service.status?.state === 'connected');
  const state = $derived(live.state);
  const settings = $derived(state?.settings ?? null);
  const running = $derived(state?.running ?? false);
  const last = $derived(state?.last_client ?? null);

  onMount(() => live.listen());

  $effect(() => {
    if (connected) live.refresh();
  });
</script>

{#if state}
  <div class="medium">
    <div class="top">
      <span class="dot" class:on={running} aria-hidden="true"></span>
      <span class="state">{live.starting ? t.checking : running ? t.running : t.stopped}</span>
      <button
        class="switch"
        aria-label={t.server}
        aria-pressed={running}
        disabled={!service.canChange || live.busy || !settings}
        onclick={() => live.toggle()}
      >
        <span class="track" class:on={running}><span class="knob"></span></span>
      </button>
    </div>
    {#if !settings}
      <p class="note">{t.notSetUp}</p>
    {:else}
      <dl>
        <dt>{t.interfaceShort}</dt>
        <dd>
          {live.adapter
            ? t.adapterOption(live.adapter.name, live.adapter.addresses[0]?.address, false)
            : t.adapterGone}
        </dd>
        <dt>{t.pool}</dt>
        <dd class="mono">{poolSummary(settings)}</dd>
        <dt>{t.tabs.leases}</dt>
        <dd>
          {last
            ? `${t.leases(state.active_leases)} · ${t.lastClient(last.hostname ?? last.mac, last.address)}`
            : t.leases(state.active_leases)}
        </dd>
      </dl>
    {/if}
    {#if live.error}
      <p class="problem" role="alert">{live.error}</p>
    {:else if state.foreign_server && !running}
      <p class="problem" role="alert">
        <span>{t.foreignShort(state.foreign_server)}</span>
        <button class="link" disabled={live.busy} onclick={() => live.startAnyway()}
          >{t.startAnyway}</button
        >
      </p>
    {/if}
    {#if resize}
      <button class="more" aria-label={t.openFull} onclick={() => resize('large')}
        >{t.settings}</button
      >
    {/if}
  </div>
{/if}

<style>
  .medium {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 6px;
    height: 100%;
    min-height: 0;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .state {
    flex: 1;
    font-size: 13px;
    font-weight: 600;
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
  dl {
    margin: 0;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 3px 12px;
    font-size: 12px;
  }
  dt {
    color: var(--sub);
  }
  dd {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
    font-size: 11.5px;
  }
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .problem {
    margin: 0;
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: 11.5px;
    color: var(--warn-text);
  }
  .problem span {
    flex: 1;
    min-width: 0;
  }
  .link {
    border: 0;
    background: transparent;
    padding: 0;
    color: var(--accent-text);
    font: inherit;
    font-weight: 600;
    text-decoration: underline;
    cursor: pointer;
    flex: none;
  }
  .more {
    position: absolute;
    right: 0;
    bottom: 0;
    height: 26px;
    padding: 0 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .switch {
    border: 0;
    background: transparent;
    padding: 4px;
    cursor: pointer;
  }
  .switch:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .track {
    position: relative;
    display: block;
    width: 36px;
    height: 18px;
    box-sizing: border-box;
    border-radius: 9px;
    border: 1px solid var(--ctrl-line);
  }
  .track.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--ctrl-line);
  }
  .track.on .knob {
    left: 21px;
    background: var(--on-accent);
  }
</style>
