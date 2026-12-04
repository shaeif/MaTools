<script lang="ts">
  // About MaTools: the version running, who made it, the project's pages
  // and the open-source parts it ships with. Works without the service.
  import { version } from '../../../package.json';
  import { text } from '../../lib/text';
  import { useWidgetWindow } from '../../lib/window/context';
  import type { ProjectPage } from '../../lib/window/widget-window';

  const window = useWidgetWindow();
  const t = text.about;
  const pages: Exclude<ProjectPage, 'author'>[] = [
    'website',
    'source',
    'issues',
    'privacy',
    'licence',
  ];

  function open(page: ProjectPage) {
    window.openProjectPage(page);
  }
</script>

<div class="who">
  <span class="mark" aria-hidden="true">M</span>
  <span class="name">
    <strong>{t.name}</strong>
    <span>{t.version(version)}</span>
  </span>
</div>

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
</style>
