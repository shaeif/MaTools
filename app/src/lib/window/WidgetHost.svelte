<script lang="ts">
  // One widget window: the card with its title bar and options, notices
  // about the MaTools Service, and the tool's screen at the chosen size.
  // App.svelte picks the tool from the page address.
  import { onMount } from 'svelte';
  import type { Tool } from '../../widgets/tool';
  import { provideResize, provideWidgetMemory, useWidgetWindow } from './context';
  import type { Preferences, ThemeChoice, WidgetSize } from './widget-window';
  import { useServiceClient } from '../service/context';
  import { ServiceState, provideServiceState } from '../service/state.svelte';
  import ServiceNotice from '../ui/ServiceNotice.svelte';
  import WidgetFrame from '../ui/WidgetFrame.svelte';
  import WidgetOptions from '../ui/WidgetOptions.svelte';
  import { themeColours, themeStyle, watchWindowsDark } from './theme';

  /** How often each widget checks the service is still there. */
  const STATUS_POLL_MS = 3_000;
  const SIZE_ORDER: WidgetSize[] = ['small', 'medium', 'large'];

  let {
    tool,
    size: openedAt,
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

  // svelte-ignore state_referenced_locally
  let size = $state(openedAt);
  let pinned = $state(false);
  let preferences: Preferences = $state({ theme: 'system', restoreAtSignIn: true, accent: null });
  const sizes = $derived(SIZE_ORDER.filter((s) => tool.sizes[s]));
  const screen = $derived(tool.sizes[size] ?? tool.sizes[sizes[0]]!);

  const windowsTheme = watchWindowsDark((dark) => (windowsDark = dark));
  let windowsDark = $state(windowsTheme.dark);
  const colours = $derived(themeStyle(themeColours(preferences, windowsDark)));

  let stopped = false;
  async function refreshStatus() {
    const next = await service.status();
    if (!stopped) serviceState.status = next;
  }

  onMount(() => {
    window.state().then((state) => {
      pinned = state.pinned;
      preferences = state.preferences;
    });
    const stopListening = window.onPreferencesChanged((next) => {
      preferences = next;
    });
    refreshStatus();
    const timer = setInterval(refreshStatus, STATUS_POLL_MS);
    return () => {
      stopped = true;
      clearInterval(timer);
      stopListening();
      windowsTheme.stop();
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

  function changeSize(next: WidgetSize) {
    size = next;
    window.changeSize(next);
    onsizechange?.(next);
  }
  provideResize(changeSize);
  provideWidgetMemory();

  function changeTheme(theme: ThemeChoice) {
    preferences = { ...preferences, theme };
    window.setTheme(theme);
  }

  function changeRestore(on: boolean) {
    preferences = { ...preferences, restoreAtSignIn: on };
    window.setRestoreAtSignIn(on);
  }
</script>

<WidgetFrame
  {tool}
  {pinned}
  {colours}
  onpin={togglePin}
  onclose={() => window.close()}
  width={screen.width}
  height={screen.height}
>
  {#snippet options(close: () => void, id: string)}
    <WidgetOptions
      {id}
      {sizes}
      {size}
      {preferences}
      onsize={changeSize}
      ontheme={changeTheme}
      onrestore={changeRestore}
      onclosewidget={() => window.close()}
      ondismiss={close}
    />
  {/snippet}
  {#if !tool.offline}
    <ServiceNotice status={serviceState.status} onstart={startService} />
  {/if}
  <screen.component />
</WidgetFrame>
