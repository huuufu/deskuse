// A screenshot shows the page as it is now, at the size DeskUse returns, whether or not Chrome
// draws the tab.
import assert from 'node:assert/strict';
import { after, before, describe, test } from 'node:test';

import { needsBrowser, sleep, start } from './harness.mjs';

const page = (frame) => `<title>Colours</title><style>body { margin: 0; height: 4000px }
  div, iframe { position: fixed; border: 0 } #top { left: 0; top: 0; width: 400px; height: 200px; background: rgb(200, 0, 0) }</style>
  <div id="top" onclick="this.style.background = 'rgb(0, 0, 200)'"></div>
  <div style="left:100px;top:300px"><input type="password" value="x" style="width:200px;height:40px;border:0;margin:0;padding:0"></div>
  <p style="position:absolute;top:2000px;left:0;margin:0;width:100%;height:600px;background:rgb(0,150,0)"></p>${frame}`;

describe('screenshots', needsBrowser, () => {
  let browser;

  before(async () => {
    browser = await start((other) => ({
      '/': page(''),
      '/framed': page(`<iframe src="${other}/" style="left:600px;top:100px;width:300px;height:200px"></iframe>`),
      '/login': page(`<iframe src="${other}/login" style="left:600px;top:100px;width:300px;height:200px"></iframe>`),
    }), {
      deviceScaleFactor: 2,
      framePages: { '/login': '<input type="password" value="x" style="position:absolute;left:20px;top:180px;width:200px;height:40px;border:0;padding:0">', '/': '<body style="background:rgb(250,250,0)"><script>onclick = () => { document.body.style.background = "rgb(0, 200, 200)"; }</script>' },
    });
  });
  after(() => browser?.close());

  // The size of the picture and its colours at some CSS points.
  const shoot = (tab, points, params = {}) => browser.inWorker(async (request, at) => {
    const started = performance.now();
    const shot = await handle('screenshot', request);
    const ms = performance.now() - started;
    const picture = await createImageBitmap(await (await fetch(`data:${shot.mime_type};base64,${shot.data}`)).blob());
    const canvas = new OffscreenCanvas(picture.width, picture.height).getContext('2d');
    canvas.drawImage(picture, 0, 0);
    const ratio = picture.width / shot.css_width;
    const colours = at.map(([x, y]) => {
      const [r, g, b] = canvas.getImageData(Math.round(x * ratio), Math.round(y * ratio), 1, 1).data;
      return [r, g, b].map((v) => Math.round(v / 50) * 50).join();
    });
    return { colours, width: picture.width, css: shot.css_width, height: picture.height, cssHeight: shot.css_height, rects: shot.password_rects, ms };
  }, { tab_id: tab, expect_origin: browser.origin, max_width: 1600, ...params }, points);
  const click = (tab, x, y, frames = []) => browser.call('click', { tab_id: tab, expect_origin: browser.origin, x, y, expect_frames: { frames } });

  test('a tab nobody sees is captured at the size that is returned', async () => {
    const tab = await browser.open('/');
    const shot = await shoot(tab, [[50, 50], [600, 500]]);
    assert.deepEqual([shot.width, shot.height], [shot.css, shot.cssHeight]);
    assert.deepEqual(shot.colours, ['200,0,0', '250,250,250']);
    assert.deepEqual(shot.rects, [[100, 300, 200, 40]]);
    const small = await shoot(tab, [[50, 50]], { max_width: 400 });
    assert.equal(small.width, 400);
    assert.deepEqual(small.colours, ['200,0,0']);
    // A DeskUse that does not say what it needs gets every pixel, as before.
    assert.equal((await shoot(tab, [], { max_width: undefined })).width, 2 * shot.css);
  });

  test('the password fields inside a frame of another site are reported too, as far as they are in view', async () => {
    const tab = await browser.open('/login');
    const { rects } = await shoot(tab, []);
    assert.deepEqual(rects, [[100, 300, 200, 40], [620, 280, 200, 20]]);
  });

  test('scrolled down, it is the part in view', async () => {
    const tab = await browser.open('/');
    await browser.inPage(tab, () => scrollTo(0, 1800));
    const shot = await shoot(tab, [[50, 50], [600, 100], [600, 300]]);
    assert.equal(shot.width, shot.css);
    assert.deepEqual(shot.colours, ['200,0,0', '250,250,250', '0,150,0']);
  });

  test('a tab in front is not scaled: the person would see it shrink', async () => {
    const tab = await browser.open('/', { front: true });
    const shot = await shoot(tab, [[50, 50]]);
    assert.equal(shot.width, 2 * shot.css);
    assert.deepEqual(shot.colours, ['200,0,0']);
  });

  test('what the last input changed is in the picture, in frames of other sites too', async () => {
    for (const front of [true, false]) {
      const tab = await browser.open('/framed', { front });
      const frames = [`${browser.other}/`];
      assert.deepEqual((await shoot(tab, [[50, 50], [700, 200]])).colours, ['200,0,0', '250,250,0']);
      await click(tab, 50, 50);
      assert.deepEqual((await shoot(tab, [[50, 50], [700, 200]])).colours, ['0,0,200', '250,250,0']);
      await click(tab, 700, 200, frames);
      assert.deepEqual((await shoot(tab, [[50, 50], [700, 200]])).colours, ['0,0,200', '0,200,200'], `front: ${front}`);
    }
  });

  test('a tab that Chrome does not begin to draw gets a capture of another size', async () => {
    const tab = await browser.open('/framed');
    // Chrome gets stuck like this only now and then, so stand in for it: the first capture is
    // answered once one of another size has been asked for.
    await browser.inWorker(() => {
      const real = globalThis.cdp;
      let release;
      const free = new Promise((resolve) => { release = resolve; });
      globalThis.captures = [];
      globalThis.cdp = async (tabId, method, params) => {
        if (method !== 'Page.captureScreenshot') return real(tabId, method, params);
        globalThis.captures.push(params.clip ? params.clip.height : 'all');
        if (params.clip) release();
        else await free;
        return real(tabId, method, params);
      };
      globalThis.restore = () => { globalThis.cdp = real; };
    });
    let shot;
    try {
      shot = await shoot(tab, [[50, 50], [700, 200]]);
    } finally {
      await browser.inWorker(() => globalThis.restore());
    }
    // The picture that is returned is a whole one, taken after that.
    const [first, ...others] = await browser.inWorker(() => globalThis.captures);
    assert.deepEqual([first, others.pop()], ['all', 'all']);
    assert.deepEqual([...new Set(others)], [shot.cssHeight - 1]);
    assert.deepEqual([shot.width, shot.height], [2 * shot.css, 2 * shot.cssHeight]);
    assert.deepEqual(shot.colours, ['200,0,0', '250,250,0']);
    assert.ok(shot.ms < 5000, `${Math.round(shot.ms)} ms`);
  });

  test('a tab behind that draws once a second does not keep the picture waiting', async () => {
    const tab = await browser.open('/');
    const times = [];
    for (let i = 0; i < 3; i++) {
      // A few seconds after an input the tab drops to that rate.
      await click(tab, 600, 500);
      await sleep(4500);
      times.push((await shoot(tab, [])).ms);
    }
    // 1 to 3 seconds without waking the tab.
    assert.ok(Math.min(...times) < 900, `${times.map(Math.round)} ms`);
  });
});
