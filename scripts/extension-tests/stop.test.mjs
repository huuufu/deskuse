// A stop ends what is already running, not only what comes after it.
import assert from 'node:assert/strict';
import { after, before, beforeEach, describe, test } from 'node:test';

import { needsBrowser, sleep, start, until } from './harness.mjs';

describe('stopping', needsBrowser, () => {
  let browser;
  let tab;

  before(async () => {
    browser = await start((other) => ({
      '/': `<title>Stop</title><button id="b" style="position:fixed;left:20px;top:20px;width:200px;height:60px">Go</button>
        <input id="i" aria-label="Message" style="position:fixed;left:20px;top:100px">
        <iframe src="${other}/" style="position:fixed;left:300px;top:20px"></iframe>
        <script>window.presses = 0; window.keys = 0;
          addEventListener('mousedown', () => presses++, true); addEventListener('keydown', () => keys++, true);</script>`,
    }), { framePages: { '/': '<p>From another site</p>' } });
  });
  after(() => browser?.close());

  beforeEach(async () => {
    tab = await browser.open('/', { front: true });
  });

  const presses = () => browser.inPage(tab, () => window.presses);
  const attached = () => browser.inWorker(async (id) => (await chrome.debugger.getTargets()).some((t) => t.tabId === id && t.attached), tab);
  // The page embeds another site, so a click waits a moment between the move and the press: that
  // is when these tests stop it.
  const click = () => browser.call('click', { tab_id: tab, expect_origin: browser.origin, x: 120, y: 50, expect_frames: {} });
  const outcome = (promise) => promise.then(() => 'done', (e) => e.code);

  test('DeskUse stops while a click is on its way: nothing is pressed', async () => {
    const running = outcome(click());
    await until(attached, 'the debugger');
    await browser.call('stop_all');
    assert.equal(await running, 'STOPPED');
    await sleep(300);
    assert.equal(await presses(), 0);
    assert.equal(await attached(), false, 'the click must not attach the debugger again');
    // What comes after the stop is for DeskUse to refuse: here it works again.
    assert.equal(await outcome(click()), 'done');
    assert.equal(await presses(), 1);
  });

  test('the stop comes while Chrome is still attaching the debugger', async () => {
    const [ended, left] = await browser.inWorker(async (params) => {
      const real = chrome.debugger.attach;
      chrome.debugger.attach = async (...args) => {
        await real.apply(chrome.debugger, args);
        await sleep(100);
      };
      try {
        const running = handle('click', params).then(() => 'done', (e) => e.code);
        await sleep(50);
        await handle('stop_all', {});
        const code = await running;
        return [code, (await chrome.debugger.getTargets()).some((t) => t.tabId === params.tab_id && t.attached)];
      } finally {
        chrome.debugger.attach = real;
      }
    }, { tab_id: tab, expect_origin: browser.origin, x: 120, y: 50, expect_frames: {} });
    assert.equal(ended, 'STOPPED');
    assert.equal(left, false, 'the debugger stayed attached after the stop');
    assert.equal(await presses(), 0);
  });

  test('a stop ends a row of key presses in the middle', async () => {
    await browser.inPage(tab, () => document.getElementById('i').focus());
    const running = outcome(browser.call('key', { tab_id: tab, expect_origin: browser.origin, keys: ['ArrowLeft'], repeat: 50, expect_frames: {} }));
    await until(() => browser.inPage(tab, () => window.keys), 'the first key');
    await browser.call('stop_all');
    assert.equal(await running, 'STOPPED');
    const pressed = await browser.inPage(tab, () => window.keys);
    await sleep(200);
    assert.equal(await browser.inPage(tab, () => window.keys), pressed);
    assert.ok(pressed < 50, `${pressed} keys`);
  });

  test('Stop in the popup ends a running click, and only Resume lets DeskUse go on', async () => {
    const running = outcome(click());
    await until(attached, 'the debugger');
    await browser.inWorker(() => setPaused(true));
    assert.equal(await running, 'PAUSED');
    assert.equal(await presses(), 0);
    assert.equal(await outcome(click()), 'PAUSED');
    await browser.inWorker(() => setPaused(false));
    assert.equal(await outcome(click()), 'done');
  });

  test('dragging the tab out of the group ends the call and lets go of the tab', async () => {
    const running = outcome(click());
    await until(attached, 'the debugger');
    await browser.inWorker((id) => chrome.tabs.ungroup(id), tab);
    assert.equal(await running, 'TAB_NOT_IN_GROUP');
    assert.equal(await presses(), 0);
    await until(async () => !(await attached()), 'the debugger to let go');
    assert.equal(await outcome(click()), 'TAB_NOT_IN_GROUP');
  });

  test('renaming the group takes its tabs back too', async () => {
    assert.equal(await outcome(click()), 'done');
    const group = await browser.inWorker(async (id) => (await chrome.tabs.get(id)).groupId, tab);
    await browser.inWorker((id) => chrome.tabGroups.update(id, { title: 'Mine' }).then(() => {}), group);
    await until(async () => !(await attached()), 'the debugger to let go');
    await browser.inWorker((id) => chrome.tabGroups.update(id, { title: GROUP_TITLE }).then(() => {}), group);
  });
});
