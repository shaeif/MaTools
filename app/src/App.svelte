<script lang="ts">
  import type { ServiceClient } from './lib/service/client';
  import { provideServiceClient } from './lib/service/context';
  import Toolbox from './widgets/toolbox/Toolbox.svelte';

  let { client }: { client: ServiceClient } = $props();
  // svelte-ignore state_referenced_locally
  provideServiceClient(client);
</script>

<!-- One bundle serves every widget window; later tickets route by the URL hash (#/w/<tool>/<size>). -->
<Toolbox />
