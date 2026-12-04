<script lang="ts">
  // One bar per second of the test, scaled to the fastest second.
  let {
    values,
    seconds,
    label,
  }: { values: number[]; seconds: number; label: string } = $props();

  const WIDTH = 360;
  const HEIGHT = 70;
  const slots = $derived(Math.max(seconds, values.length, 1));
  const top = $derived(Math.max(1, ...values));
  const slot = $derived(WIDTH / slots);
  const gap = $derived(Math.min(6, slot * 0.2));
</script>

<svg role="img" aria-label={label} viewBox="0 0 {WIDTH} {HEIGHT}" preserveAspectRatio="none">
  {#each values as value, i (i)}
    {@const height = Math.max(1, (value / top) * (HEIGHT - 6))}
    <rect
      x={i * slot + gap / 2}
      y={HEIGHT - height}
      width={Math.max(1, slot - gap)}
      {height}
      rx="2"
      fill-opacity={0.55 + (0.45 * (i + 1)) / slots}
    ></rect>
  {/each}
</svg>

<style>
  svg {
    width: 100%;
    height: 70px;
    flex: none;
  }
  rect {
    fill: var(--accent);
  }
</style>
