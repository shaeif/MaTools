<script lang="ts">
  // The Neighbor Discovery widget: listens on an adapter (through the
  // service and Npcap) and shows the switches and devices announcing there.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import { adapters as readAdapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import { pingAddress } from '../ping/ping';
  import { NeighborsLive } from './live.svelte';
  import {
    PROTOCOLS,
    csvName,
    duplexSpeed,
    heardAgo,
    nameOf,
    protocolName,
    secondsLeft,
    setAnnounce,
    setProtocols,
    summary,
    toCsv,
    webAddress,
    startListening,
    stopListening,
    via,
    type Neighbor,
    type Protocol,
  } from './neighbors';

  const t = text.neighbors;
  const client = useServiceClient();
  const service = useServiceState();
  const window = useWidgetWindow();
  const live = new NeighborsLive(client);
  const id = $props.id();

  let adapters = $state<Adapter[]>([]);
  let chosen = $state<string | undefined>();
  let selectedId = $state<string | undefined>();
  let busy = $state(false);
  let problem = $state<string | undefined>();
  let now = $state(Date.now());
  let acting = $state(false);
  let note = $state<{ text: string; ok: boolean } | undefined>();

  const connected = $derived(service.status?.state === 'connected');
  const current = $derived(live.state);
  const npcap = $derived(current?.npcap ?? true);
  const listening = $derived(current?.listening ?? false);
  const adapterId = $derived(
    chosen ?? current?.adapter_id ?? (adapters.find((a) => a.connected) ?? adapters[0])?.id,
  );
  const neighbors = $derived(current?.neighbors ?? []);
  const selected = $derived(neighbors.find((n) => n.id === selectedId) ?? neighbors[0]);

  function details(n: Neighbor): [string, string][] {
    const rows: [string, string | null][] = [
      [t.port, n.port_description ?? n.port],
      [t.management, n.management[0] ?? null],
      [t.nativeVlan, n.native_vlan === null ? null : String(n.native_vlan)],
      [t.voiceVlan, n.voice_vlan === null ? null : String(n.voice_vlan)],
      [t.platform, n.platform],
      [t.software, n.software],
      [t.capabilities, n.capabilities.length ? n.capabilities.join(', ') : null],
      [t.duplexSpeed, duplexSpeed(n)],
      [t.poe, n.poe],
      [t.location, n.location],
    ];
    return rows.filter((row, index): row is [string, string] => index === 0 || row[1] !== null).map(
      ([label, value]) => [label, value ?? '—'],
    );
  }

  async function toggle() {
    problem = undefined;
    busy = true;
    try {
      if (listening) {
        live.set(await stopListening(client));
      } else if (adapterId) {
        live.set(await startListening(client, adapterId));
      }
    } catch (reason) {
      problem = t.problem(reason instanceof ServiceError ? reason.code : '');
    } finally {
      busy = false;
    }
  }

  async function changeAdapter(next: string) {
    chosen = next;
    if (!listening) return;
    busy = true;
    try {
      live.set(await startListening(client, next));
    } catch (reason) {
      problem = t.problem(reason instanceof ServiceError ? reason.code : '');
    } finally {
      busy = false;
    }
  }

  async function flip(protocol: Protocol) {
    if (!current) return;
    const next = current.protocols.includes(protocol)
      ? current.protocols.filter((p) => p !== protocol)
      : [...current.protocols, protocol];
    try {
      live.set(await setProtocols(client, next));
    } catch {
      // The next change from the service shows where it is.
    }
  }

  async function announce() {
    if (!current) return;
    try {
      live.set(await setAnnounce(client, !current.announce));
    } catch {
      // The next change from the service shows where it is.
    }
  }

  /** Runs a footer action and says how it went. */
  async function act(action: () => Promise<string | undefined>, failed = t.actionFailed) {
    acting = true;
    note = undefined;
    try {
      const text = await action();
      if (text) note = { text, ok: true };
    } catch {
      note = { text: failed, ok: false };
    } finally {
      acting = false;
    }
  }

  const actions = {
    copy: (n: Neighbor) => async () => {
      await navigator.clipboard.writeText(summary(n));
      return t.copied;
    },
    web: (address: string) => async () => {
      await window.openDevice({ kind: 'browser', address, port: 80, secure: false });
      return t.opened;
    },
    ping: (address: string) => async () => {
      await pingAddress(client, address);
      await window.openWidget('ping', 'large');
      return t.pinging(address);
    },
    export: async () => {
      const path = await window.saveFile({
        name: csvName(new Date()),
        filter: t.csvFilter,
        extension: 'csv',
        contents: toCsv(neighbors),
      });
      return path ? t.saved(path) : undefined;
    },
  };

  onMount(() => {
    const stops = [live.listen(), onAdaptersChanged(client, (next) => (adapters = next))];
    const clock = setInterval(() => (now = Date.now()), 1000);
    return () => {
      stops.forEach((stop) => stop());
      clearInterval(clock);
    };
  });

  $effect(() => {
    if (!connected) return;
    live.refresh();
    readAdapters(client).then(
      (next) => (adapters = next),
      () => {},
    );
  });
</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"></path></svg>
{/snippet}

<div class="neighbors">
  {#if current && !npcap}
    <div class="missing" role="note">
      <p class="missing-title">{t.npcapMissing}</p>
      <p>{t.npcapWhy}</p>
      <button class="button primary" onclick={() => window.openNpcapDownload().catch(() => {})}
        >{t.npcapDownload}</button
      >
    </div>
  {/if}

  <div class="field">
    <label for="{id}-adapter">{t.listenOn}</label>
    <div class="row">
      <div class="select grow">
        <select
          id="{id}-adapter"
          value={adapterId ?? ''}
          disabled={busy || !service.canChange || adapters.length === 0}
          onchange={(event) => changeAdapter(event.currentTarget.value)}
        >
          {#each adapters as adapter (adapter.id)}
            <option value={adapter.id}>{t.adapterOption(adapter.name, adapter.description)}</option>
          {/each}
        </select>
        {@render chevron()}
      </div>
      <button
        class="switch"
        aria-label={t.listening}
        aria-pressed={listening}
        disabled={busy || !service.canChange || !current || !adapterId}
        onclick={toggle}
      >
        <span aria-hidden="true">{listening ? t.listening : t.off}</span>
        <span class="track" class:on={listening}><span class="knob"></span></span>
      </button>
    </div>
  </div>

  <div class="chips" role="group" aria-label={t.protocols}>
    {#each PROTOCOLS as protocol (protocol)}
      <button
        class="chip"
        aria-pressed={current?.protocols.includes(protocol) ?? false}
        disabled={!current || !service.canChange}
        onclick={() => flip(protocol)}>{protocolName(protocol)}</button
      >
    {/each}
  </div>

  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {:else if current?.error}
    <p class="problem" role="alert">{current.error}</p>
  {/if}

  {#if neighbors.length === 0}
    <p class="empty">{listening ? t.waiting : t.notListening}</p>
  {:else}
    <ul class="list" aria-label={t.heard}>
      {#each neighbors as neighbor, index (neighbor.id)}
        <li>
          <button
            class="neighbor"
            class:alt={index % 2 === 0}
            aria-pressed={neighbor.id === selected?.id}
            onclick={() => (selectedId = neighbor.id)}
          >
            <svg aria-hidden="true" class="icon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="9" width="7" height="6" rx="1"></rect><rect x="15" y="9" width="7" height="6" rx="1"></rect><path d="M9 12h6"></path><path d="M5.5 9V5h13v4"></path></svg>
            <span class="who">
              <span class="name">{neighbor.name ?? neighbor.chassis ?? neighbor.mac}</span>
              <span class="port">{neighbor.port ? t.portShort(neighbor.port) : neighbor.mac}</span>
            </span>
            {#each neighbor.protocols as protocol (protocol)}
              <span class="badge">{protocolName(protocol)}</span>
            {/each}
            <span class="ago">{heardAgo(neighbor.last_heard_ms, now)}</span>
          </button>
        </li>
      {/each}
    </ul>

    {#if selected}
      <section class="detail" aria-label={t.detailsOf(selected.name ?? selected.mac)}>
        <div class="detail-head">
          <span class="title"
            >{t.viaLine(selected.name ?? selected.chassis ?? selected.mac, via(selected.protocols))}</span
          >
          <span class="expires">{t.expiresIn(secondsLeft(selected.expires_ms, now))}</span>
        </div>
        <dl class="grid">
          {#each details(selected) as [label, value], index (label)}
            <div class="cell" class:wide={index === 0}>
              <dt>{label}</dt>
              <dd>{value}</dd>
            </div>
          {/each}
        </dl>
      </section>
    {/if}
  {/if}

  <button
    class="toggle"
    aria-pressed={current?.announce ?? false}
    disabled={!current || !npcap || !service.canChange}
    onclick={announce}
  >
    <span class="toggle-text">
      <span>{t.announce}</span>
      <span class="sub">{npcap ? t.announceWhy : t.announceNeedsNpcap}</span>
    </span>
    <span class="track" class:on={current?.announce ?? false}><span class="knob"></span></span>
  </button>

  <div class="footer" role="group" aria-label={t.actionsFor(selected ? nameOf(selected) : '')}>
    <button
      class="button primary"
      disabled={acting || !selected}
      onclick={() => selected && act(actions.copy(selected))}
    >
      <svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"></rect><path d="M5 15V5a2 2 0 0 1 2-2h10"></path></svg>
      {t.copySummary}
    </button>
    <button
      class="button"
      disabled={acting || !selected || !webAddress(selected)}
      onclick={() => {
        const address = selected && webAddress(selected);
        if (address) act(actions.web(address));
      }}
    >
      <svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 4h6v6"></path><path d="M20 4l-9 9"></path><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"></path></svg>
      {t.openWebUi}
    </button>
    <button
      class="button"
      disabled={acting || !selected || !webAddress(selected) || !service.canChange}
      onclick={() => {
        const address = selected && webAddress(selected);
        if (address) act(actions.ping(address));
      }}
    >
      {t.ping}
    </button>
    <span class="spacer"></span>
    <button
      class="button icon-only"
      aria-label={t.export}
      title={t.export}
      disabled={acting || neighbors.length === 0}
      onclick={() => act(actions.export, t.saveFailed)}
    >
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11"></path><path d="M7 10l5 5 5-5"></path><path d="M5 20h14"></path></svg>
    </button>
  </div>
  {#if note}
    <p class="note" class:bad={!note.ok} role="status">{note.text}</p>
  {/if}
</div>

<style>
  .neighbors {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .missing {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 4px;
    background: var(--warn-soft);
    color: var(--warn-text);
    font-size: 12px;
  }
  .missing p {
    margin: 0;
  }
  .missing-title {
    font-weight: 600;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  label {
    font-size: 11px;
    color: var(--sub);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .select {
    position: relative;
    color: var(--sub);
  }
  .select svg {
    position: absolute;
    right: 10px;
    top: 10px;
    pointer-events: none;
  }
  select {
    width: 100%;
    height: 30px;
    box-sizing: border-box;
    appearance: none;
    padding: 0 28px 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font-family: inherit;
    font-size: 12.5px;
    font-weight: 600;
  }
  .switch {
    height: 28px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 4px;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    flex: none;
  }
  .switch:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .track {
    position: relative;
    width: 40px;
    height: 20px;
    box-sizing: border-box;
    border-radius: 10px;
    border: 1px solid var(--ctrl-line);
  }
  .track.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .knob {
    position: absolute;
    top: 4px;
    left: 4px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--ctrl-line);
  }
  .track.on .knob {
    left: 24px;
    background: var(--on-accent);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    height: 24px;
    padding: 0 10px;
    border-radius: 12px;
    border: 1px solid var(--ctrl-border);
    background: transparent;
    color: var(--sub);
    font: inherit;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
  }
  .chip[aria-pressed='true'] {
    border-color: var(--accent);
    background: var(--soft);
    color: var(--accent-text);
  }
  .problem {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
  .empty {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-y: auto;
    flex: 0 1 auto;
    min-height: 40px;
  }
  .neighbor {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 38px;
    padding: 0 8px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .neighbor.alt {
    background: var(--row-alt);
  }
  .neighbor[aria-pressed='true'] {
    background: var(--soft);
  }
  .icon {
    flex: none;
    color: var(--sub);
  }
  .neighbor[aria-pressed='true'] .icon {
    color: var(--accent);
  }
  .who {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
  .name {
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .port {
    font: 11px 'JetBrains Mono', Consolas, monospace;
    color: var(--sub);
  }
  .badge {
    padding: 1px 6px;
    border-radius: 10px;
    background: var(--soft);
    color: var(--accent-text);
    font-size: 10.5px;
    font-weight: 600;
    flex: none;
  }
  .ago {
    width: 58px;
    flex: none;
    text-align: right;
    font-size: 11px;
    color: var(--sub);
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }
  .detail-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .title {
    flex: 1;
    min-width: 0;
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .expires {
    font-size: 11px;
    color: var(--sub);
    flex: none;
  }
  .grid {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 2px 8px;
  }
  .cell {
    display: flex;
    flex-direction: column;
    padding: 5px 8px;
    border-radius: 4px;
    background: var(--row-alt);
    min-width: 0;
  }
  .cell.wide {
    grid-column: span 2;
  }
  dt {
    font-size: 11px;
    color: var(--sub);
  }
  dd {
    margin: 0;
    font: 500 12.5px 'JetBrains Mono', Consolas, monospace;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cell.wide dd {
    font-size: 15px;
    font-weight: 600;
  }
  .button {
    height: 30px;
    padding: 0 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .button.primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .footer .button {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .footer .icon-only {
    width: 30px;
    padding: 0;
    justify-content: center;
  }
  .footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
  }
  .spacer {
    flex: 1;
  }
  .toggle {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 2px 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .toggle:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .toggle-text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
  }
  .sub {
    font-size: 11.5px;
    color: var(--sub);
  }
  .note {
    margin: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .note.bad {
    color: var(--danger);
  }
</style>
