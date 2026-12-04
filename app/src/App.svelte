<script lang="ts">
  // One bundle serves every widget window. Each window's page address
  // (#/w/<tool>/<size>) says which widget it shows; see widgets/registry.ts.
  import type { ServiceClient } from './lib/service/client';
  import { provideServiceClient } from './lib/service/context';
  import { provideWidgetWindow } from './lib/window/context';
  import { parseRoute, routeHash } from './lib/window/route';
  import type { WidgetSize, WidgetWindow } from './lib/window/widget-window';
  import WidgetHost from './lib/window/WidgetHost.svelte';
  import { tools } from './widgets/registry';

  let { client, window: widgetWindow }: { client: ServiceClient; window: WidgetWindow } =
    $props();
  // svelte-ignore state_referenced_locally
  provideServiceClient(client);
  // svelte-ignore state_referenced_locally
  provideWidgetWindow(widgetWindow);

  const route = parseRoute(window.location.hash);
  const tool = (route && tools[route.tool]) || tools.toolbox;
  const size: WidgetSize =
    route && tool.sizes[route.size] ? route.size : (Object.keys(tool.sizes)[0] as WidgetSize);

  // Keep the address in step so a reload shows the same size.
  function rememberSize(next: WidgetSize) {
    history.replaceState(null, '', routeHash({ tool: tool.id, size: next }));
  }
</script>

<WidgetHost {tool} {size} onsizechange={rememberSize} />
