<script lang="ts">
  // About MaTools: the version running, who made it, the project's pages
  // and the open-source parts it ships with. Works without the service,
  // and says whether MaTools is connected to it.
  import { version } from '../../../package.json';
  import { text } from '../../lib/text';
  import { useServiceState } from '../../lib/service/state.svelte';
  import { useWidgetWindow } from '../../lib/window/context';
  import type { ProjectPage } from '../../lib/window/widget-window';

  const window = useWidgetWindow();
  const service = useServiceState();
  const t = text.about;
  const pages: Exclude<ProjectPage, 'author'>[] = [
    'website',
    'source',
    'issues',
    'privacy',
    'licence',
  ];

  const logFolders = $derived<['service' | 'app', string][]>([
    ...(service.inApp ? [] : ([['service', t.serviceLogs]] as ['service', string][])),
    ['app', t.appLogs],
  ]);

  const connection = $derived.by(() => {
    const status = service.status;
    if (status === undefined) return text.service.connecting;
    if (status.state === 'not_running') return text.service.notRunning;
    if (status.state === 'version_mismatch')
      return text.service.versionMismatch(status.version, status.appVersion);
    return status.inApp
      ? text.service.connectedInApp
      : text.service.connected(status.version);
  });

  let logProblem = $state<string | undefined>();

  function open(page: ProjectPage) {
    window.openProjectPage(page);
  }

  async function openLogFolder(program: 'service' | 'app') {
    logProblem = undefined;
    try {
      await window.openLogFolder(program);
    } catch {
      logProblem = t.noLogs;
    }
  }

  async function openServiceLog() {
    logProblem = undefined;
    try {
      await window.openServiceLog();
    } catch {
      logProblem = t.noServiceLog;
    }
  }
</script>

<div class="who">
  <span class="mark" aria-hidden="true">M</span>
  <span class="name">
    <strong>{t.name}</strong>
    <span>{t.version(version)}</span>
  </span>
</div>

<p class="connection" role="status">
  <span class="dot" class:ok={service.status?.state === 'connected'} aria-hidden="true"></span>
  {connection}
</p>

<p class="summary">
  {t.madeBy}
  <button class="author" onclick={() => open('author')}>{t.author}</button>. {t.summary}
</p>

<ul class="pages" aria-label={t.pages}>
  {#each pages as page (page)}
    <li>
      <button onclick={() => open(page)}>
        <span class="link">{t.links[page].name}</span>
        <span class="where">{t.links[page].where}</span>
        <span class="visually-hidden">, {t.opensInBrowser}</span>
        <svg
          aria-hidden="true"
          width="12"
          height="12"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"><path d="M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"></path></svg
        >
      </button>
    </li>
  {/each}
</ul>

<ul class="pages" aria-label={t.logs}>
  <li>
    <button onclick={openServiceLog} title={t.serviceLogHint}>
      <span class="link">{t.serviceLog}</span>
      <span class="where">{t.serviceLogWhere}</span>
      <svg
        aria-hidden="true"
        width="12"
        height="12"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        ><path d="M14 3H6v18h12V7z"></path><path d="M14 3v4h4M9 12h6M9 16h6"></path></svg
      >
    </button>
  </li>
  {#each logFolders as [program, name] (program)}
    <li>
      <button onclick={() => openLogFolder(program)} title={t.logsHint}>
        <span class="link">{name}</span>
        <span class="where">{t.logsWhere}</span>
        <svg
          aria-hidden="true"
          width="12"
          height="12"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"><path d="M3 6h6l2 2h10v11H3z"></path></svg
        >
      </button>
    </li>
  {/each}
</ul>
{#if logProblem}
  <p class="problem" role="alert">{logProblem}</p>
{/if}

<div class="parts">
  <strong>{t.partsTitle}</strong>
  <span>{t.parts}</span>
</div>

<style>
  .who {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .mark {
    flex: none;
    width: 48px;
    height: 48px;
    border-radius: 10px;
    background: var(--accent);
    color: var(--on-accent);
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 20px;
    font-weight: 700;
  }
  .name {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
    color: var(--sub);
  }
  .name strong {
    font-size: 20px;
    font-weight: 600;
    color: var(--text);
  }
  .connection {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--sub);
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--off);
  }
  .dot.ok {
    background: var(--ok);
  }
  .summary {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .author {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-text);
    font: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  .pages {
    /* Never squashed: the widget scrolls instead. */
    flex: none;
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--ctrl-border);
    border-radius: 6px;
    overflow: hidden;
  }
  .pages li + li {
    border-top: 1px solid var(--ctrl-border);
  }
  .pages button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border: 0;
    background: var(--ctrl);
    color: var(--text);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .pages button:hover {
    background: var(--hover);
  }
  .link {
    flex: 1;
  }
  .where,
  .pages svg {
    color: var(--sub);
    font-size: 12px;
  }
  .parts {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--sub);
  }
  .parts strong {
    color: var(--text);
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .problem {
    margin: 0;
    font-size: 11.5px;
    color: var(--warn-text);
  }
</style>
