// A test browser with the DeskUse extension, for the tests in this folder:
//
//   DESKUSE_TEST_CHROMIUM=<a Chromium executable> node --test "scripts/extension-tests/*.test.mjs"
//
// It needs Chromium (Playwright's build, for example): Google Chrome does not take
// --load-extension any more. Without the variable the tests are skipped. Nothing but Node is
// needed otherwise.
//
// The browser is headless, has a profile of its own that is deleted afterwards, and loads a copy
// of the extension without its key and without the nativeMessaging permission. With the real ID
// it could start the installed native messaging host, and a DeskUse server of this PC would then
// talk to the test browser instead of the person's Chrome. The tests call the extension's request
// handlers in its service worker, as the host's messages do.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const EXTENSION = fileURLToPath(new URL('../../browser-extension/', import.meta.url));
const CHROMIUM = process.env.DESKUSE_TEST_CHROMIUM;

/** Options for `test` or `describe`: skipped where there is no test browser. */
export const needsBrowser = CHROMIUM ? {} : { skip: 'set DESKUSE_TEST_CHROMIUM to a Chromium executable' };

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Wait until `check` answers something true. */
export async function until(check, what, ms = 5000) {
  const deadline = Date.now() + ms;
  for (;;) {
    const value = await check();
    if (value) return value;
    if (Date.now() > deadline) throw new Error(`waited ${ms} ms for ${what}`);
    await sleep(20);
  }
}

// Pages by path: a string, or a function (request, response) that answers itself.
async function serve(pages) {
  const server = http.createServer((request, response) => {
    const page = pages[new URL(request.url, 'http://x').pathname];
    if (page === undefined) {
      response.statusCode = 404;
      response.end();
      return;
    }
    response.setHeader('content-type', 'text/html; charset=utf-8');
    if (typeof page === 'function') page(request, response);
    else response.end(`<!doctype html>${page}`);
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return server;
}

function copyExtension(to) {
  fs.cpSync(EXTENSION, to, { recursive: true });
  const file = path.join(to, 'manifest.json');
  const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
  delete manifest.key;
  manifest.permissions = manifest.permissions.filter((p) => p !== 'nativeMessaging');
  fs.writeFileSync(file, JSON.stringify(manifest));
}

// One connection to the browser's DevTools address.
async function connect(address) {
  const socket = new WebSocket(address);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = () => reject(new Error('the browser does not answer'));
  });
  const waiting = new Map();
  let last = 0;
  socket.onmessage = (event) => {
    const message = JSON.parse(event.data);
    const one = waiting.get(message.id);
    if (!one) return;
    waiting.delete(message.id);
    if (message.error) one.reject(new Error(message.error.message));
    else one.resolve(message.result);
  };
  // A browser that has ended answers nothing any more: the test fails instead of waiting for it.
  let ended = null;
  socket.onclose = () => {
    ended = new Error('the test browser has ended');
    for (const one of waiting.values()) one.reject(ended);
    waiting.clear();
  };
  return (method, params = {}, sessionId = undefined) => new Promise((resolve, reject) => {
    if (ended) {
      reject(ended);
      return;
    }
    const id = ++last;
    waiting.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });
}

/**
 * Start a test browser and two web servers: `pages` on `origin`, `framePages` on another site
 * (`other`). `pages` may be functions of `other`, for pages that embed it.
 */
export async function start(pages, { framePages = {}, deviceScaleFactor = 1, language = 'en-US' } = {}) {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'deskuse-extension-test-'));
  const extension = path.join(home, 'extension');
  copyExtension(extension);
  const inner = await serve(framePages);
  // "localhost" and "127.0.0.1" are two sites, so the frame gets a process of its own.
  const other = `http://localhost:${inner.address().port}`;
  const outer = await serve(typeof pages === 'function' ? pages(other) : pages);
  const origin = `http://127.0.0.1:${outer.address().port}`;

  const browser = spawn(CHROMIUM, [
    '--headless=new', '--remote-debugging-port=0', '--no-first-run', '--no-default-browser-check',
    '--window-size=1280,800', `--lang=${language}`,
    // Whatever Windows is set to: a remote desktop session has no animations, for example.
    '--force-prefers-no-reduced-motion',
    `--force-device-scale-factor=${deviceScaleFactor}`,
    `--user-data-dir=${path.join(home, 'profile')}`,
    `--disable-extensions-except=${extension}`, `--load-extension=${extension}`,
    // The sandbox of a hosted Linux runner lacks what Chromium's own needs.
    ...(process.env.CI && process.platform === 'linux' ? ['--no-sandbox'] : []),
    'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] });
  const kill = () => browser.kill();
  process.on('exit', kill);
  const address = await new Promise((resolve, reject) => {
    let text = '';
    browser.stderr.on('data', (chunk) => {
      text += chunk;
      const found = text.match(/ws:\/\/\S+/);
      if (found) resolve(found[0]);
    });
    browser.once('exit', () => reject(new Error(`the browser ended: ${text}`)));
  }).catch((error) => {
    // Servers that go on would keep the tests from ending.
    inner.close();
    outer.close();
    throw error;
  });
  const send = await connect(address);

  let worker; // the debugger session of the extension's service worker
  let workerId;
  const findWorker = () => until(async () => {
    const { targetInfos } = await send('Target.getTargets');
    for (const t of targetInfos) {
      if (t.type !== 'service_worker' || !t.url.endsWith('/background.js')) continue;
      const { sessionId } = await send('Target.attachToTarget', { targetId: t.targetId, flatten: true });
      const ready = await send('Runtime.evaluate', { expression: 'typeof HANDLERS', returnByValue: true }, sessionId);
      if (ready.result.value === 'object') {
        worker = sessionId;
        workerId = t.targetId;
        return true;
      }
      await send('Target.detachFromTarget', { sessionId });
    }
    return false;
  }, 'the extension to start', 20000);
  await findWorker();

  const evaluate = async (expression) => {
    const answer = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, worker);
    if (answer.exceptionDetails) {
      const { exception, text } = answer.exceptionDetails;
      throw new Error((exception && exception.description) || text);
    }
    return answer.result.value;
  };
  const list = (args) => args.map((a) => (a === undefined ? 'undefined' : JSON.stringify(a))).join(', ');

  /** Run a function in the extension's service worker. */
  const inWorker = (fn, ...args) => evaluate(`(${fn})(${list(args)})`);

  /** Run a function in the page itself (its own world), or in its frame at `frame`. */
  const inPage = (tabId, fn, ...args) => evaluate(`chrome.scripting.executeScript({
    target: { tabId: ${tabId} }, world: 'MAIN', func: ${fn}, args: [${list(args)}],
  }).then((r) => r[0].result)`);
  const inFrame = (tabId, fn, ...args) => evaluate(`chrome.scripting.executeScript({
    target: { tabId: ${tabId}, allFrames: true }, world: 'MAIN', args: [${JSON.stringify(other)}, ${list([args])}],
    func: (origin, a) => (location.origin === origin ? { value: (${fn})(...a) } : null),
  }).then((r) => r.map((x) => x.result).find(Boolean).value)`);

  /** One request, as DeskUse sends it. Answers the result, or throws { code, message, element }. */
  const call = async (method, params = {}) => {
    const reply = await inWorker(async (m, p) => {
      try {
        return { ok: true, result: await handle(m, p) };
      } catch (e) {
        return { ok: false, code: e.code || 'ERROR', message: String(e.message || e), element: e.element };
      }
    }, method, params);
    if (reply.ok) return reply.result;
    throw Object.assign(new Error(`${reply.code}: ${reply.message}`), { code: reply.code, element: reply.element });
  };

  /** Open a page in a DeskUse tab, behind the others or in front. Answers its tab id. */
  const open = async (page, { front = false } = {}) => {
    const { tab_id: id } = await call('tab_create', { url: origin + page });
    if (front) {
      await inWorker((tabId) => chrome.tabs.update(tabId, { active: true }).then(() => {}), id);
      await until(() => inPage(id, () => document.visibilityState === 'visible'), 'the tab to come to the front');
    }
    return id;
  };

  /**
   * The person in front of a tab, through a DevTools session that the extension knows nothing of:
   * `picture` answers what is on their screen (a PNG, in base64), `click` is a click of their mouse.
   */
  const person = async (tabId) => {
    const targetId = await inWorker(async (id) => (await chrome.debugger.getTargets()).find((t) => t.tabId === id).id, tabId);
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const command = (method, params = {}) => send(method, params, sessionId);
    const mouse = (type, x, y, more) => command('Input.dispatchMouseEvent', { type, x, y, ...more });
    return {
      command,
      picture: async (params = {}) => (await command('Page.captureScreenshot', { format: 'png', ...params })).data,
      move: (x, y) => mouse('mouseMoved', x, y),
      click: async (x, y) => {
        await mouse('mouseMoved', x, y);
        await mouse('mousePressed', x, y, { button: 'left', clickCount: 1 });
        await sleep(60); // no hand is faster
        await mouse('mouseReleased', x, y, { button: 'left', clickCount: 1 });
      },
      leave: () => send('Target.detachFromTarget', { sessionId }),
    };
  };

  /** End the extension's service worker, as Chrome can at any time, and go on with the next one. */
  const restart = async () => {
    // Service workers are ended through a page of the same origin.
    const icon = await inWorker(() => chrome.runtime.getURL('icons/icon16.png'));
    const { targetId } = await send('Target.createTarget', { url: icon, background: true });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const loaded = () => send('Runtime.evaluate', { expression: `location.href === ${JSON.stringify(icon)} && document.readyState === 'complete'` }, sessionId);
    await until(async () => (await loaded()).result.value, 'a page of the extension');
    await send('ServiceWorker.enable', {}, sessionId);
    await send('ServiceWorker.stopAllWorkers', {}, sessionId);
    await until(async () => !(await send('Target.getTargets')).targetInfos.some((t) => t.targetId === workerId), 'the worker to end');
    // A tab that is closed is an event the extension listens to: Chrome starts the worker again.
    await send('Target.closeTarget', { targetId });
    await findWorker();
  };

  const close = async () => {
    process.off('exit', kill);
    const ended = new Promise((resolve) => browser.once('exit', resolve));
    await Promise.race([send('Browser.close').catch(() => {}), sleep(2000)]);
    await Promise.race([ended, sleep(5000)]);
    kill();
    for (const server of [inner, outer]) {
      server.closeAllConnections();
      server.close();
    }
    // Windows lets go of the profile's files a moment after the browser has ended.
    fs.rmSync(home, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  };

  return { origin, other, call, open, inWorker, inPage, inFrame, person, send, restart, close };
}
