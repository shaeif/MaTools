<script lang="ts">
  // One widget window: the card with its title bar, and the tool's screen
  // at the chosen size. App.svelte picks the tool from the page address.
  import { onMount } from 'svelte';
  import type { Tool } from '../../widgets/tool';
  import { useWidgetWindow } from './context';
  import type { WidgetSize } from './widget-window';
  import { ServiceState, provideServiceState } from '../service/state.svelte';
  import WidgetFrame from '../ui/WidgetFrame.svelte';

  let { tool, size }: { tool: Tool; size: WidgetSize } = $props();

  const window = useWidgetWindow();
  const serviceState = new ServiceState();
  provideServiceState(serviceState);

  let pinned = $state(false);
  const screen = $derived(tool.sizes[size] ?? Object.values(tool.sizes)[0]!);

  onMount(() => {
    window.state().then((state) => {
      pinned = state.pinned;
    });
  });

  $effect(() => {
    window.show(screen.width, screen.height);
  });

  function togglePin() {
    pinned = !pinned;
    window.setPinned(pinned);
  }
</script>

<WidgetFrame {tool} {pinned} onpin={togglePin} width={screen.width} height={screen.height}>
  <screen.component />
</WidgetFrame>
