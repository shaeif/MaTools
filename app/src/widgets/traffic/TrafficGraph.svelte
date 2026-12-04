<script lang="ts">
  // The last minute's download and upload speeds; the newest on the right.
  import { HISTORY, scaleTop, type Speeds } from './traffic';

  let { history, label }: { history: Speeds[]; label: string } = $props();

  const W = 360;
  const H = 96;
  const top = $derived(scaleTop(history));

  function points(pick: (s: Speeds) => number): string {
    const start = HISTORY - history.length;
    return history
      .map((s, i) => {
        const x = ((start + i) * W) / (HISTORY - 1);
        const y = H - 2 - (pick(s) / top) * (H - 10);
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(' ');
  }

  const down = $derived(points((s) => s.received_bps));
  const up = $derived(points((s) => s.sent_bps));
  const firstX = $derived((((HISTORY - history.length) * W) / (HISTORY - 1)).toFixed(1));
</script>

<svg role="img" aria-label={label} viewBox="0 0 {W} {H}" preserveAspectRatio="none" class="graph">
  <line x1="0" y1={H / 2} x2={W} y2={H / 2} class="grid" stroke-dasharray="3 3"></line>
  <line x1="0" y1={H - 1} x2={W} y2={H - 1} class="grid"></line>
  {#if history.length > 1}
    <polygon points="{firstX},{H} {down} {W},{H}" class="area"></polygon>
    <polyline points={down} class="down"></polyline>
    <polyline points={up} class="up"></polyline>
  {/if}
</svg>

<style>
  .graph {
    width: 100%;
    height: 96px;
    flex: none;
    display: block;
  }
  .grid {
    stroke: var(--ctrl-border);
    vector-effect: non-scaling-stroke;
  }
  .area {
    fill: var(--accent);
    fill-opacity: 0.12;
  }
  .down,
  .up {
    fill: none;
    stroke-width: 2;
    stroke-linejoin: round;
    vector-effect: non-scaling-stroke;
  }
  .down {
    stroke: var(--accent);
  }
  .up {
    stroke: var(--upload);
  }
</style>
