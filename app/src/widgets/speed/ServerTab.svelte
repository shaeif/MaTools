<script lang="ts">
  // Speed Test, "Be the server": this PC as an iperf3 server, run by the
  // service with its firewall rule, and the tests other PCs ran against it.
  import { onMount } from 'svelte';
  import { text } from '../../lib/text';
  import { ServiceError } from '../../lib/service/client';
  import { useServiceClient } from '../../lib/service/context';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { adapters, onAdaptersChanged, type Adapter } from '../ip-config/adapters';
  import { ago } from '../ping/ping';
  import { firstChoice } from '../traffic/traffic';
  import {
    DEFAULT_PORT,
    onChanged,
    speedState,
    speedText,
    startServer,
    stopServer,
    type ServerState,
  } from './speed';

  const t = text.speed;
  const client = useServiceClient();
  const service = useServiceState();
  const id = $props.id();

  let server = $state<ServerState | null>(null);
  let port = $state(String(DEFAULT_PORT));
  let busy = $state(false);
  let problem: string | undefined = $state();
  let pcAdapters: Adapter[] = $state([]);
  let now = $state(Date.now());
  let filled = false;

  const connected = $derived(service.status?.state === 'connected');
  const running = $derived(server?.running ?? false);
  const address = $derived(firstChoice(pcAdapters)?.addresses[0]?.address);

  function show(next: ServerState) {
    server = next;
    if (!filled) {
      filled = true;
      port = String(next.port);
    }
  }

  async function toggle() {
    problem = undefined;
    busy = true;
    try {
      if (running) {
        show((await stopServer(client)).server);
      } else {
        const portNumber = Number(port);
        if (!Number.isInteger(portNumber) || portNumber < 1 || portNumber > 65535) {
          problem = t.badPort;
          return;
        }
        filled = true;
        show((await startServer(client, portNumber)).server);
      }
    } catch (reason) {
      problem = t.startProblem(reason instanceof ServiceError ? reason.code : '');
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    const stopSpeed = onChanged(client, (state) => show(state.server));
    const stopAdapters = onAdaptersChanged(client, (next) => (pcAdapters = next));
    const clock = setInterval(() => (now = Date.now()), 30_000);
    return () => {
      stopSpeed();
      stopAdapters();
      clearInterval(clock);
    };
  });

  $effect(() => {
    if (!connected) return;
    speedState(client).then(
      (state) => show(state.server),
      () => {},
    );
    adapters(client).then(
      (next) => (pcAdapters = next),
      () => {},
    );
  });
</script>

<div class="server">
  <button
    class="toggle"
    aria-pressed={running}
    disabled={busy || !server}
    onclick={toggle}
  >
    <span class="toggle-text">
      <span>{t.serverRunning}</span>
      <span class="sub">{running && server ? t.listening(server.port) : t.notListening}</span>
    </span>
    <span class="track" class:on={running}><span class="knob"></span></span>
  </button>

  <div class="field">
    <label for="{id}-port">{t.port}</label>
    <input id="{id}-port" class="mono" inputmode="numeric" bind:value={port} disabled={running || busy} />
  </div>

  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {:else if server?.error && !running}
    <p class="problem" role="alert">{server.error}</p>
  {/if}

  <h3 class="heading" id="{id}-recent">{t.recent}</h3>
  <ul class="tests" aria-labelledby="{id}-recent">
    {#each server?.tests ?? [] as test, index (index)}
      <li class="test" class:alt={index % 2 === 1}>
        <span class="from mono">{test.from}</span>
        <span class="when">{t.testWhen(ago(test.at_ms, now), test.protocol.toUpperCase(), test.seconds)}</span>
        <span class="rate mono">{speedText(test.bits_per_second)}</span>
      </li>
    {:else}
      <li class="empty">{t.noTests}</li>
    {/each}
  </ul>

  <div class="footer">
    <span class="mono hint">{t.otherPcsRun(address ?? '<this PC>')}</span>
  </div>
</div>

<style>
  .server {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 4px 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .toggle:disabled {
    cursor: default;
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
  .track {
    position: relative;
    flex: none;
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
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 90px;
  }
  label {
    font-size: 11px;
    color: var(--sub);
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
    font: inherit;
    font-size: 12.5px;
  }
  .mono {
    font-family: 'JetBrains Mono', Consolas, monospace;
  }
  .problem {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
  .heading {
    margin: 4px 0 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .tests {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-y: auto;
    min-height: 0;
  }
  .test {
    height: 32px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 8px;
    border-radius: 4px;
  }
  .test.alt {
    background: var(--row-alt);
  }
  .from {
    font-size: 12.5px;
  }
  .when {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11.5px;
    color: var(--sub);
  }
  .rate {
    font-size: 12.5px;
    font-weight: 600;
  }
  .empty {
    padding: 6px 8px;
    font-size: 12px;
    color: var(--sub);
  }
  .footer {
    margin-top: auto;
    padding-top: 10px;
    border-top: 1px solid var(--ctrl-border);
  }
  .hint {
    font-size: 11.5px;
    color: var(--sub);
  }
</style>
