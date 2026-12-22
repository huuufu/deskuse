// dom.js is sent to a page once, and again only when the page or its version is another.
import assert from 'node:assert/strict';
import { after, before, describe, test } from 'node:test';

import { needsBrowser, start } from './harness.mjs';

describe('page helpers', needsBrowser, () => {
  let browser;
  let tab;

  before(async () => {
    browser = await start((other) => ({
      '/': `<title>Helpers</title><button>Go</button>
        <iframe src="${other}/" style="position:fixed;left:300px;top:20px;width:300px;height:200px;border:0"></iframe>`,
    }), { framePages: { '/': '<button style="position:fixed;left:0;top:0;width:200px;height:100px">Inside</button>' } });
    tab = await browser.open('/', { front: true });
    // Count how often the whole file goes to the page, to its frames, and to neither.
    await browser.inWorker(() => {
      globalThis.sent = { page: 0, frames: 0 };
      const execute = chrome.scripting.executeScript;
      chrome.scripting.executeScript = (injection, ...rest) => {
        if (injection.files && injection.files.includes('dom.js')) sent.page++;
        return execute.call(chrome.scripting, injection, ...rest);
      };
      const command = chrome.debugger.sendCommand;
      chrome.debugger.sendCommand = (target, method, params, ...rest) => {
        if (params && params.expression && params.expression.length > 10000) sent.frames++;
        return command.call(chrome.debugger, target, method, params, ...rest);
      };
    });
  });
  after(() => browser?.close());

  const sent = () => browser.inWorker(() => {
    const now = { ...globalThis.sent };
    globalThis.sent.page = 0;
    globalThis.sent.frames = 0;
    return now;
  });
  const pin = () => ({ tab_id: tab, expect_origin: browser.origin });
  const button = async () => (await browser.call('find', { ...pin(), query: 'Go' })).matches[0];

  test('a page gets the file with the first look only, and keeps its element references', async () => {
    const first = await button();
    assert.match(first, /^\[e\d+\] button "Go"/);
    assert.deepEqual(await sent(), { page: 1, frames: 0 });
    assert.equal(await button(), first);
    await browser.call('read_page', pin());
    assert.deepEqual(await sent(), { page: 0, frames: 0 });
  });

  test('a new document gets it again', async () => {
    await browser.call('navigate', { ...pin(), history: 'reload' });
    await button();
    assert.deepEqual(await sent(), { page: 1, frames: 0 });
  });

  test('a page that holds another version gets this one', async () => {
    await browser.inWorker((id) => chrome.scripting.executeScript({
      target: { tabId: id },
      func: () => { globalThis.__deskuseDom = { version: 1, find: () => ({ matches: ['from the old file'] }) }; },
    }).then(() => {}), tab);
    assert.match(await button(), /"Go"/);
    assert.deepEqual(await sent(), { page: 1, frames: 0 });
  });

  test('so does the world the debugger makes in a page and in each frame', async () => {
    const look = () => browser.call('hit_test', { ...pin(), x: 350, y: 60 });
    const seen = await look();
    assert.equal(seen.element.name, 'Inside');
    assert.deepEqual(seen.element.frames, [`${browser.other}/`]);
    assert.deepEqual(await sent(), { page: 0, frames: 2 });
    assert.deepEqual(await look(), seen);
    assert.deepEqual(await sent(), { page: 0, frames: 0 });
  });
});
