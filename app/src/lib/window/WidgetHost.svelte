<script lang="ts">
  // One widget window: the card with its title bar, notices about the
  // MaTools Service, and the tool's screen at the chosen size. App.svelte
  // picks the tool from the page address.
  import { onMount } from 'svelte';
  import type { Tool } from '../../widgets/tool';
  import { useWidgetWindow } from './context';
  import type { WidgetSize } from './widget-window';
  import { useServiceClient } from '../service/context';
  import { ServiceState, provideServiceState } from '../service/state.svelte';
  import ServiceNotice from '../ui/ServiceNotice.svelte';
  import WidgetFrame from '../ui/WidgetFrame.svelte';

  /** How often each widget checks the service is still there. */
  const STATUS_POLL_MS = 3_000;

  let {
    tool,
    size,
    onsizechange,
  }: {
    tool: Tool;
    /** The size the window opened at. */
    size: WidgetSize;
    /** Called after the user picks another size (App keeps the address in step). */
    onsizechange?: (size: WidgetSize) => void;
  } = $props();

  const window = useWidgetWindow();
  const service = useServiceClient();
  const serviceState = new ServiceState();
  provideServiceState(serviceState);

  let pinned = $state(false);
  const screen = $derived(tool.sizes[size] ?? Object.values(tool.sizes)[0]!);

  let stopped = false;
  async function refreshStatus() {
    const next = await service.status();
    if (!stopped) serviceState.status = next;
  }

  onMount(() => {
    window.state().then((state) => {
      pinned = state.pinned;
    });
    refreshStatus();
    const timer = setInterval(refreshStatus, STATUS_POLL_MS);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  });

  $effect(() => {
    window.show(screen.width, screen.height);
  });

  function togglePin() {
    pinned = !pinned;
    window.setPinned(pinned);
  }

  async function startService() {
    const started = await service.startService();
    if (started) await refreshStatus();
    return started;
  }
</script>

<WidgetFrame {tool} {pinned} onpin={togglePin} width={screen.width} height={screen.height}>
  <ServiceNotice status={serviceState.status} onstart={startService} />
  <screen.component />
</WidgetFrame>
