// What DeskUse has checked must still hold right before the extension acts. In these tests the page
// changes at the worst moment: between the check and the input, while the call runs.
import assert from 'node:assert/strict';
import { after, before, beforeEach, describe, test } from 'node:test';

import { needsBrowser, start, until } from './harness.mjs';

const at = (left, top) => `position:fixed;left:${left}px;top:${top}px;width:200px;height:40px`;
// The same page on two sites: only its address tells them apart.
const twin = `<title>Twin</title><button style="${at(20, 20)}">Go</button><input id="field" aria-label="Field" style="${at(20, 80)}" autofocus>
  <script>window.log = [];
    for (const t of ['mousedown', 'keydown', 'input']) addEventListener(t, (e) => log.push(t), true);</script>`;

describe('checks right before the input', needsBrowser, () => {
  let browser;
  let tab;

  before(async () => {
    browser = await start((other) => ({
      '/': `${twin}
        <input id="secret" type="password" aria-label="Secret" style="${at(20, 140)}">
        <iframe id="frame" src="${other}/inside" style="position:fixed;left:300px;top:20px;width:300px;height:200px;border:0"></iframe>
        <script>window.inside = []; addEventListener('message', (e) => inside.push(e.data));</script>`,
      '/ask': '<title>Ask</title><button onclick="alert(\'Welcome\'); window.answer = confirm(\'Delete all files?\')">Go</button>',
    }), {
      framePages: {
        '/twin': twin,
        '/inside': `<button style="${at(0, 0)}">Inside</button><input id="in" aria-label="Inner" style="${at(0, 60)}">
          <script>for (const t of ['mousedown', 'input']) addEventListener(t, () => parent.postMessage(t, '*'), true);</script>`,
      },
    });
  });
  after(() => browser?.close());

  beforeEach(async () => {
    tab = await browser.open('/', { front: true });
  });

  const pin = () => ({ tab_id: tab, expect_origin: browser.origin });
  const page = (fn, ...args) => browser.inPage(tab, fn, ...args);
  const ref = async (query) => (await browser.call('find', { ...pin(), query })).matches[0].match(/e\d+/)[0];
  const resolve = (params) => browser.call('resolve', { ...pin(), ...params });
  const rated = ({ element }) => ({
    expect_element: element && { ref: element.ref ?? null, tag: element.tag, role: element.role, type: element.type ?? null, name: element.name },
    expect_frames: { frames: element?.frames ?? [], unresolved: false, url: null, src: null },
  });
  const code = (promise) => promise.then(() => 'done', (e) => e.code);
  const go = (url) => browser.inWorker(async (id, to) => {
    const load = await watchLoad(id);
    await chrome.tabs.update(id, { url: to });
    await load.until(5000);
  }, tab, url);

  // One request, during which the worker's own function `step` is followed by `change`, once, before
  // the worker goes on. `change` is an address the tab goes to, or a function that runs in the page.
  const during = (step, change, method, params) => browser.inWorker(`async (id, m, p) => {
    const real = globalThis.${step};
    const wait = watchLoad;
    let done = false;
    globalThis.${step} = async (...args) => {
      const result = await real(...args);
      if (!done) {
        done = true;
        ${typeof change === 'string' ? `
        const load = await wait(id);
        await chrome.tabs.update(id, { url: ${JSON.stringify(change)} });
        await load.until(5000);` : `
        await chrome.scripting.executeScript({ target: { tabId: id }, world: 'MAIN', func: ${change} });`}
      }
      return result;
    };
    try {
      return await handle(m, p).then((r) => ({ code: 'done', result: r }), (e) => ({ code: e.code, message: e.message }));
    } finally {
      globalThis.${step} = real;
    }
  }`, tab, method, { ...pin(), ...params });

  const twinLog = () => page(() => [location.pathname, ...window.log]);

  test('a script runs in the document that was checked last, or nowhere', async () => {
    const run = (text) => browser.call('evaluate', { ...pin(), code: text });
    assert.equal((await run('const a = await Promise.resolve(2); a * 21')).value, 42);
    await go(`${browser.origin}/?next`);
    assert.equal((await run('location.search')).value, '?next');
    // The tab goes away after the very last look at its address.
    for (const recording of [false, true]) {
      if (recording) await browser.call('console_log', pin());
      const late = await during('recheckTab', `${browser.other}/twin`, 'evaluate', { code: 'window.log.push("script")' });
      assert.equal(late.code, 'TAB_CHANGED');
      assert.deepEqual(await twinLog(), ['/twin']);
      await go(`${browser.origin}/`);
      assert.equal((await run('location.pathname')).value, '/', `recording: ${recording}`);
    }
    // It does not keep from the log what the page has said before.
    tab = await browser.open('/');
    await page(() => console.log('early'));
    await run('1');
    const { messages } = await browser.call('console_log', pin());
    assert.ok(messages.some((m) => m.text === 'early'), JSON.stringify(messages));
  });

  test('a page that nobody has judged is not described', async () => {
    const other = await during('attach', `${browser.other}/twin`, 'resolve', { use: 'click', x: 100, y: 40 });
    const { looked, element, url, title } = other.result;
    assert.deepEqual([looked, element, url, title], [false, undefined, `${browser.other}/twin`, 'Twin']);
    const touched = await browser.inWorker(async (id) => (await chrome.scripting.executeScript({ target: { tabId: id }, func: () => !!globalThis.__deskuseDom }))[0].result, tab);
    assert.equal(touched, false, 'nor is it looked at');
    // The same when the tab goes on while the page is being looked at.
    for (const [step, params] of [['aimAt', { use: 'click', x: 100, y: 40 }], ['focusNow', { use: 'focus' }]]) {
      tab = await browser.open('/', { front: true });
      const { result } = await during(step, `${browser.other}/twin`, 'resolve', params);
      assert.deepEqual([result.looked, result.element, result.url], [false, undefined, `${browser.other}/twin`], step);
    }
  });

  test('only the dialog that was read is answered', async () => {
    tab = await browser.open('/ask', { front: true });
    const { x, y } = await resolve({ use: 'click', ref: await ref('Go') });
    assert.equal((await browser.call('click', { ...pin(), x, y })).dialog.message, 'Welcome');
    const { dialog: rated } = await browser.call('dialog_info', { tab_id: tab });
    const { type, message, url } = rated;
    const answer = (accept) => browser.call('dialog', { ...pin(), accept, expect_dialog: { type, message, url } });
    // The person presses OK there, and the page asks something else.
    await browser.inWorker((id) => cdp(id, 'Page.handleJavaScriptDialog', { accept: true }), tab);
    const next = await until(async () => (await browser.call('dialog_info', { tab_id: tab })).dialog, 'the next dialog');
    assert.equal(next.message, 'Delete all files?');
    assert.equal(await code(answer(true)), 'ELEMENT_CHANGED');
    assert.equal(await code(answer(false)), 'ELEMENT_CHANGED');
    assert.equal((await browser.call('dialog_info', { tab_id: tab })).dialog.message, 'Delete all files?');
    const done = await browser.call('dialog', { ...pin(), accept: false, expect_dialog: { type: next.type, message: next.message, url: next.url } });
    assert.equal(done.accepted, false);
    assert.equal(await page(() => window.answer), false);
  });
});
