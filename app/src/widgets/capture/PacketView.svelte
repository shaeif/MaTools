<script lang="ts">
  // One packet: its layers with their fields, and its bytes, where those of
  // the picked layer stand out.
  import { text } from '../../lib/text';
  import { useServiceClient } from '../../lib/service/context';
  import { bytesOf, hexRows, packetDetails, type PacketDetails } from './capture';

  let { id }: { id: number } = $props();

  /** Bytes drawn; offloading can make packets of 64 KB. */
  const SHOWN = 8192;

  const t = text.capture;
  const client = useServiceClient();
  let details: PacketDetails | undefined = $state.raw();
  let gone = $state(false);
  let picked: number | undefined = $state();

  const bytes = $derived(details ? bytesOf(details.data.slice(0, SHOWN * 2)) : []);
  const layer = $derived(picked === undefined ? undefined : details?.layers[picked]);
  const rows = $derived(
    hexRows(bytes, layer?.start ?? 0, layer ? layer.start + layer.length : 0),
  );

  $effect(() => {
    const wanted = id;
    gone = false;
    packetDetails(client, wanted).then(
      (next) => {
        if (wanted === id) details = next;
      },
      () => {
        if (wanted === id) {
          details = undefined;
          gone = true;
        }
      },
    );
  });
</script>

<div class="packet">
  {#if gone}
    <p class="empty">{t.packetGone}</p>
  {:else if details}
    <div class="layers" role="group" aria-label={t.layers}>
      {#each details.layers as part, index (index)}
        <details
          open={index === details.layers.length - 1}
          class:picked={picked === index}
        >
          <summary onclick={() => (picked = index)}><b>{part.name}</b> {part.summary}</summary>
          {#if part.fields.length > 0}
            <dl>
              {#each part.fields as [name, value], at (at)}
                <dt>{name}</dt>
                <dd>{value}</dd>
              {/each}
            </dl>
          {/if}
        </details>
      {/each}
    </div>
    <div class="bytes" role="group" aria-label={t.bytes}>
      {#each rows as row (row.offset)}
        <div class="bytes-row">
          <span class="offset">{row.offset}</span>
          <span class="hex">{row.hex[0]}<mark>{row.hex[1]}</mark>{row.hex[2]}</span>
          <span class="chars">{row.text[0]}<mark>{row.text[1]}</mark>{row.text[2]}</span>
        </div>
      {/each}
      {#if details.data.length > SHOWN * 2}
        <p class="caption">{t.moreBytes(details.data.length / 2 - SHOWN)}</p>
      {/if}
    </div>
  {/if}
</div>
