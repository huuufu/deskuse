// Navigation ends with Chrome's own events, not with the next look at a clock.
import assert from 'node:assert/strict';
import { after, before, describe, test } from 'node:test';

import { needsBrowser, start, until } from './harness.mjs';

describe('navigation', needsBrowser, () => {
  let browser;
  let tab;
  // Requests for /late: the test answers them when it likes.
  const late = [];
  const answerLate = () => late.splice(0).forEach((response) => response.end());

  before(async () => {
    browser = await start({
      '/': '<title>First</title>first',
      '/second': '<title>Second</title>second',
      '/late': (request, response) => { late.push(response); },
      '/picture': '<title>Picture</title><p id="text">Read me</p><img src="/late">',
      '/slow': (request, response) => { setTimeout(() => response.end('<!doctype html><title>Slow</title>slow'), 400); },
      '/nothing': (request, response) => {
        response.statusCode = 204;
        response.end();
      },
      '/moved': (request, response) => {
        response.statusCode = 302;
        response.setHeader('location', '/second?moved');
        response.end();
      },
      '/script-moved': '<title>Moving</title><script>location.replace("/second?script")</script>',
      '/leave': '<title>Unsaved</title><button style="width:200px;height:80px">Edit</button><script>addEventListener("beforeunload", (e) => e.preventDefault())</script>',
    });
    tab = await browser.open('/');
  });
  after(async () => {
    answerLate();
    await browser?.close();
  });

  const go = async (params) => {
    const started = performance.now();
    const answer = await browser.call('navigate', { tab_id: tab, expect_origin: browser.origin, ...params });
    return { ...answer, ms: performance.now() - started };
  };
  const to = (page, params) => go({ url: browser.origin + page, ...params });

  test('a page is reported as soon as it has loaded', async () => {
    const times = [];
    for (let i = 0; i < 5; i++) {
      const { title, loaded, load_state: state, ms } = await to(`/second?${i}`);
      assert.deepEqual([title, loaded, state], ['Second', true, 'complete']);
      times.push(ms);
    }
    // One of five may be held up by something else; the old fixed wait was 150 ms every time.
    assert.ok(Math.min(...times) < 120, `${times.map(Math.round)} ms`);
  });

  test('the page before is never taken for the new one', async () => {
    for (const wait of ['interactive', 'complete']) {
      const answer = await to('/slow', { wait });
      assert.equal(answer.title, 'Slow', wait);
      assert.ok(answer.url.endsWith('/slow'), answer.url);
      await to('/');
    }
  });

  test('"interactive" does not wait for pictures, "complete" does', async () => {
    const early = await to('/picture', { wait: 'interactive' });
    assert.deepEqual([early.title, early.loaded, early.load_state], ['Picture', false, 'interactive']);
    const { text } = await browser.call('get_text', { tab_id: tab, expect_origin: browser.origin });
    assert.equal(text, 'Read me');
    answerLate();

    let finished = false;
    const whole = to('/picture?2').then((answer) => {
      finished = true;
      return answer;
    });
    await until(() => late.length, 'the picture to be asked for');
    assert.equal(finished, false);
    answerLate();
    assert.equal((await whole).load_state, 'complete');
  });

  test('an answer without a page leaves the tab as it is', async () => {
    await to('/second');
    for (const wait of ['interactive', 'complete']) {
      const answer = await to('/nothing', { wait });
      assert.deepEqual([answer.title, answer.loaded], ['Second', true], wait);
    }
  });

  test('redirects end at the last page', async () => {
    assert.ok((await to('/moved')).url.endsWith('/second?moved'));
    assert.ok((await to('/script-moved')).url.endsWith('/second?script'));
  });

  // Chrome skips a page nobody has used when it goes back, and before "leave page?".
  const use = () => browser.call('click', { tab_id: tab, expect_origin: browser.origin, x: 50, y: 40, expect_frames: {} });

  test('back, forward, reload and a jump within the page', async () => {
    await to('/');
    await use();
    await to('/second');
    await use();
    await to('/second#part');
    for (const wait of ['interactive', 'complete']) {
      const step = async (history) => new URL((await go({ history, wait })).url);
      assert.equal((await step('back')).hash, '', wait);
      assert.equal((await step('back')).pathname, '/', wait);
      assert.equal((await step('forward')).pathname, '/second', wait);
      assert.equal((await step('forward')).hash, '#part', wait);
      assert.equal((await step('reload')).hash, '#part', wait);
    }
  });

  test('a new tab is reported the same way', async () => {
    const early = await browser.call('tab_create', { url: `${browser.origin}/picture?3`, wait: 'interactive' });
    assert.deepEqual([early.title, early.load_state], ['Picture', 'interactive']);
    answerLate();
    const whole = await browser.call('tab_create', { url: `${browser.origin}/second` });
    assert.deepEqual([whole.title, whole.loaded], ['Second', true]);
  });

  test('a "leave page?" dialog ends the wait', async () => {
    await to('/leave');
    await use();
    const asked = await to('/second');
    assert.equal(asked.dialog?.type, 'beforeunload');
    assert.equal(asked.loaded, false);
    assert.ok(asked.ms < 5000, `${asked.ms} ms`);
    await browser.call('dialog', { tab_id: tab, expect_origin: browser.origin, accept: true });
    await until(async () => (await browser.call('tab_info', { tab_id: tab })).title === 'Second', 'the next page');
  });

  // On a busy PC the page is quicker than Chrome's answer to the extension, now and then.
  describe('when Chrome answers late', () => {
    const answersAfter = (method, what) => browser.inWorker(`() => {
      const real = chrome.tabs.${method};
      globalThis.restore = () => { chrome.tabs.${method} = real; };
      chrome.tabs.${method} = async (...args) => {
        const tab = await real.apply(chrome.tabs, args);
        const there = ${what};
        for (let i = 0; i < 200 && !(await there(tab.id)); i++) await sleep(20);
        return tab;
      };
    }`);
    const restore = () => browser.inWorker(() => globalThis.restore());

    test('a new page that is there by then is not taken for an old one', async () => {
      await answersAfter('create', "async (id) => (await chrome.tabs.get(id)).title === 'Picture'");
      try {
        const started = performance.now();
        const early = await browser.call('tab_create', { url: `${browser.origin}/picture?4`, wait: 'interactive' });
        assert.deepEqual([early.title, early.load_state], ['Picture', 'interactive']);
        assert.ok(performance.now() - started < 5000);
      } finally {
        await restore();
        answerLate();
      }
    });

    test('a "leave page?" dialog that is open by then ends the wait', async () => {
      await to('/leave');
      await use();
      await answersAfter('update', 'async (id) => sessions.get(id).dialog');
      try {
        const asked = await to('/second');
        assert.equal(asked.dialog?.type, 'beforeunload');
        assert.ok(asked.ms < 5000, `${asked.ms} ms`);
      } finally {
        await restore();
      }
      await browser.call('dialog', { tab_id: tab, expect_origin: browser.origin, accept: true });
    });
  });
});
