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
        <input id="box" type="checkbox" aria-label="Agree" style="position:fixed;left:20px;top:140px">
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
  const field = async (query) => (await browser.call('find', { tab_id: tab, query })).matches[0].match(/e\d+/)[0];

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

  test('what was checked before a stop is not done after it', async () => {
    const pin = { tab_id: tab, expect_origin: browser.origin };
    const press = (stops) => outcome(browser.call('click', { ...pin, x: 120, y: 50, expect_frames: {}, expect_stops: stops }));
    const checks = {
      resolve: () => browser.call('resolve', { ...pin, use: 'click', x: 120, y: 50 }),
      tab_info: () => browser.call('tab_info', { tab_id: tab }),
      hello: () => browser.call('hello'),
      find: async () => browser.call('scroll', { ...pin, x: 120, y: 50, delta_y: 100 }),
    };
    const stops = {
      'DeskUse stops': () => browser.call('stop_all'),
      'Stop and Resume in the popup': () => browser.inWorker(() => setPaused(true).then(() => setPaused(false))),
    };
    for (const [how, stop] of Object.entries(stops)) {
      for (const [name, check] of Object.entries(checks)) {
        const { stops: mark } = await check();
        assert.equal(typeof mark, 'string', name);
        await stop();
        assert.equal(await press(mark), 'STOPPED', `${name}, ${how}`);
      }
      // Nor is anything looked at: the page may have to be judged again.
      const { stops: mark } = await checks.tab_info();
      await stop();
      assert.equal(await outcome(browser.call('resolve', { ...pin, use: 'click', x: 120, y: 50, expect_stops: mark })), 'STOPPED', how);
    }
    assert.equal(await presses(), 0);
    assert.equal(await press((await checks.resolve()).stops), 'done');
    assert.equal(await presses(), 1);
  });

  test('a stop that comes while the stored state is being read counts', async () => {
    const paused = await browser.inWorker(async () => {
      const real = chrome.storage.local.get;
      chrome.storage.local.get = async (...args) => {
        const stored = await real.apply(chrome.storage.local, args);
        await sleep(100);
        return stored;
      };
      try {
        pausedCache = null; // as in a worker that has just started
        const reading = isPaused();
        await setPaused(true);
        await reading;
        return [await isPaused(), (await real.call(chrome.storage.local, 'paused')).paused];
      } finally {
        chrome.storage.local.get = real;
        await setPaused(false);
      }
    });
    assert.deepEqual(paused, [true, true]);
  });

  test('a new worker lets go of the tabs the last one had attached to', async () => {
    assert.equal(await outcome(click()), 'done');
    assert.equal(await attached(), true);
    await browser.restart();
    await until(async () => !(await attached()), 'the debugger to let go');
    assert.equal(await outcome(click()), 'done');
    assert.equal(await presses(), 2);
    // Whatever this worker knows of its sessions, a stop ends them all.
    await browser.inWorker(() => sessions.clear());
    assert.equal(await attached(), true);
    await browser.call('stop_all');
    assert.equal(await attached(), false);
  });

  test('two calls that attach to a tab at the same time share the session', async () => {
    const read = () => outcome(browser.call('console_log', { tab_id: tab, expect_origin: browser.origin }));
    assert.deepEqual(await Promise.all([read(), read(), read()]), ['done', 'done', 'done']);
  });

  test('nothing is done after DeskUse has given up waiting', async () => {
    const box = await field('Agree');
    const requests = {
      form_input: { ref: box, value: 'true' },
      click: { x: 120, y: 50, expect_frames: {} },
      type: { ref: await field('Message'), text: 'late', expect_frames: {} },
    };
    for (const [method, params] of Object.entries(requests)) {
      assert.equal(await outcome(browser.call(method, { ...params, tab_id: tab, expect_origin: browser.origin })), 'done', method);
      const before = await browser.inPage(tab, () => {
        document.getElementById('box').checked = false;
        document.getElementById('i').value = '';
        return window.presses;
      });
      // The page is busy for longer than DeskUse waits, and then gets to what has queued up.
      await browser.inPage(tab, () => { setTimeout(() => { const until = Date.now() + 2500; while (Date.now() < until); }, 0); });
      await sleep(50);
      const answer = await browser.inWorker((m, p) => handle(m, p, 400).then(() => 'done', (e) => e.code), method, { ...params, tab_id: tab, expect_origin: browser.origin });
      assert.equal(answer, 'TIMEOUT', method);
      await sleep(300);
      const after = await browser.inPage(tab, () => [document.getElementById('box').checked, document.getElementById('i').value, window.presses]);
      assert.deepEqual(after, [false, '', before], method);
    }
  });

  test('the messages of the host: the time limit counts, and a host that goes away ends its calls', async () => {
    const seen = await browser.inWorker(async (params) => {
      const answers = [];
      const listeners = {};
      const event = (name) => ({ addListener: (fn) => { listeners[name] = fn; } });
      const real = chrome.runtime.connectNative;
      const realReconnect = scheduleReconnect;
      chrome.runtime.connectNative = () => ({ onMessage: event('message'), onDisconnect: event('disconnect'), postMessage: (m) => answers.push([m.id, m.ok || m.error.code]) });
      scheduleReconnect = () => {};
      try {
        connect();
        listeners.message({ id: 1, method: 'tab_info', params, timeout_ms: 5000 });
        await sleep(200);
        // A page with a frame of another site: the click waits a moment before it presses.
        listeners.message({ id: 2, method: 'click', params, timeout_ms: 100 });
        await sleep(400);
        listeners.message({ id: 3, method: 'click', params, timeout_ms: 5000 });
        await sleep(100);
        listeners.disconnect();
        await sleep(400);
        return answers;
      } finally {
        chrome.runtime.connectNative = real;
        scheduleReconnect = realReconnect;
      }
    }, { tab_id: tab, expect_origin: browser.origin, x: 120, y: 50, expect_frames: {} });
    assert.deepEqual(seen, [[1, true], [2, 'TIMEOUT'], [3, 'DISCONNECTED']]);
    assert.equal(await presses(), 0);
  });

  test('renaming the group while the debugger is being attached ends the call', async () => {
    const group = await browser.inWorker(async (id) => (await chrome.tabs.get(id)).groupId, tab);
    const rename = (title) => browser.inWorker((id, name) => chrome.tabGroups.update(id, { title: name || GROUP_TITLE }).then(() => {}), group, title);
    const code = await browser.inWorker(async (params, id) => {
      const real = chrome.debugger.attach;
      chrome.debugger.attach = async (...args) => {
        await chrome.tabGroups.update(id, { title: 'Mine' });
        await sleep(100);
        return real.apply(chrome.debugger, args);
      };
      try {
        return await handle('click', params).then(() => 'done', (e) => e.code);
      } finally {
        chrome.debugger.attach = real;
      }
    }, { tab_id: tab, expect_origin: browser.origin, x: 120, y: 50, expect_frames: {} }, group);
    await rename('');
    assert.equal(code, 'TAB_NOT_IN_GROUP');
    assert.equal(await presses(), 0);
    await until(async () => !(await attached()), 'the debugger to let go');
    // The last look before the press sees it too, should the event be late.
    const late = await browser.inWorker(async (params, id) => {
      const real = releaseIfOut;
      releaseIfOut = async () => {};
      try {
        await chrome.tabGroups.update(id, { title: 'Mine' });
        return await recheckTab(params.tab_id, params).then(() => 'done', (e) => e.code);
      } finally {
        releaseIfOut = real;
      }
    }, { tab_id: tab, expect_origin: browser.origin }, group);
    await rename('');
    assert.equal(late, 'TAB_NOT_IN_GROUP');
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
