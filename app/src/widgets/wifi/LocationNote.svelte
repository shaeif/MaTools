<script lang="ts">
  // Why the Wi-Fi can't be shown yet: Windows treats the networks around as
  // the PC's location, and asks before an app may see them.
  import { text } from '../../lib/text';
  import { useWidgetWindow } from '../../lib/window/context';

  let { denied, brief = false }: { denied: boolean; brief?: boolean } = $props();

  const t = text.wifi;
  const window = useWidgetWindow();
</script>

<div class="location" role="status">
  <p>{denied ? t.locationDenied : t.locationAsking}</p>
  {#if !brief}<p class="why">{t.locationWhy}</p>{/if}
  {#if denied}
    <button onclick={() => window.openLocationSettings().catch(() => {})}>{t.locationOpen}</button>
  {/if}
</div>

<style>
  .location {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    font-size: 12px;
  }
  p {
    margin: 0;
  }
  .why {
    color: var(--sub);
  }
  button {
    padding: 5px 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
</style>
