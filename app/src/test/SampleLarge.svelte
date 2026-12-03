<script lang="ts">
  import { useServiceState } from '../lib/service/state.svelte';

  const service = useServiceState();
</script>

<p>Large sample screen</p>
<button disabled={!service.canChange}>Apply sample</button>
