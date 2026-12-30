<script lang="ts">
  // What the two sides of a conversation sent each other, in order.
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import {
    bytesOf,
    followStream,
    formatBytes,
    hexRows,
    readable,
    type Followed,
    type Stream,
  } from './capture';

  interface Props {
    stream: Stream;
    onclose: () => void;
    onfilter: () => void;
  }
  let { stream, onclose, onfilter }: Props = $props();

  const t = text.capture;
  const client = useServiceClient();
  let followed: Followed | undefined = $state.raw();
  let failed = $state(false);
  let asHex = $state(false);
  let side: 'both' | 'a' | 'b' = $state('both');
  let copied = $state(false);

  const parts = $derived(
    (followed?.parts ?? [])
      .filter((part) => side === 'both' || part.from_a === (side === 'a'))
      .map((part) => {
        const bytes = bytesOf(part.data);
        const shown = asHex
          ? hexRows(bytes)
              .map((row) => `${row.offset}  ${row.hex.join('').padEnd(48)} ${row.text.join('')}`)
              .join('\n')
          : readable(bytes);
        return { from_a: part.from_a, shown };
      }),
  );
  const sent = (from_a: boolean) =>
    formatBytes(
      (followed?.parts ?? [])
        .filter((part) => part.from_a === from_a)
        .reduce((sum, part) => sum + part.data.length / 2, 0),
    );

  $effect(() => {
    followStream(client, stream).then(
      (next) => (followed = next),
      () => (failed = true),
    );
  });

  async function copy() {
    await navigator.clipboard.writeText(parts.map((part) => part.shown).join('\n'));
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<section class="follow" aria-label={t.conversation}>
  <div class="row">
    <button class="button small" onclick={onclose}>{t.back}</button>
    <div class="select side">
      <select aria-label={t.side} bind:value={side}>
        <option value="both">{t.bothSides}</option>
        {#if followed}
          <option value="a">{t.fromSide(followed.a, sent(true))}</option>
          <option value="b">{t.fromSide(followed.b, sent(false))}</option>
        {/if}
      </select>
    </div>
    <label class="check"><input type="checkbox" bind:checked={asHex} />{t.asHex}</label>
    <span class="grow"></span>
    <button class="button small" onclick={onfilter}>{t.showItsPackets}</button>
    <button class="button small" disabled={parts.length === 0} onclick={copy}
      >{copied ? t.copied : t.copy}</button
    >
  </div>
  <div class="said">
    {#if failed}
      <p class="empty">{t.packetGone}</p>
    {:else if followed && parts.length === 0}
      <p class="empty">{t.noData}</p>
    {/if}
    {#each parts as part, index (index)}
      <pre class:a={part.from_a}>{part.shown}</pre>
    {/each}
    {#if followed?.more}
      <p class="caption">{t.onlyBeginning}</p>
    {/if}
  </div>
</section>
