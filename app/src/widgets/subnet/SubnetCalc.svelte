<script lang="ts">
  // The Subnet Calculator: works offline, entirely in the widget.
  import { keep } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { details, ipText, parseTyped, split, splitChoices } from './subnet';

  const t = text.subnet;
  const id = $props.id();

  let typed = $state('192.168.50.10/24');
  let into = $state(26);
  keep('subnet', () => ({ typed, into }), (kept) => ({ typed, into } = kept));

  const parsed = $derived(parseTyped(typed));
  const prefix = $derived(parsed?.prefix ?? 24);
  const facts = $derived(parsed ? details(parsed) : undefined);
  const pieces = $derived(parsed ? split(parsed, into) : null);
  const rows = $derived(
    facts
      ? [
          [t.network, facts.network],
          [t.broadcast, facts.broadcast],
          [t.firstHost, facts.firstHost],
          [t.lastHost, facts.lastHost],
          [t.usableHosts, facts.usableHosts.toLocaleString('en-US')],
          [t.mask, facts.mask],
          [t.wildcard, facts.wildcard],
          [t.type, t.typeText(facts.addressClass, facts.private)],
        ]
      : [],
  );

  function slide(next: number) {
    if (!parsed) return;
    typed = `${ipText(parsed.ip)}/${next}`;
    into = Math.max(next + 2, into);
  }
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="subnet">
  <div class="field">
    <label for="{id}-in" class="caption">{t.input}</label>
    <input id="{id}-in" class="mono big" spellcheck="false" bind:value={typed} />
  </div>
  <div class="slider">
    <label for="{id}-prefix" class="caption">{t.prefix}</label>
    <input
      id="{id}-prefix"
      type="range"
      min="1"
      max="32"
      value={prefix}
      disabled={!parsed}
      oninput={(event) => slide(Number(event.currentTarget.value))}
    />
    <span class="mono strong">/{prefix}</span>
  </div>

  {#if !parsed}
    <p class="bad" role="alert">{t.bad}</p>
  {:else}
    <dl class="facts" aria-label={t.results}>
      {#each rows as [name, value] (name)}
        <div class="fact">
          <dt>{name}</dt>
          <dd class="mono">{value}</dd>
        </div>
      {/each}
    </dl>
    <p class="binary mono">{t.maskBinary(facts!.maskBinary)}</p>
  {/if}

  <div class="rule"></div>

  <div class="split-head">
    <h3 class="label">{t.split}</h3>
    {#if pieces}
      <label for="{id}-split" class="hidden">{t.splitPrefix}</label>
      <div class="select">
        <select
          id="{id}-split"
          class="mono"
          value={pieces.prefix}
          onchange={(event) => (into = Number(event.currentTarget.value))}
        >
          {#each splitChoices(prefix) as choice (choice)}
            <option value={choice}>/{choice}</option>
          {/each}
        </select>
        {@render chevron()}
      </div>
    {/if}
  </div>
  {#if pieces}
    <ul class="subs" aria-label={t.subnets}>
      {#each pieces.first as piece (piece.network)}
        <li class="mono"><span class="net">{piece.network}</span><span class="range">{piece.range}</span></li>
      {/each}
    </ul>
    <p class="more">{t.more(pieces.count, pieces.first.length, pieces.hostsEach)}</p>
  {/if}
</div>

<style>
  .subnet {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .caption {
    font-size: 11px;
    color: var(--sub);
  }
  input:not([type='range']),
  select {
    width: 100%;
    box-sizing: border-box;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
  }
  .big {
    height: 34px;
    padding: 0 10px;
    font-size: 14px;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .strong {
    font-size: 13px;
    font-weight: 600;
    width: 34px;
    text-align: right;
  }
  .slider {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .slider .caption {
    width: 48px;
  }
  .slider input {
    flex: 1;
    accent-color: var(--accent);
  }
  .bad {
    margin: 0;
    padding: 6px 10px;
    border-radius: 4px;
    background: var(--bad-soft);
    color: var(--bad-text);
    font-size: 12px;
  }
  .facts {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 2px 12px;
  }
  .fact {
    display: flex;
    flex-direction: column;
    padding: 5px 8px;
    border-radius: 4px;
    background: var(--row-alt);
  }
  dt {
    font-size: 11px;
    color: var(--sub);
  }
  dd {
    margin: 0;
    font-size: 13px;
    font-weight: 500;
  }
  .binary {
    margin: 0;
    padding: 0 2px;
    font-size: 11.5px;
    color: var(--sub);
  }
  .rule {
    border-top: 1px solid var(--ctrl-border);
  }
  .split-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .label {
    flex: 1;
    margin: 0;
    font-size: 12px;
    font-weight: 600;
  }
  .hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  .select {
    position: relative;
    width: 76px;
    color: var(--sub);
  }
  .select select {
    height: 28px;
    appearance: none;
    padding: 0 22px 0 8px;
    font-size: 12.5px;
  }
  .select svg {
    position: absolute;
    right: 8px;
    top: 9px;
    pointer-events: none;
  }
  .subs {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .subs li {
    display: flex;
    gap: 8px;
    padding: 3px 8px;
    font-size: 12px;
  }
  .net {
    flex: 1;
  }
  .range {
    color: var(--sub);
  }
  .more {
    margin: 0;
    padding: 0 8px;
    font-size: 11.5px;
    color: var(--sub);
  }
</style>
