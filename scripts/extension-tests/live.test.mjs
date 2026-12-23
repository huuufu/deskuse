// What the person sees in the page while DeskUse works in it (live.js), where it must not be, and
// its Stop button.
import assert from 'node:assert/strict';
import { after, before, beforeEach, describe, test } from 'node:test';

import { needsBrowser, start, until } from './harness.mjs';

// Everything lies still and has one colour, so that a pixel of another colour is the layer's.
const plain = (more = '') => `<title>Live</title><meta charset="utf-8"><style>body { margin: 0; background: rgb(0, 0, 200); }</style>
  <button id="b" aria-label="Send" style="position:fixed;left:540px;top:300px;width:200px;height:60px;border:0;background:rgb(0,0,100)"></button>
  <input id="i" aria-label="Message" style="position:fixed;left:540px;top:400px;width:200px;height:40px;border:0;padding:0">
  <script>window.presses = []; addEventListener('mousedown', (e) => presses.push([e.clientX, e.clientY]), true);</script>${more}`;

const HOSTILE = `<style>
  * { display: block !important; visibility: hidden !important; opacity: 0 !important; transform: scale(0) !important; filter: opacity(0) !important;
      clip-path: inset(50%) !important; pointer-events: none !important; animation: none !important; transition: none !important; }
  html, body { visibility: visible !important; opacity: 1 !important; transform: none !important; filter: none !important; clip-path: none !important; }
  html { zoom: 1.5; } html > div, [popover] { display: none !important; width: 0 !important; z-index: -1 !important; }
  ::backdrop { background: rgb(0, 200, 0) !important; }</style>`;

const pages = {
  '/': plain(),
  '/other': plain('<script>document.title = "Other"</script>'),
  '/hostile': plain(HOSTILE),
  // This page takes every event for itself, before anything else in the page gets it.
  '/greedy': plain(`<script>for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'animationstart'])
    addEventListener(type, (e) => { e.preventDefault(); e.stopImmediatePropagation(); }, true);</script>`),
  '/dialog': plain('<dialog id="d" style="top:300px">Sure?</dialog><script>d.showModal()</script>'),
  '/low': plain(),
  '/long': plain('<input id="far" aria-label="Far" style="position:absolute;left:100px;top:2500px;width:200px;height:40px;border:0;padding:0"><div style="height:5000px"></div>'),
  '/link': plain('<a id="under" href="#followed" style="position:fixed;left:0;top:0;width:100%;height:90px"></a>'),
  // This page loads itself anew all the time, like some dashboards.
  '/again': plain('<script>setTimeout(() => location.reload(), 700)</script>'),
};

describe('the layer in the page', needsBrowser, () => {
  let browser;

  before(async () => {
    browser = await start(pages, { deviceScaleFactor: 1 });
  });
  after(() => browser?.close());
  beforeEach(async () => {
    await browser.inWorker(() => setPaused(false));
  });

  const pin = (tab, more) => ({ tab_id: tab, expect_origin: browser.origin, ...more });
  const click = (tab, x = 640, y = 330) => browser.call('click', pin(tab, { x, y, expect_frames: {} }));
  const paused = () => browser.inWorker(() => isPaused());

  // The colours of a picture (PNG, base64) at some points.
  const colours = (data, points) => browser.inWorker(async (picture, at) => {
    const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${picture}`)).blob());
    const canvas = new OffscreenCanvas(image.width, image.height).getContext('2d');
    canvas.drawImage(image, 0, 0);
    return at.map(([x, y]) => [...canvas.getImageData(x < 0 ? image.width + x : x, y, 1, 1).data].slice(0, 3));
  }, data, points);
  // A screenshot is a JPEG: its colours are off by one or two.
  const BLUE = ([r, g, b]) => r < 4 && g < 4 && Math.abs(b - 200) < 4;
  const AMBER = ([r, g, b]) => r > 180 && g > 130 && b < 90;
  // The line of light along the edges of the page.
  const EDGE = [[1, 300], [640, 1], [-1, 300]];

  // What the person sees, and what DeskUse gets.
  const seen = async (me) => (await colours(await me.picture(), EDGE)).every(AMBER);
  const inShot = async (tab) => {
    const shot = await browser.call('screenshot', pin(tab));
    return (await colours(shot.data, EDGE)).some((c) => !BLUE(c));
  };

  // Run something with the shadow root of the layer, which only the extension's world can open.
  const inLayer = (tab, fn, ...args) => browser.inWorker(async (tabId, code, list) => {
    const [frame] = await chrome.scripting.executeScript({
      target: { tabId },
      func: (names, a) => {
        const roots = [...document.documentElement.children].map((el) => el.popover === 'manual' && chrome.dom.openOrClosedShadowRoot(el)).filter(Boolean);
        const layer = roots.map((root) => root.querySelector('.layer')).find(Boolean);
        if (!layer) return null;
        const box = (el) => { const { left, top, right, bottom, width, height } = el.getBoundingClientRect(); return { left, top, right, bottom, width, height }; };
        const parts = {
          text: () => layer.querySelector('.text').textContent,
          label: () => layer.querySelector('.label').textContent,
          labelBox: () => box(layer.querySelector('.label')),
          opacity: () => getComputedStyle(layer).opacity,
          rings: () => layer.getAnimations({ subtree: true }).filter((an) => an.effect.target.className === 'r2').map((an) => [an.playState, Math.round(an.currentTime)]),
          stop: () => box(layer.querySelector('.stop')),
          pill: () => box(layer.querySelector('.pill')),
          pointer: () => box(layer.querySelector('.pointer')),
          target: () => ({ ...box(layer.querySelector('.target')), on: layer.querySelector('.target').classList.contains('on') }),
          moving: () => layer.getAnimations({ subtree: true }).filter((an) => an.effect.getKeyframes().some((k) => 'transform' in k)).length,
          properties: () => [...new Set(layer.getAnimations({ subtree: true }).flatMap((an) => an.effect.getKeyframes()
            .flatMap((k) => Object.keys(k))))].filter((k) => !['offset', 'computedOffset', 'easing', 'composite'].includes(k)).sort(),
        };
        return Object.fromEntries(names.map((name) => [name, parts[name](...a)]));
      },
      args: [code, list],
    });
    return frame.result;
  }, tab, fn, args);
  // The tip of the pointer has flown to the very point.
  const landed = (tab, x, y) => until(async () => {
    const { pointer } = await inLayer(tab, ['pointer']);
    return pointer.left === x && pointer.top === y;
  }, `the pointer at ${x}, ${y}`, 1500);
  const gone = async (tab) => (await inLayer(tab, [])) === null;
  const stopButton = async (tab) => {
    const { stop } = await inLayer(tab, ['stop']);
    return [Math.round((stop.left + stop.right) / 2), Math.round((stop.top + stop.bottom) / 2)];
  };

  const opened = async (page) => {
    const tab = await browser.open(page, { front: true });
    return { tab, me: await browser.person(tab) };
  };

  test('the person sees the light, the pointer and what is clicked; a screenshot shows the page alone', async () => {
    const { tab, me } = await opened('/');
    assert.equal(await seen(me), false);
    await click(tab);
    const { text, label } = await inLayer(tab, ['text', 'label']);
    await landed(tab, 640, 330);
    assert.deepEqual([text, label], ['Clicking \u201cSend\u201d', 'Controlling the pointer']);
    await until(() => seen(me), 'the light');
    assert.equal(await inShot(tab), false);
    await until(() => seen(me), 'the light after the screenshot');
    // It says that nothing is going on a moment after the last action.
    await until(async () => (await inLayer(tab, ['text'])).text === 'Waiting for the next step', 'the pill');
    assert.equal(await inShot(tab), false);
  });

  test('typing puts a frame around the field, and only transform and opacity are animated', async () => {
    const { tab } = await opened('/');
    await browser.inPage(tab, () => document.getElementById('i').focus());
    const { element } = await browser.call('resolve', pin(tab, { use: 'focus' }));
    await browser.call('type', pin(tab, { text: 'Hello', expect_element: element, expect_frames: {} }));
    const { target, text, properties } = await inLayer(tab, ['target', 'text', 'properties']);
    assert.equal(target.on, true);
    assert.deepEqual([target.left, target.top, target.right, target.bottom], [536, 396, 744, 444]);
    assert.equal(text, 'Typing in \u201cMessage\u201d');
    assert.deepEqual(properties, ['opacity', 'transform']);
    assert.equal(await browser.inPage(tab, () => document.getElementById('i').value), 'Hello');
  });

  test('for a key it says so from the start', async () => {
    const { tab } = await opened('/');
    await browser.inPage(tab, () => document.getElementById('i').focus());
    const { element } = await browser.call('resolve', pin(tab, { use: 'focus', keys: ['ctrl', 'a'] }));
    const says = () => until(async () => { const { text, label } = await inLayer(tab, ['text', 'label']) || {}; return text && [text, label]; }, 'the pill');
    assert.deepEqual(await says(), ['Pressing keys', 'CtrlA']);
    await browser.call('key', pin(tab, { keys: ['ctrl', 'a'], expect_element: element, expect_frames: {} }));
    assert.deepEqual(await says(), ['Pressing keys', 'CtrlA']);
  });

  test('it goes along when the page is scrolled to the field, or by the person', async () => {
    const around = (tab) => until(async () => {
      const { target, pointer } = await inLayer(tab, ['target', 'pointer']);
      const field = await browser.inPage(tab, () => { const { left, top } = document.getElementById('far').getBoundingClientRect(); return { left, top }; });
      return target.on && Math.abs(target.left + 4 - field.left) < 1 && Math.abs(target.top + 4 - field.top) < 1 &&
        Math.abs(pointer.left - field.left - 100) < 1 && Math.abs(pointer.top - field.top - 20) < 1;
    }, 'the frame around the field, with the pointer', 700);
    for (const method of ['type', 'form_input']) {
      const { tab } = await opened('/long');
      await click(tab);
      await landed(tab, 640, 330);
      const ref = (await browser.call('find', pin(tab, { query: 'Far' }))).matches[0].match(/e\d+/)[0];
      const { element } = await browser.call('resolve', pin(tab, { use: 'field', ref }));
      await until(async () => (await inLayer(tab, ['text'])).text.includes('Far'), 'the pill');
      // The field is not in view yet: nothing flies out of the page.
      const { pointer, target } = await inLayer(tab, ['pointer', 'target']);
      assert.deepEqual([pointer.left, pointer.top, target.on], [640, 330, false]);
      const text = method === 'type' ? { text: 'Hello' } : { value: 'Hello' };
      const done = browser.call(method, pin(tab, { ref, ...text, expect_element: element, expect_frames: {} }));
      await around(tab);
      await done;
      await browser.inPage(tab, () => scrollBy(0, 60));
      await around(tab);
      assert.equal(await browser.inPage(tab, () => document.getElementById('far').value), 'Hello');
      await until(async () => !(await inLayer(tab, ['target'])).target.on, 'the frame to go');
      // It is over: the page can be scrolled without a frame coming back.
      await browser.inPage(tab, () => scrollBy(0, 30));
      await new Promise((resolve) => { setTimeout(resolve, 100); });
      assert.equal((await inLayer(tab, ['target'])).target.on, false);
    }
  });

  test('everything has its place in a narrow page, also one that has become narrow', async () => {
    const { tab, me } = await opened('/');
    const narrow = (width) => me.command('Emulation.setDeviceMetricsOverride', { width, height: 600, deviceScaleFactor: 1, mobile: false });
    await browser.inPage(tab, () => document.getElementById('b').setAttribute('aria-label', 'Continue to the payment page now'));
    await click(tab);
    await until(async () => (await inLayer(tab, ['text']))?.text.includes('payment'), 'a long line');
    const check = async (width) => {
      const { stop, pill, labelBox } = await inLayer(tab, ['stop', 'pill', 'labelBox']);
      const seen = JSON.stringify({ width, stop, pill, labelBox });
      assert.ok(stop.width > 40 && stop.left > pill.left && stop.right < pill.right, `Stop is in the pill: ${seen}`);
      assert.ok(pill.left >= 0 && pill.right <= width, `the pill is in the page: ${seen}`);
      return labelBox;
    };
    for (const width of [500, 400, 360, 320]) {
      await narrow(width);
      await check(width);
      for (const x of [10, 175, width - 5]) {
        await click(tab, x, 318);
        const label = await until(async () => {
          const { left, right } = await check(width);
          return left >= 0 && right <= width && { left, right };
        }, `the label in the page: ${x} of ${width}`, 1000);
        assert.ok(label.right - label.left > 60);
      }
    }
    await me.command('Emulation.clearDeviceMetricsOverride');
  });

  test('a page cannot style it away', async () => {
    const { tab, me } = await opened('/hostile');
    await click(tab);
    await until(() => seen(me), 'the light');
    const { pill } = await inLayer(tab, ['pill']);
    assert.ok(pill.width > 150 && pill.height > 30, JSON.stringify(pill));
    assert.equal(await inShot(tab), false);
  });

  test('screenshots that overlap do not bring it back into each other', async () => {
    const { tab, me } = await opened('/');
    await click(tab);
    await until(() => seen(me), 'the light');
    // The first one is slow: the second begins and ends while it is under way, and then DeskUse
    // looks at the page once more before Chrome takes the picture of the first.
    const shots = await browser.inWorker(async (request) => {
      const real = globalThis.cdp;
      let release;
      const second = new Promise((resolve) => { release = resolve; });
      let first = true;
      globalThis.cdp = async (tabId, method, params) => {
        if (method === 'Page.captureScreenshot' && first) {
          first = false;
          await second;
          await new Promise((resolve) => { setTimeout(resolve, 200); });
        }
        return real(tabId, method, params);
      };
      try {
        const slow = handle('screenshot', request);
        while (first) await new Promise((resolve) => { setTimeout(resolve, 5); });
        const quick = await handle('screenshot', request);
        await handle('read_page', request);
        release();
        return [(await slow).data, quick.data];
      } finally {
        globalThis.cdp = real;
      }
    }, pin(tab));
    for (const data of shots) assert.ok((await colours(data, EDGE)).every(BLUE));
    await until(() => seen(me), 'the light after both');
  });

  test('a layer that cannot be hidden does not get into a screenshot: there is none', async () => {
    const { tab } = await opened('/');
    await click(tab);
    await until(async () => !(await gone(tab)), 'the layer');
    await browser.inWorker((id) => chrome.scripting.executeScript({
      target: { tabId: id }, func: () => { globalThis.__deskuseLive.isVisible = () => true; },
    }).then(() => {}), tab);
    await assert.rejects(browser.call('screenshot', pin(tab)), { code: 'LAYER_SHOWS' });
  });

  test('nor does one that an unloaded copy of the extension has left behind', async () => {
    const { tab, me } = await opened('/');
    await browser.inWorker((id) => chrome.scripting.executeScript({
      target: { tabId: id },
      func: () => {
        const host = document.createElement('div');
        host.popover = 'manual';
        const layer = document.createElement('div');
        layer.className = 'layer';
        layer.dataset.deskuse = '';
        layer.style.cssText = 'position:fixed;inset:0;background:rgb(251,191,36)';
        host.attachShadow({ mode: 'closed' }).append(layer);
        document.documentElement.append(host);
        host.showPopover();
      },
    }).then(() => {}), tab);
    assert.equal(await seen(me), true);
    assert.equal(await inShot(tab), false);
  });

  // The timers of the extension's world in this page run faster from now on.
  const hurry = (tab, factor) => browser.inWorker((id, by) => chrome.scripting.executeScript({
    target: { tabId: id }, args: [by],
    func: (f) => { const real = globalThis.setTimeout; globalThis.setTimeout = (fn, ms) => real(fn, ms / f); },
  }).then(() => {}), tab, factor);

  test('it comes back when a screenshot that held it is never heard of again', async () => {
    const { tab, me } = await opened('/');
    await click(tab);
    await until(() => seen(me), 'the light');
    await hurry(tab, 20);
    const { held } = await browser.inWorker((id) => inPage(id, 'screenInfo', { hold: 'forgotten' }), tab);
    assert.equal(held, true);
    assert.equal(await seen(me), false);
    // After 20 seconds, which are one here.
    await until(() => seen(me), 'the light', 2500);
  });

  test('it comes back when a dialog that interrupted a screenshot is closed', async () => {
    const { tab, me } = await opened('/');
    await click(tab);
    await until(() => seen(me), 'the light');
    const code = await browser.inWorker(async (request) => {
      const real = globalThis.cdp;
      globalThis.cdp = async (tabId, method, params) => {
        if (method !== 'Page.captureScreenshot') return real(tabId, method, params);
        real(tabId, 'Runtime.evaluate', { expression: 'alert(1)' }).catch(() => {});
        while (!sessions.get(tabId).dialog) await new Promise((resolve) => { setTimeout(resolve, 5); });
        // Chrome takes no picture now, and DeskUse gives up after ten seconds.
        throw new BridgeError('SCREENSHOT_TIMEOUT', 'Chrome did not draw the tab in time.');
      };
      try {
        return await handle('screenshot', request).then(() => 'done', (e) => e.code);
      } finally {
        globalThis.cdp = real;
      }
    }, pin(tab));
    assert.equal(code, 'SCREENSHOT_TIMEOUT');
    await browser.call('dialog', pin(tab, { accept: true }));
    await until(() => seen(me), 'the light', 2000);
  });

  test('after a screenshot it is there at once, and a ring goes on where it was', async () => {
    const { tab } = await opened('/');
    await click(tab);
    await until(async () => (await inLayer(tab, ['rings']))?.rings.length > 0, 'the ring', 400);
    await browser.inWorker((id) => inPage(id, 'screenInfo', { hold: 'a' }).then(() => {}), tab);
    // The ring takes 420 ms, and the capture longer than that.
    await new Promise((resolve) => { setTimeout(resolve, 500); });
    const [[state, at]] = (await inLayer(tab, ['rings'])).rings;
    assert.equal(state, 'paused');
    assert.ok(at < 400, `${at} ms`);
    await browser.inWorker((id) => inPage(id, 'releaseLayer', { token: 'a' }).then(() => {}), tab);
    assert.equal((await inLayer(tab, ['opacity'])).opacity, '1');
    await until(async () => (await inLayer(tab, ['rings'])).rings.length === 0, 'the ring to end', 1000);
  });

  test('a page that loads itself anew does not keep it, nor does the person who goes on in the tab', async () => {
    const { tab } = await opened('/again');
    await browser.call('get_text', pin(tab));
    // A page that is just being replaced gives no answer.
    const shows = () => gone(tab).then((is) => !is, () => null);
    await until(() => browser.inPage(tab, () => performance.navigation.type === 1).catch(() => false), 'the page to load itself anew');
    await until(shows, 'the layer');
    const working = () => browser.inWorker(async (id) => (await status()).tabs.find((t) => t.id === id).working, tab);
    assert.equal(await working(), true);
    // The request was ten seconds ago now: two more, in which the page loads itself anew at least once.
    await browser.inWorker((id) => { layers.get(id).told -= 10000; }, tab);
    await until(async () => !(await working()), 'the tab to be free again', 4000);
    // What was on its way to the page may still come. It does not stay.
    let looks = 0;
    await until(async () => {
      await new Promise((resolve) => { setTimeout(resolve, 100); });
      looks = (await shows()) === true ? 0 : looks + 1;
      return looks > 15;
    }, 'the layer to stay away', 8000);
    await browser.call('tab_close', { tab_id: tab });
  });

  test('it leaves by itself when no cue comes any more', async () => {
    const { tab } = await opened('/');
    await hurry(tab, 25);
    await click(tab);
    await until(async () => !(await gone(tab)), 'the layer');
    // 25 seconds after the last cue: one second here. The debugger is attached for longer.
    await until(() => gone(tab), 'the layer to leave', 3000);
    assert.equal(await browser.inPage(tab, () => document.documentElement.children.length), 2);
  });

  test('only a tab in front has it', async () => {
    const { tab, me } = await opened('/');
    await click(tab);
    await until(() => seen(me), 'the light');
    const other = await browser.open('/other', { front: true });
    await until(() => gone(tab), 'the layer of the tab behind to leave');
    await click(tab);
    await click(other);
    await until(async () => !(await gone(other)), 'the layer of the tab in front');
    assert.equal(await gone(tab), true);
    // The person comes back to a tab that DeskUse still works in.
    await browser.inWorker((id) => chrome.tabs.update(id, { active: true }).then(() => {}), tab);
    await until(() => seen(me), 'the light in the tab that is in front again');
  });

  test('the next page of the tab gets it as well', async () => {
    const { tab, me } = await opened('/');
    await click(tab);
    await browser.call('navigate', pin(tab, { url: `${browser.origin}/other` }));
    await until(() => seen(me), 'the light');
    await landed(tab, 640, 330);
  });

  test('letting go of the tab takes it away', async () => {
    const { tab } = await opened('/');
    await click(tab);
    await until(async () => !(await gone(tab)), 'the layer');
    await browser.call('stop_all');
    await until(() => gone(tab), 'the layer to leave');
    // In the middle of a click: what the click still has to say does not bring it back.
    const { x, y } = { x: 640, y: 330 };
    const clicked = browser.call('click', pin(tab, { x, y, click_count: 3, expect_frames: {} })).catch(() => {});
    await until(async () => !(await gone(tab)), 'the layer');
    await browser.call('stop_all');
    await clicked;
    await until(() => gone(tab), 'the layer to leave', 1500);
    await click(tab);
    await until(async () => !(await gone(tab)), 'the layer');
    await browser.inWorker(async (id) => {
      const cue = (what) => playCues(id, [{ do: what, sent: Date.now(), attached: true }], false);
      await cue('end');
      await cue('done');
    }, tab);
    await until(() => gone(tab), 'the layer to leave', 1500);
  });

  test('it is not part of the page: not in what DeskUse reads, not in its looks, not on paper', async () => {
    const { tab, me } = await opened('/');
    await browser.inPage(tab, () => { document.title = 'Steady'; });
    const read = async () => {
      // Chrome's bar about debugging takes some of the height when it comes.
      const { viewport, ...page } = await browser.call('read_page', pin(tab, { scope: 'all' }));
      return page;
    };
    const before = await read();
    await click(tab);
    await until(() => seen(me), 'the light');
    assert.deepEqual(await read(), before);
    const { matches } = await browser.call('find', pin(tab, { query: 'Stop' }));
    assert.deepEqual(matches, []);
    await me.command('Emulation.setEmulatedMedia', { media: 'print' });
    assert.equal(await seen(me), false);
  });

  // Chrome gives a page in which something moves the turn of a wheel up to two frames later, and
  // draws it over and over. (An animation goes on when its element is gone.)
  test('nothing in it moves between two actions, or goes on when it has left', async () => {
    const { tab } = await opened('/');
    const inTab = (fn) => browser.inWorker(`(id) => chrome.scripting.executeScript({ target: { tabId: id }, func: ${fn} }).then((r) => r[0].result)`, tab);
    await inTab(() => {
      globalThis.started = [];
      const animate = Element.prototype.animate;
      Element.prototype.animate = function (...args) {
        const animation = animate.apply(this, args);
        started.push(animation);
        return animation;
      };
    });
    const running = () => inTab(() => started.filter((a) => a.playState === 'running').length);
    await click(tab);
    await until(async () => !(await gone(tab)), 'the layer');
    assert.ok(await inTab(() => started.length) > 0);
    await until(async () => (await running()) === 0, 'everything to come to rest', 3000);
    assert.equal(await gone(tab), false);
    await click(tab, 200, 700);
    await browser.call('stop_all');
    await until(() => gone(tab), 'the layer to leave');
    assert.equal(await running(), 0);
  });

  test('with reduced motion nothing flies or grows', async () => {
    const { tab, me } = await opened('/');
    await me.command('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
    await click(tab);
    const { moving, pointer } = await inLayer(tab, ['moving', 'pointer']);
    assert.equal(moving, 0);
    assert.deepEqual([pointer.left, pointer.top], [640, 330]);
  });

  describe('Stop', () => {
    for (const page of ['/', '/hostile', '/greedy', '/dialog']) {
      test(`the person can press it: ${page}`, async () => {
        const { tab, me } = await opened(page);
        await click(tab, 200, 700);
        await until(() => seen(me), 'the light');
        const [x, y] = await stopButton(tab);
        await me.click(x, y);
        await until(paused, 'the stop');
        await until(async () => (await inLayer(tab, ['text'])).text.startsWith('Stopped.'), 'the pill to say so');
        // Amber means that the AI is in control: not any more.
        await until(async () => !(await seen(me)), 'the light to go out', 2000);
        assert.equal(await gone(tab), false);
        await assert.rejects(click(tab), { code: 'PAUSED' });
      });
    }

    // document.open() takes the listeners off everything that is in the page.
    for (const more of ['', '<dialog id="d" style="top:300px">Sure?</dialog><script>d.showModal()</script>']) {
      test(`the person can press it in a page that has written itself anew${more && ', behind a dialog'}`, async () => {
        const { tab, me } = await opened('/');
        await click(tab, 200, 700);
        await until(() => seen(me), 'the light');
        await browser.inPage(tab, (html) => { document.open(); document.write(html); document.close(); }, `<title>New</title><body style="background:rgb(0,0,200)">${more}`);
        assert.equal(await browser.inPage(tab, () => document.title), 'New');
        await until(() => seen(me), 'the light to come back');
        await me.click(...(await stopButton(tab)));
        await until(paused, 'the stop');
      });
    }

    test('a press on it during a screenshot is not one on what lies below', async () => {
      const { tab, me } = await opened('/link');
      await click(tab, 200, 700);
      await until(() => seen(me), 'the light');
      const at = await stopButton(tab);
      const followed = () => browser.inPage(tab, () => location.hash);
      await browser.inWorker((id) => inPage(id, 'screenInfo', { hold: 'a' }).then(() => {}), tab);
      await me.click(...at);
      await until(paused, 'the stop');
      assert.equal(await followed(), '');
      // The next press is the page's again.
      await me.click(300, 45);
      await until(async () => (await followed()) === '#followed', 'the link');
    });

    test('DeskUse never presses it: the page gets the click', async () => {
      const { tab } = await opened('/');
      await click(tab);
      await until(async () => !(await gone(tab)), 'the layer');
      for (let i = 0; i < 4; i++) {
        const [x, y] = await stopButton(tab);
        await click(tab, x, y);
        assert.deepEqual(await browser.inPage(tab, () => window.presses.at(-1)), [x, y]);
        const { pill } = await inLayer(tab, ['pill']);
        assert.ok(y < pill.top || y > pill.bottom, 'the pill has made room');
      }
      assert.equal(await paused(), false);
    });

    test('nor in a page that is too low to make room, or one that gets the layer just then', async () => {
      const { tab, me } = await opened('/low');
      await me.command('Emulation.setDeviceMetricsOverride', { width: 600, height: 60, deviceScaleFactor: 1, mobile: false });
      await click(tab, 100, 30);
      await until(async () => !(await gone(tab)), 'the layer');
      const [x, y] = await stopButton(tab);
      await click(tab, x, y);
      assert.deepEqual(await browser.inPage(tab, () => window.presses.at(-1)), [x, y]);
      await browser.call('stop_all');
      await until(() => gone(tab), 'the layer to leave');
      await me.command('Emulation.clearDeviceMetricsOverride');
      for (let i = 0; i < 5; i++) {
        // The screenshot is what brings the layer in, a moment after its answer.
        await browser.call('screenshot', pin(tab));
        await click(tab, 720, 32);
        assert.deepEqual(await browser.inPage(tab, () => window.presses.at(-1)), [720, 32]);
        await browser.call('stop_all');
        await until(() => gone(tab), 'the layer to leave');
      }
      assert.equal(await paused(), false);
    });

    test('a tab can only stop: it cannot resume, reconnect or ask, and gets no answer', async () => {
      const { tab } = await opened('/');
      const say = (type) => browser.inWorker(async (id, message) => {
        const [frame] = await chrome.scripting.executeScript({
          target: { tabId: id }, args: [message],
          func: (m) => chrome.runtime.sendMessage({ type: m }).then((r) => ({ answer: r === undefined ? 'none' : r }), (e) => ({ error: e.message })),
        });
        return frame.result;
      }, tab, type);
      await browser.inWorker(async () => {
        // The extension connects by itself as well, after a while and once a minute.
        clearTimeout(reconnectTimer);
        await chrome.alarms.clearAll();
        globalThis.connects = 0;
        globalThis.realConnect = connect;
        connect = () => { globalThis.connects++; };
      });
      for (const type of ['status', 'reconnect', 'resume']) assert.ok(!(await say(type)).answer?.tabs, type);
      assert.equal(await browser.inWorker(() => globalThis.connects), 0);
      assert.equal(await paused(), false);
      await say('stop');
      assert.equal(await paused(), true);
      await say('resume');
      assert.equal(await paused(), true);
      // Nor can it write to the storage that keeps the stop.
      const write = await browser.inWorker(async (id) => (await chrome.scripting.executeScript({
        target: { tabId: id },
        func: async () => { try { await chrome.storage.local.set({ paused: false }); return 'written'; } catch (e) { return 'refused'; } },
      }))[0].result, tab);
      assert.equal(write, 'refused');
      assert.equal(await browser.inWorker(async () => (await chrome.storage.local.get('paused')).paused), true);
      await browser.inWorker(() => { connect = globalThis.realConnect; });
    });
  });

  // The last one: the extension does not come back in this browser.
  test('it leaves by itself when the extension is unloaded', async () => {
    const { tab, me } = await opened('/');
    await click(tab);
    await until(() => seen(me), 'the light');
    const count = async () => (await me.command('Runtime.evaluate', { expression: 'document.documentElement.children.length', returnByValue: true })).result.value;
    assert.equal(await count(), 3);
    await browser.inWorker(() => { setTimeout(() => chrome.runtime.reload(), 50); });
    await until(async () => (await count()) === 2, 'the layer to leave', 8000);
  });
});
