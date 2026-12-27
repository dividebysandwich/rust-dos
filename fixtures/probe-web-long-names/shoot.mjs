// Open the browser page in headless Chrome, wait, and save a screenshot
// of the page, through the DevTools protocol (Node 22 or later, no
// packages).
//
// Usage: node shoot.mjs CHROME URL SECONDS OUT.png
//
// The page's console messages are printed. Chrome is started with its
// own profile in a new temporary directory, and stopped by its process
// ID, with its child processes, at the end.

import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [chrome, url, seconds, out] = process.argv.slice(2);
const profile = mkdtempSync(join(tmpdir(), 'shoot-'));
const browser = spawn(chrome, [
  '--headless=new',
  '--remote-debugging-port=0',
  `--user-data-dir=${profile}`,
  '--no-first-run',
  '--mute-audio',
  '--autoplay-policy=no-user-gesture-required',
  '--window-size=1280,960',
  'about:blank',
], { stdio: 'ignore' });
console.log(`chrome pid ${browser.pid}`);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

try {
  const portFile = join(profile, 'DevToolsActivePort');
  for (let i = 0; i < 100 && !existsSync(portFile); i++) {
    await sleep(100);
  }
  const port = readFileSync(portFile, 'utf8').split('\n')[0];
  const target = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done) => socket.addEventListener('open', done));
  let id = 0;
  const waiting = new Map();
  socket.addEventListener('message', (event) => {
    const message = JSON.parse(event.data);
    if (message.id && waiting.has(message.id)) {
      waiting.get(message.id)(message);
      waiting.delete(message.id);
    } else if (message.method === 'Runtime.consoleAPICalled') {
      const text = message.params.args.map((a) => a.value ?? a.description ?? '').join(' ');
      console.log(`console.${message.params.type}: ${text}`);
    } else if (message.method === 'Runtime.exceptionThrown') {
      console.log(`exception: ${message.params.exceptionDetails.exception?.description}`);
    }
  });
  const send = (method, params = {}) =>
    new Promise((done) => {
      waiting.set(++id, done);
      socket.send(JSON.stringify({ id, method, params }));
    });
  await send('Runtime.enable');
  await send('Page.enable');
  await send('Page.navigate', { url });
  await sleep(Number(seconds) * 1000);
  const shot = await send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(out, Buffer.from(shot.result.data, 'base64'));
  console.log(`saved ${out}`);
  socket.close();
} finally {
  // Chrome's own processes go with it.
  if (process.platform === 'win32') {
    spawnSync('taskkill', ['/PID', String(browser.pid), '/T', '/F'], { stdio: 'ignore' });
  } else {
    browser.kill();
  }
  await sleep(500);
  try {
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  } catch (error) {
    console.log(`left ${profile}: ${error.code}`);
  }
}
