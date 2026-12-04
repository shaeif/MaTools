<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { text } from '../../lib/text';
  import type { ServerName } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import type { WidgetSize } from '../../lib/window/widget-window';
  import { tools } from '../registry';
  import AllowPing from './AllowPing.svelte';
  import TrayTip from './TrayTip.svelte';
  import UpdateNotice from './UpdateNotice.svelte';
  import { tiles, type Tile } from './tiles';

  // WidgetHost checks the service and shows the not-running and
  // version-mismatch notices; the Toolbox only adds the connected line.
  const service = useServiceState();
  const client = useServiceClient();
  const window = useWidgetWindow();
  const id = $props.id();
  const unavailableId = `${id}-unavailable`;
  const runningId = `${id}-running`;

  const running = new SvelteSet<ServerName>();
  const connected = $derived(service.status?.state === 'connected');

  onMount(() =>
    client.onServerChanged((server, on) => {
      if (on) running.add(server);
      else running.delete(server);
    }),
  );

  // Ask again each time the service (re)connects: servers may have started
  // or stopped while it was unreachable.
  $effect(() => {
    if (!connected) return;
    client.runningServers().then((servers) => {
      running.clear();
      for (const server of servers) running.add(server);
    });
  });

  function describedBy(tile: Tile, built: boolean): string | undefined {
    const ids = [
      ...(tile.server && running.has(tile.server) ? [runningId] : []),
      ...(built ? [] : [unavailableId]),
    ];
    return ids.length ? ids.join(' ') : undefined;
  }

  function open(tile: Tile) {
    const tool = tools[tile.id];
    if (!tool) return;
    // Every tool has a large widget; open that, else its first size.
    const size = (tool.sizes.large ? 'large' : Object.keys(tool.sizes)[0]) as WidgetSize;
    window.openWidget(tile.id, size);
  }
</script>

<div class="top">
  <div class="service-status" role="status">
    {#if service.status === undefined}
      <span class="dot" aria-hidden="true"></span>
      <span>{text.service.connecting}</span>
    {:else if service.status.state === 'connected'}
      <span class="dot ok" aria-hidden="true"></span>
      <span>{text.service.connected(service.status.version)}</span>
    {/if}
  </div>
  <button class="about" onclick={() => window.openWidget('about', 'large')}>{text.toolbox.about}</button>
</div>

<UpdateNotice />
<TrayTip />

<ul class="tiles" aria-label={text.toolbox.tools}>
  {#each tiles as tile (tile.id)}
    {@const built = tile.id in tools}
    <li>
      <button
        class="tile"
        class:unavailable={!built}
        aria-disabled={built ? undefined : 'true'}
        aria-describedby={describedBy(tile, built)}
        onclick={() => open(tile)}
      >
        {#if tile.server && running.has(tile.server)}
          <span class="running" aria-hidden="true"></span>
        {/if}
        <svg
          aria-hidden="true"
          width="18"
          height="18"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round">{@html tile.icon}</svg
        >
        <span class="name">{text.tools[tile.id]}</span>
      </button>
    </li>
  {/each}
</ul>
<AllowPing />
<span id={unavailableId} hidden>{text.toolbox.unavailable}</span>
<span id={runningId} hidden>{text.toolbox.running}</span>

<style>
  .top {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .service-status {
    flex: 1;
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
  .tiles {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }
  .tile {
    position: relative;
    width: 100%;
    height: 64px;
    box-sizing: border-box;
    padding: 8px 6px;
    border-radius: 6px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 5px;
    text-align: center;
    font-family: inherit;
    cursor: pointer;
  }
  .tile svg {
    color: var(--accent);
  }
  .running {
    position: absolute;
    top: 7px;
    right: 7px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
  }
  .tile:not(.unavailable):hover {
    background: var(--hover);
  }
  .tile.unavailable {
    cursor: default;
    color: var(--sub);
    border-style: dashed;
    opacity: 0.55;
  }
  .tile.unavailable svg {
    color: var(--sub);
  }
  .about {
    flex: none;
    padding: 0;
    border: 0;
    background: none;
    color: var(--sub);
    font: inherit;
    font-size: 12px;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  .about:hover {
    color: var(--text);
  }
  .name {
    font-size: 11px;
    font-weight: 600;
    line-height: 1.15;
  }
</style>
