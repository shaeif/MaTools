// Takes the documentation's pictures: every tool of the demo network
// (app/demo/widget.html), light and dark, into docs/assets/docs/.
//
//   cd app && npm run dev                          (leave it running)
//   node scripts/docs-pictures.mjs [tool ...]      (from the repository folder)
//
// Needs Node 24 and Microsoft Edge. Look at every picture before publishing.

import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const TOOLS = {
  'ip-config': [376, 480], dhcp: [376, 612], scanner: [376, 612], ping: [424, 560],
  ports: [424, 560], tftp: [376, 700], syslog: [376, 612], quick: [424, 620],
  wol: [424, 500], 'extra-ip': [424, 500], subnet: [424, 580], dns: [424, 540],
  traffic: [424, 500], wifi: [424, 560], hosts: [424, 540], 'speed-test': [424, 560],
  sharing: [424, 500], neighbors: [424, 700], routing: [680, 600], capture: [860, 660],
};
/** What the user would have typed, and pressed, before the picture. */
const REMEMBER = { dns: { 'dns.name': 'intranet.example.com' } };
const PRESS = { dns: 'Look up' };

const EDGE = 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const OUT = 'docs/assets/docs';
const PORT = 9333;
const wanted = process.argv.slice(2);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function take(tool, theme) {
  const [width, height] = TOOLS[tool];
  const tab = await (
    await fetch(`http://127.0.0.1:${PORT}/json/new?about:blank`, { method: 'PUT' })
  ).json();
  const socket = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((open) => (socket.onopen = open));
  let id = 0;
  const waiting = new Map();
  socket.onmessage = ({ data }) => {
    const reply = JSON.parse(data);
    waiting.get(reply.id)?.(reply.result);
    waiting.delete(reply.id);
  };
  const send = (method, params = {}) =>
    new Promise((done) => {
      waiting.set(++id, done);
      socket.send(JSON.stringify({ id, method, params }));
    });
  await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1.5, mobile: false });
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
  await send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
  const kept = Object.entries(REMEMBER[tool] ?? {})
    .map(([key, value]) => `localStorage.setItem('matools.remember.${key}', ${JSON.stringify(JSON.stringify(value))});`)
    .join('');
  await send('Page.addScriptToEvaluateOnNewDocument', { source: kept });
  await send('Page.navigate', { url: `http://localhost:1420/demo/widget.html#/w/${tool}/large` });
  const run = async (expression) =>
    (await send('Runtime.evaluate', { expression, returnByValue: true })).result?.value;
  for (let i = 0; i < 100 && !(await run('document.body?.innerText.trim().length > 20')); i += 1) {
    await sleep(100);
  }
  await sleep(700);
  if (PRESS[tool]) {
    await run(`[...document.querySelectorAll('button')].find((b) => b.innerText.trim() === '${PRESS[tool]}')?.click()`);
    await sleep(700);
  }
  const shot = await send('Page.captureScreenshot', { format: 'webp', quality: 88 });
  writeFileSync(join(OUT, `${tool}${theme === 'dark' ? '-dark' : ''}.webp`), Buffer.from(shot.data, 'base64'));
  socket.close();
  await fetch(`http://127.0.0.1:${PORT}/json/close/${tab.id}`);
}

mkdirSync(OUT, { recursive: true });
const profile = mkdtempSync(join(tmpdir(), 'matools-pictures-'));
const edge = spawn(EDGE, ['--headless=new', `--remote-debugging-port=${PORT}`, `--user-data-dir=${profile}`, '--no-first-run', 'about:blank'], { stdio: 'ignore' });
try {
  for (let i = 0; i < 50; i += 1) {
    if (await fetch(`http://127.0.0.1:${PORT}/json/version`).catch(() => null)) break;
    await sleep(200);
  }
  const jobs = Object.keys(TOOLS)
    .filter((tool) => wanted.length === 0 || wanted.includes(tool))
    .flatMap((tool) => [[tool, 'light'], [tool, 'dark']]);
  const total = jobs.length;
  // Four at a time.
  await Promise.all(
    Array.from({ length: 4 }, async () => {
      for (let job = jobs.shift(); job; job = jobs.shift()) await take(...job);
    }),
  );
  console.log(`${total} pictures in ${OUT}`);
} finally {
  edge.kill();
  await sleep(500);
  try {
    rmSync(profile, { recursive: true, force: true });
  } catch {
    // Edge may hold it a moment longer; it is in the temp folder.
  }
}
