// `resolve` says what an action needs to know in one answer, looks only at a page that DeskUse
// has judged, and never acts.
import assert from 'node:assert/strict';
import { after, before, beforeEach, describe, test } from 'node:test';

import { needsBrowser, start } from './harness.mjs';

describe('resolve', needsBrowser, () => {
  let browser;
  let tab;

  before(async () => {
    browser = await start((other) => ({
      '/': `<title>Look</title>
        <button id="b" style="position:absolute;left:20px;top:20px;width:200px;height:40px">Go</button>
        <input id="i" aria-label="Field" style="position:absolute;left:20px;top:80px">
        <input id="p" type="password" aria-label="Secret" style="position:absolute;left:20px;top:120px">
        <iframe src="${other}/" style="position:absolute;left:300px;top:20px;width:300px;height:200px;border:0"></iframe>
        <button id="far" style="position:absolute;left:20px;top:3000px;width:200px;height:40px">Far</button>
        <script>window.log = [];
          for (const t of ['mousemove', 'mousedown', 'click', 'keydown', 'focusin', 'input'])
            addEventListener(t, (e) => log.push(t), true);</script>`,
    }), { framePages: { '/': '<button style="position:fixed;left:0;top:0;width:200px;height:100px">Inside</button>' } });
  });
  after(() => browser?.close());

  beforeEach(async () => {
    tab = await browser.open('/', { front: true });
  });

  const judged = () => ({ expect_origin: browser.origin, expect_title: 'Look' });
  const resolve = (params) => browser.call('resolve', { tab_id: tab, ...params });
  const attached = () => browser.inWorker(async (id) => (await chrome.debugger.getTargets()).some((t) => t.tabId === id && t.attached), tab);
  const ref = async (query) => (await browser.call('find', { tab_id: tab, query })).matches[0].match(/e\d+/)[0];
  const page = () => browser.inPage(tab, () => ({ log: window.log.splice(0), scrolled: window.scrollY }));

  test('a page DeskUse has not judged is not touched', async () => {
    const far = await ref('Far');
    for (const pin of [{}, { expect_origin: 'https://example.com' }, { expect_url: 'about:blank' }, { ...judged(), expect_title: 'Another' }]) {
      const answer = await resolve({ ...pin, use: 'click', ref: far });
      assert.deepEqual(
        // `stops` is the mark that the action has to name again (stop.test.mjs). It says nothing about the page.
        { ...answer, window_id: 0, stops: typeof answer.stops },
        { tab_id: tab, title: 'Look', url: `${browser.origin}/`, active: true, window_id: 0, status: 'complete', bridge_protocol: 3, stops: 'string', looked: false },
      );
    }
    assert.deepEqual(await page(), { log: [], scrolled: 0 });
    assert.equal(await attached(), false);
  });

  test('an element: its point, what is there, and the page', async () => {
    const answer = await resolve({ ...judged(), use: 'click', ref: await ref('Go') });
    assert.equal(answer.looked, true);
    assert.deepEqual([answer.x, answer.y], [120, 40]);
    assert.deepEqual([answer.element.role, answer.element.name, answer.element.tag], ['button', 'Go', 'button']);
    assert.equal(answer.viewport.width, await browser.inPage(tab, () => innerWidth));
    assert.equal(await attached(), true, 'before the point is measured: the bar of the debugger moves the page');
    assert.deepEqual((await page()).log, []);
  });

  test('an element below the fold is scrolled into view, and nothing else happens', async () => {
    const answer = await resolve({ ...judged(), use: 'click', ref: await ref('Far') });
    assert.equal(answer.element.name, 'Far');
    const after = await page();
    assert.ok(after.scrolled > 1000);
    assert.deepEqual(after.log, []);
  });

  test('a point is given in pixels of the screenshot', async () => {
    const width = await browser.inPage(tab, () => innerWidth);
    const direct = await resolve({ ...judged(), use: 'click', x: 100, y: 40, max_width: width });
    assert.deepEqual([direct.x, direct.y, direct.element.name], [100, 40, 'Go']);
    const scaled = await resolve({ ...judged(), use: 'click', x: 50, y: 20, max_width: width / 2 });
    assert.deepEqual([scaled.x, scaled.y, scaled.element.name], [100, 40, 'Go']);
    const middle = await resolve({ ...judged(), use: 'scroll' });
    assert.equal(middle.x, Math.round(width / 2));
  });

  test('a point in a frame of another site: the element there and the frames around it', async () => {
    const answer = await resolve({ ...judged(), use: 'click', x: 400, y: 60 });
    assert.equal(answer.element.name, 'Inside');
    assert.deepEqual(answer.element.frames, [`${browser.other}/`]);
    assert.equal(answer.hop, undefined);
    assert.deepEqual((await page()).log, []);
  });

  test('a field by its reference is not focused, the focus is reported as it is', async () => {
    const field = await resolve({ ...judged(), use: 'field', ref: await ref('Field') });
    assert.deepEqual([field.element.name, field.element.editable], ['Field', true]);
    assert.equal((await resolve({ ...judged(), use: 'focus' })).element, null);
    await browser.inPage(tab, () => document.getElementById('p').focus());
    assert.equal((await resolve({ ...judged(), use: 'focus' })).element.is_password, true);
    assert.deepEqual((await page()).log, ['focusin']);
  });

  test('it waits until the bar of the debugger has moved the page', async () => {
    // The bar cannot be seen here: another height stands in for it.
    const heights = await browser.inWorker(async (id) => {
      await attach(new Call(id), id);
      const seen = [];
      const size = (height) => cdp(id, 'Emulation.setDeviceMetricsOverride', { width: 800, height, deviceScaleFactor: 1, mobile: false });
      await size(600);
      const moving = (async () => {
        for (const height of [590, 580, 570, 560]) {
          await sleep(40);
          await size(height);
          seen.push(height);
        }
      })();
      barSince = Date.now();
      await viewportAtRest(id);
      const atRest = [...seen];
      await moving;
      await cdp(id, 'Emulation.clearDeviceMetricsOverride');
      return atRest;
    }, tab);
    assert.deepEqual(heights, [590, 580, 570, 560]);
  });
});
