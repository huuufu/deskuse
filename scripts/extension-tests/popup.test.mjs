// The popup: what it shows, and that Resume works there and nowhere else.
import assert from 'node:assert/strict';
import { after, before, describe, test } from 'node:test';

import { needsBrowser, start, until } from './harness.mjs';

describe('the popup', needsBrowser, () => {
  let browser;
  let tab;
  let behind;
  let evaluate;

  before(async () => {
    browser = await start({
      '/': '<title>&lt;img src=x onerror=alert(1)&gt; Inbox</title><button style="position:fixed;left:0;top:0;width:200px;height:100px">Go</button>',
      '/other': '<title>Other</title>',
    });
    // The test browser has no messaging host: let the extension think it is connected.
    await browser.inWorker(() => { connect = () => {}; port = { postMessage() {} }; });
    tab = await browser.open('/', { front: true });
    behind = await browser.open('/other');
  });
  after(() => browser?.close());

  // A popup and the same page in a tab look alike from outside: take the one that was not there yet.
  const seen = new Set();
  const connectToNew = async () => {
    const { targetId } = await until(async () => (await browser.send('Target.getTargets')).targetInfos
      .find((target) => target.url.endsWith('/popup.html') && !seen.has(target.targetId)), 'the page');
    seen.add(targetId);
    const { sessionId } = await browser.send('Target.attachToTarget', { targetId, flatten: true });
    return async (expression) => {
      const { result, exceptionDetails } = await browser.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, sessionId);
      if (exceptionDetails) throw new Error(exceptionDetails.exception.description);
      return result.value;
    };
  };
  const shows = (id) => evaluate(`document.getElementById('${id}').textContent.trim()`);
  const press = (id) => evaluate(`document.getElementById('${id}').click()`);
  const paused = () => browser.inWorker(() => isPaused());

  test('it says what DeskUse does, stops it, and only its own Resume lets it go on', async (t) => {
    const opened = await browser.inWorker(() => chrome.action.openPopup().then(() => true, () => false));
    if (!opened) {
      t.skip('this browser does not open the popup without a click');
      return;
    }
    evaluate = await connectToNew();
    await until(async () => (await shows('title')) === 'Ready', 'the state');
    assert.match(await shows('last'), /^Last action: /);
    assert.equal(await shows('count'), '2');

    // Not in the tab in front: on Linux a click into that one closes the popup.
    await browser.call('click', { tab_id: behind, expect_origin: browser.origin, x: 100, y: 50, expect_frames: {} });
    await until(async () => (await shows('title')) === 'DeskUse is working', 'the state');
    assert.equal(await shows('detail'), 'In control of 1 tab right now.');
    // What a page says about itself is text.
    assert.match(await shows('tabs'), /<img src=x onerror=alert\(1\)> Inbox/);
    assert.equal(await evaluate("document.querySelectorAll('#tabs img').length"), 0);

    // Stop, and stop again: a hurried second click must not resume.
    await press('stop');
    await press('stop');
    await until(paused, 'the stop');
    await until(async () => (await shows('title')) === 'Stopped', 'the state');
    assert.deepEqual(await evaluate("[document.getElementById('stop').disabled, document.getElementById('resume').disabled]"), [true, false]);
    await press('resume');
    await until(async () => !(await paused()), 'DeskUse to go on');
    await evaluate('window.close()').catch(() => {});
  });

  test('the same page in a tab can stop, and nothing else', async () => {
    await browser.inWorker(() => chrome.tabs.create({ url: chrome.runtime.getURL('popup.html'), active: false }).then(() => {}));
    evaluate = await connectToNew();
    await until(() => evaluate("document.readyState === 'complete'"), 'the page');
    const say = (type) => evaluate(`chrome.runtime.sendMessage({ type: '${type}' }).then((r) => r === undefined ? 'no answer' : r, (e) => 'no answer')`);
    assert.equal(await say('status'), 'no answer');
    assert.equal(await say('stop'), 'no answer');
    await until(paused, 'the stop');
    assert.equal(await say('resume'), 'no answer');
    assert.equal(await paused(), true);
    await browser.inWorker(() => setPaused(false));
  });
});
