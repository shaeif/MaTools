<script lang="ts">
  // A small line of the latest reply times; pings without an answer drop
  // to the bottom.
  let {
    values,
    width,
    height,
    label,
    bad = false,
  }: {
    values: (number | null)[];
    width: number;
    height: number;
    label: string;
    bad?: boolean;
  } = $props();

  const points = $derived.by(() => {
    if (values.length < 2) return '';
    const top = Math.max(1, ...values.map((v) => v ?? 0));
    const step = width / (values.length - 1);
    return values
      .map((v, i) => {
        const y = height - 1 - ((v ?? 0) / top) * (height - 2);
        return `${(i * step).toFixed(1)},${y.toFixed(1)}`;
      })
      .join(' ');
  });
</script>

<svg role="img" aria-label={label} {width} {height} viewBox="0 0 {width} {height}" class:bad>
  {#if points}
    <polyline {points} fill="none" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round"
    ></polyline>
  {/if}
</svg>

<style>
  svg {
    flex: none;
    stroke: var(--accent);
  }
  svg.bad {
    stroke: var(--danger);
  }
</style>
