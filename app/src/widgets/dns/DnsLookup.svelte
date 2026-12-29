<script lang="ts">
  // The DNS Lookup widget: asks the PC's DNS server and public ones the
  // same question at once, and marks answers that differ.
  import { keep, oneOf } from '../../lib/state/remember.svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { parseIpv4 } from '../ip-config/form';
  import { runFix } from '../quick/quick';
  import {
    DEFAULT_SERVERS,
    KNOWN,
    MAX_SERVERS,
    RECORD_TYPES,
    answerLines,
    differences,
    lookup,
    onlyLocal,
    resultsText,
    serverLabel,
    timeText,
    type LookupReply,
    type RecordType,
  } from './dns';

  const t = text.dns;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let name = $state('');
  let recordType: RecordType = $state('A');
  let askSystem = $state(true);
  let servers = $state(DEFAULT_SERVERS.map((address) => ({ address, on: true })));
  let adding = $state(false);
  let newServer = $state('');
  let busy = $state(false);
  let error: string | undefined = $state();
  let reply: LookupReply | undefined = $state();
  let note: string | undefined = $state();
  keep('dns.name', () => name, (kept) => (name = kept));
  keep('dns.type', () => recordType, (kept) => (recordType = kept), oneOf(...RECORD_TYPES));
  keep('dns.system', () => askSystem, (kept) => (askSystem = kept));
  keep(
    'dns.servers',
    () => servers,
    (kept) => (servers = kept),
    (kept) =>
      Array.isArray(kept) &&
      kept.length <= MAX_SERVERS &&
      kept.every((s) => typeof s?.address === 'string' && typeof s?.on === 'boolean'),
  );

  const connected = $derived(service.status?.state === 'connected');
  const chosen = $derived(servers.filter((s) => s.on).map((s) => s.address));
  const canLookUp = $derived(
    connected && !busy && name.trim() !== '' && (askSystem || chosen.length > 0),
  );
  const differ = $derived(reply ? differences(reply.answers) : []);
  // An IPv4 address, or something IPv6-shaped (the service checks it).
  const newServerOk = $derived(
    parseIpv4(newServer) !== null || /^[0-9a-f]*:[0-9a-f:]*$/i.test(newServer.trim()),
  );

  async function lookUp() {
    busy = true;
    error = undefined;
    note = undefined;
    try {
      reply = await lookup(client, {
        name: name.trim(),
        record_type: recordType,
        system: askSystem,
        servers: chosen,
      });
    } catch (reason) {
      const code = reason instanceof ServiceError ? reason.code : 'other';
      error = t.errors[code] ?? t.errors.other;
    } finally {
      busy = false;
    }
  }

  function addServer() {
    const address = parseIpv4(newServer) ?? newServer.trim().toLowerCase();
    if (!servers.some((s) => s.address === address) && servers.length < MAX_SERVERS) {
      servers.push({ address, on: true });
    }
    newServer = '';
    adding = false;
  }

  async function flush() {
    note = undefined;
    try {
      await runFix(client, 'flush_dns');
      note = t.flushed;
    } catch {
      note = t.flushFailed;
    }
  }

  async function copy() {
    if (!reply) return;
    await navigator.clipboard.writeText(resultsText(reply));
    note = t.copied;
  }
</script>

<div class="dns">
  <form
    class="row"
    onsubmit={(event) => {
      event.preventDefault();
      if (canLookUp) lookUp();
    }}
  >
    <div class="field grow">
      <label for="{id}-name" class="caption">{t.name}</label>
      <input id="{id}-name" class="mono" placeholder="intranet.lab.local" spellcheck="false" bind:value={name} />
    </div>
    <button class="primary" type="submit" disabled={!canLookUp}>
      <svg aria-hidden="true" width="11" height="11" viewBox="0 0 24 24" fill="currentColor"><path d="M7 4l13 8-13 8z"></path></svg>{busy ? t.looking : t.lookUp}
    </button>
  </form>

  <div class="chips" role="radiogroup" aria-label={t.recordType}>
    {#each RECORD_TYPES as kind (kind)}
      <button
        class="chip"
        class:on={recordType === kind}
        role="radio"
        aria-checked={recordType === kind}
        onclick={() => (recordType = kind)}>{kind}</button
      >
    {/each}
  </div>

  <div class="chips" role="group" aria-label={t.ask}>
    <span class="ask">{t.ask}</span>
    <button class="chip" class:on={askSystem} aria-pressed={askSystem} onclick={() => (askSystem = !askSystem)}
      >{t.system}</button
    >
    {#each servers as server (server.address)}
      <button
        class="chip"
        class:on={server.on}
        aria-pressed={server.on}
        title={KNOWN[server.address]}
        onclick={() => (server.on = !server.on)}>{server.address}</button
      >
    {/each}
    {#if adding}
      <form
        class="add"
        onsubmit={(event) => {
          event.preventDefault();
          if (newServerOk) addServer();
        }}
      >
        <label for="{id}-server" class="hidden">{t.serverAddress}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input id="{id}-server" class="mono small" placeholder="9.9.9.9" autofocus bind:value={newServer} />
        <button class="chip on" type="submit" disabled={!newServerOk}>{t.add}</button>
        <button class="chip" type="button" onclick={() => (adding = false)}>{t.cancel}</button>
      </form>
    {:else if servers.length < MAX_SERVERS}
      <button class="chip dashed" onclick={() => (adding = true)}>{t.addServer}</button>
    {/if}
  </div>

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if reply}
    <ul class="answers" aria-label={t.results}>
      {#each reply.answers as answer, index (index)}
        <li class="answer">
          <div class="head">
            <span class="server">{serverLabel(answer)}</span>
            {#if differ[index]}<span class="badge">{t.differs}</span>{/if}
            <span class="time mono">{timeText(answer.time_ms)}</span>
          </div>
          {#each answerLines(answer, reply.record_type) as line, n (n)}
            <span class="value mono" class:differs={differ[index]} class:quiet={answer.status !== 'answer'}
              >{line}</span
            >
          {/each}
        </li>
      {/each}
    </ul>
    {#if onlyLocal(reply.answers)}
      <div class="warn" role="note">
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2L12 3z"></path><path d="M12 10v5M12 18h.01"></path></svg>
        <span>{t.onlyLocal}</span>
      </div>
    {/if}
  {:else}
    <div class="spacer"></div>
  {/if}

  <div class="footer">
    <button class="button" disabled={!service.canChange} onclick={flush}>
      <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M20 12a8 8 0 1 1-2.34-5.66"></path><path d="M20 4v5h-5"></path></svg>{t.flush}
    </button>
    <span class="note" aria-live="polite">{note ?? ''}</span>
    <button class="button" disabled={!reply} onclick={copy}>
      <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"></rect><path d="M5 15V5a2 2 0 0 1 2-2h10"></path></svg>{t.copy}
    </button>
  </div>
</div>

<style>
  .dns {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    margin: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .caption {
    font-size: 11px;
    color: var(--sub);
  }
  .hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  input {
    width: 100%;
    height: 30px;
    box-sizing: border-box;
    padding: 0 8px;
    border: 1px solid var(--ctrl-border);
    border-bottom-color: var(--ctrl-line);
    border-radius: 4px;
    background: var(--ctrl);
    color: var(--text);
    font-size: 12.5px;
  }
  input.small {
    width: 110px;
    height: 24px;
    font-size: 11.5px;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .chips {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .ask {
    font-size: 11px;
    font-weight: 600;
    color: var(--sub);
  }
  .add {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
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
    font-weight: 500;
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--accent);
    background: var(--soft);
    color: var(--accent-text);
  }
  .chip.dashed {
    border-style: dashed;
  }
  .primary,
  .button {
    height: 30px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 12px;
    border-radius: 4px;
    border: 1px solid var(--ctrl-border);
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
    flex: none;
  }
  .primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .error {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
  .answers {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .answer {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
    border-radius: 4px;
  }
  .answer:nth-child(odd) {
    background: var(--row-alt);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .server {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    color: var(--sub);
  }
  .badge {
    height: 18px;
    padding: 0 8px;
    display: flex;
    align-items: center;
    border-radius: 9px;
    background: var(--warn-soft);
    color: var(--warn-text);
    font-size: 11px;
    font-weight: 600;
  }
  .time {
    font-size: 11.5px;
    color: var(--sub);
  }
  .value {
    font-size: 12.5px;
    font-weight: 500;
    overflow-wrap: anywhere;
  }
  .value.quiet {
    color: var(--sub);
  }
  .value.differs {
    color: var(--bad-text);
  }
  .warn {
    display: flex;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 4px;
    background: var(--warn-soft);
    color: var(--warn-text);
    font-size: 12px;
  }
  .warn svg {
    flex: none;
    margin-top: 1px;
  }
  .spacer {
    flex: 1;
  }
  .footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
  }
  .note {
    flex: 1;
    font-size: 12px;
    color: var(--sub);
  }
</style>
