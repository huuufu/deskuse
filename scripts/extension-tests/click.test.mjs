// Input is answered when it has been carried out, and nothing it caused gets lost.
import assert from 'node:assert/strict';
import { after, before, beforeEach, describe, test } from 'node:test';

import { needsBrowser, sleep, start, until } from './harness.mjs';

const BOX = 'position:fixed;left:20px;width:200px;height:40px';

describe('input', needsBrowser, () => {
  let browser;
  let tab;

  before(async () => {
    browser = await start((other) => ({
      '/': `<title>Input</title>
        <button id="plain" style="${BOX};top:0">Plain</button>
        <a id="link" href="/next" target="_blank" style="${BOX};top:50px">New tab</a>
        <button id="late" style="${BOX};top:100px" onclick="setTimeout(() => window.open('/next?late'), 250)">Later</button>
        <button id="alert" style="${BOX};top:150px" onclick="alert('Now')">Alert</button>
        <button id="soon" style="${BOX};top:200px" onclick="setTimeout(() => alert('Soon'), 5)">Alert soon</button>
        <button id="two" style="${BOX};top:250px" onclick="alert('One'); alert('Two')">Two alerts</button>
        <a id="here" href="/next?here" style="${BOX};top:300px">Same tab</a>
        <button id="menu" style="${BOX};top:350px" onclick="setTimeout(() => this.textContent = 'Open', 60)">Menu</button>
        <input id="field" aria-label="Field" style="${BOX};top:400px" onkeydown="if (event.key === 'Enter') alert('Sent')">
        <script>window.log = [];
          for (const t of ['mousemove', 'mousedown', 'mouseup', 'click', 'keydown', 'keypress', 'keyup', 'beforeinput', 'input'])
            addEventListener(t, (e) => log.push(t), true);</script>`,
      '/next': '<title>Next</title>next',
      '/frame': `<title>Frame</title><button style="${BOX};top:0">Plain</button><iframe src="${other}/" style="position:fixed;left:300px;top:0"></iframe>`,
      '/own-frame': `<title>Own</title><iframe srcdoc="<p>own"></iframe><iframe src="/next"></iframe>`,
      '/sandboxed': `<title>Sandboxed</title><iframe srcdoc="<p>cut off" sandbox="allow-scripts"></iframe>`,
    }), { framePages: { '/': '<button style="position:fixed;left:0;top:0;width:200px;height:100px" onclick="parent.postMessage(1, \'*\')">Inside</button>' } });
  });
  after(() => browser?.close());

  const open = async (page, options) => {
    tab = await browser.open(page, options);
  };
  beforeEach(() => open('/', { front: true }));

  const pin = () => ({ tab_id: tab, expect_origin: browser.origin, expect_frames: {} });
  const clickAt = async (x, y, extra) => {
    const started = performance.now();
    const answer = await browser.call('click', { ...pin(), x, y, ...extra });
    return { ...answer, ms: performance.now() - started };
  };
  const middle = (id) => browser.inPage(tab, (i) => {
    const r = document.getElementById(i).getBoundingClientRect();
    return [r.x + r.width / 2, r.y + r.height / 2];
  }, id);
  const click = async (id, extra) => clickAt(...(await middle(id)), extra);
  const log = () => browser.inPage(tab, () => window.log.splice(0));
  const names = (answer) => (answer.opened_tabs || []).map((t) => new URL(t.url).pathname + new URL(t.url).search);

  test('a click is one move, one press and one release, and no key', async () => {
    const times = [];
    for (let i = 0; i < 5; i++) {
      times.push((await click('plain')).ms);
      assert.deepEqual(await log(), ['mousemove', 'mousedown', 'mouseup', 'click']);
      // The mouse is there already: Chrome reports no second move to the same point.
      await browser.call('click', { ...pin(), x: 600, y: 500 });
      await log();
    }
    // 370 ms of fixed waits before; one of five may be held up by something else.
    assert.ok(Math.min(...times) < 200, `${times.map(Math.round)} ms`);
  });

  test('a tab behind another one is clicked as quickly', async () => {
    await open('/');
    await click('plain');
    // A few seconds after its first input such a tab draws only once a second.
    await sleep(5000);
    const times = [];
    for (let i = 0; i < 5; i++) {
      times.push((await clickAt(100 + i, 20)).ms);
      await sleep(300);
    }
    assert.ok(times.sort((a, b) => a - b)[2] < 250, `${times.map(Math.round)} ms`);
    assert.equal((await log()).filter((e) => e === 'click').length, 6);
  });

  test('the tab a link opens is in the answer', async () => {
    assert.deepEqual(names(await click('link')), ['/next']);
    const read = await browser.call('read_page', pin());
    assert.equal(read.opened_tabs, undefined, 'named once');
  });

  test('a tab that comes later is in the next answer the model gets', async () => {
    const answer = await click('late');
    assert.deepEqual(names(answer), []);
    const before = (await browser.call('tabs_list')).tabs.length;
    await until(async () => (await browser.call('tabs_list')).tabs.length > before, 'the late tab');
    // Look-ups on the way to an action do not reach the model: they must not use it up.
    await browser.call('tab_info', pin());
    await browser.call('hit_test', { ...pin(), x: 100, y: 20 });
    assert.deepEqual(names(await browser.call('find', { ...pin(), query: 'Plain' })), ['/next?late']);
    assert.deepEqual(names(await browser.call('find', { ...pin(), query: 'Plain' })), []);
  });

  test('a tab that DeskUse opens itself is not taken for the page\'s', async () => {
    await click('plain');
    await browser.call('tab_create', { url: `${browser.origin}/next?own` });
    assert.deepEqual(names(await browser.call('read_page', pin())), []);
  });

  test('a dialog ends the wait, also one that opens a moment later', async () => {
    for (const [id, message] of [['alert', 'Now'], ['soon', 'Soon']]) {
      assert.equal((await click(id)).dialog?.message, message);
      const answered = await browser.call('dialog', { ...pin(), accept: true });
      assert.equal(answered.answered.message, message);
      assert.equal(answered.dialog, null);
    }
  });

  test('the answer to a dialog names the next one', async () => {
    assert.equal((await click('two')).dialog?.message, 'One');
    assert.equal((await browser.call('dialog', { ...pin(), accept: true })).dialog?.message, 'Two');
    assert.equal((await browser.call('dialog', { ...pin(), accept: true })).dialog, null);
  });

  test('typing does not wait, and reports the dialog that Enter opens', async () => {
    await browser.inPage(tab, () => document.getElementById('field').focus());
    const started = performance.now();
    await browser.call('type', { ...pin(), text: 'hello' });
    const ms = performance.now() - started;
    assert.ok(ms < 200, `${ms} ms`);
    assert.equal(await browser.inPage(tab, () => document.getElementById('field').value), 'hello');
    const sent = await browser.call('type', { ...pin(), text: ' world', press_enter: true });
    assert.equal(sent.dialog?.message, 'Sent');
    await browser.call('dialog', { ...pin(), accept: true });
  });

  test('when a picture follows, the page has shown what the click did', async () => {
    await click('menu', { picture_follows: true });
    assert.equal(await browser.inPage(tab, () => document.getElementById('menu').textContent), 'Open');
    const moved = await click('here', { picture_follows: true });
    assert.deepEqual([moved.title, new URL(moved.url).search], ['Next', '?here']);
  });

  test('a page with a frame of another site still gets its pause before the press', async () => {
    await open('/frame', { front: true });
    const { ms } = await clickAt(100, 20);
    assert.ok(ms >= 150, `${ms} ms`);
    for (const [page, closed] of [['/frame', true], ['/sandboxed', true], ['/own-frame', false], ['/', false]]) {
      await open(page);
      const answer = await browser.inWorker(async (id) => {
        const call = new Call(id);
        await attach(call, id);
        return hasClosedFrames(id);
      }, tab);
      assert.equal(answer, closed, page);
    }
  });

  test('a click lands in a frame of another site, in a tab in front and behind', async () => {
    for (const front of [true, false]) {
      await open('/frame', { front });
      await browser.inPage(tab, () => { window.inside = 0; addEventListener('message', () => window.inside++); });
      const at = { x: 400, y: 50 };
      const { element } = await browser.call('hit_test', { ...pin(), ...at });
      assert.equal(element.name, 'Inside');
      for (let i = 0; i < 4; i++) await browser.call('click', { ...pin(), ...at, expect_frames: { frames: element.frames } });
      assert.equal(await until(() => browser.inPage(tab, () => window.inside), 'the clicks'), 4, `front: ${front}`);
    }
  });
});
