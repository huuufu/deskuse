// Scrolling: the answer comes when the page has come to rest, and says whether it moved.
import assert from 'node:assert/strict';
import { after, before, describe, test } from 'node:test';

import { needsBrowser, sleep, start, until } from './harness.mjs';

describe('scrolling', needsBrowser, () => {
  let browser;
  let tab;

  before(async () => {
    browser = await start((other) => ({
      '/framed': `<title>Framed</title><style>body { margin: 0; height: 5000px }</style><iframe src="${other}/" style="position:fixed;left:0;top:0;width:400px;height:400px;border:0"></iframe>`,
      '/': `<title>Long</title><style>body { margin: 0; height: 5000px }</style>
        <div id="box" style="position:fixed;left:400px;top:100px;width:200px;height:200px;overflow:auto"><p style="height:900px">Inside</p></div>
        <script>window.wheels = 0; addEventListener('wheel', () => wheels++, { passive: true });</script>`,
      '/map': `<title>Map</title><script>window.zoom = 0; addEventListener('wheel', (e) => { e.preventDefault(); zoom += e.deltaY; }, { passive: false });</script>`,
    }), { framePages: { '/': '<body style="margin:0;height:3000px">' } });
  });
  after(() => browser?.close());

  const scroll = (params) => browser.call('scroll', { tab_id: tab, expect_origin: browser.origin, x: 100, y: 300, delta_x: 0, delta_y: 300, ...params });
  const place = () => browser.inPage(tab, () => ({ page: scrollY, box: document.getElementById('box').scrollTop, wheels: window.wheels }));

  test('a tab in front gets the wheel, and has stopped when the answer comes', async () => {
    tab = await browser.open('/', { front: true });
    const { method, moved } = await scroll();
    const then = await place();
    assert.deepEqual([method, moved, then.page, then.wheels], ['wheel', true, 300, 1]);
    await sleep(300);
    assert.equal((await place()).page, 300);
    await scroll({ x: 500, y: 200 });
    assert.deepEqual([(await place()).page, (await place()).box], [300, 300]);
    await scroll({ delta_y: -300 });
    assert.equal((await place()).page, 0);
  });

  test('a tab behind is scrolled at once, also while the debugger is attached', async () => {
    tab = await browser.open('/');
    await browser.call('key', { tab_id: tab, expect_origin: browser.origin, keys: ['Escape'], expect_frames: {} });
    const { method, moved } = await scroll();
    assert.deepEqual([method, moved, (await place()).page], ['script', true, 300]);
  });

  test('in a frame of another site only the frame scrolls', async () => {
    for (const front of [true, false]) {
      tab = await browser.open('/framed', { front });
      const { method, moved } = await scroll();
      assert.deepEqual([method, moved], front ? ['wheel', undefined] : ['script', true]);
      await until(() => browser.inFrame(tab, () => scrollY === 300), `the frame to scroll (front: ${front})`);
      assert.equal(await browser.inPage(tab, () => scrollY), 0);
    }
  });

  test('at the end of the page nothing moves, and the answer says so', async () => {
    for (const front of [true, false]) {
      tab = await browser.open('/', { front });
      // Chrome's bar about debugging takes some of the height when it comes: there is more to scroll.
      await scroll();
      const height = () => browser.inPage(tab, () => innerHeight);
      let before;
      do {
        before = await height();
        await sleep(200);
      } while (await height() !== before);
      await browser.inPage(tab, () => scrollTo(0, document.documentElement.scrollHeight));
      assert.equal((await scroll()).moved, false, `front: ${front}`);
      assert.equal((await scroll({ delta_y: -300 })).moved, true, `front: ${front}`);
    }
  });

  test('a page that gets the wheel late is not scrolled twice', async () => {
    tab = await browser.open('/', { front: true });
    await browser.inWorker(() => {
      const real = globalThis.cdp;
      globalThis.restore = () => { globalThis.cdp = real; };
      globalThis.cdp = async (tabId, method, params) => {
        if (params?.type === 'mouseWheel') await sleep(400);
        return real(tabId, method, params);
      };
    });
    try {
      const { method, moved } = await scroll();
      assert.deepEqual([method, moved, (await place()).page], ['wheel', true, 300]);
    } finally {
      await browser.inWorker(() => globalThis.restore());
    }
  });

  test('a page that uses the wheel itself gets it, in front and behind', async () => {
    for (const front of [true, false]) {
      tab = await browser.open('/map', { front });
      const { moved } = await scroll();
      assert.deepEqual([moved, await browser.inPage(tab, () => window.zoom)], [false, 300], `front: ${front}`);
    }
  });
});
