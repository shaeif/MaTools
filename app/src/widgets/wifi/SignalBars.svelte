<script lang="ts">
  // Four rising bars, lit up to the signal's strength.
  import { text } from '../../lib/text';
  import { bars } from './wifi';

  let { signal }: { signal: number } = $props();
  const level = $derived(bars(signal));
</script>

<svg role="img" aria-label={text.wifi.bars(level)} width="19" height="14" viewBox="0 0 19 14">
  {#each [0, 1, 2, 3] as i (i)}
    <rect x={i * 5} y={10 - i * 3} width="3" height={4 + i * 3} rx="1" class:on={i < level}></rect>
  {/each}
</svg>

<style>
  svg {
    flex: none;
  }
  rect {
    fill: var(--ctrl-border);
  }
  rect.on {
    fill: var(--accent);
  }
</style>
