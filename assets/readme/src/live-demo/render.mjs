// Makes the film at the top of the README and on the landing page of the website.
//
//   node <repo>/assets/readme/src/live-demo/render.mjs [language ...]
//
// It takes pictures of app.html with a browser, lets the example `live_demo` of winuse-win32 draw
// the overlay over them, frame by frame, and encodes the frames. It needs the npm package
// playwright-core, installed in the folder it is run from, Microsoft Edge or the browser that
// DEMO_BROWSER names, cargo, and ffmpeg with libwebp and libx264 (FFMPEG names another one).

import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../../../..');
const { chromium } = createRequire(join(process.cwd(), 'package.json'))('playwright-core');

const SCALE = 1.3;
const SIZE = { width: 1280, height: 800 };
const LOCALES = 'winuse-common/locale-ja,winuse-common/locale-zh-cn';
const TYPED = { en: 'Overdue', 'zh-CN': '逾期', ja: '期限超過' };
const languages = process.argv.slice(2).length ? process.argv.slice(2) : Object.keys(TYPED);
const ffmpeg = process.env.FFMPEG ?? 'ffmpeg';

/** Every state of the application that the film shows, by the name the example asks for. */
function states(language) {
  const text = TYPED[language];
  const all = {
    start: {},
    focus: { focus: true },
    typed: { text },
    down: { text, down: true },
    menu: { text, menu: 0 },
    menu2: { text, menu: 1 },
    toast: { text, done: true },
    selected: { text, done: true, row: 1 },
  };
  [...text].forEach((_, n) => (all[`type${n + 1}`] = { text: text.slice(0, n + 1), focus: true }));
  return all;
}

/** Run programs side by side, the output of the first as the input of all others. */
function run(first, others) {
  const start = ([program, ...args], stdio) => spawn(program, args, { stdio, cwd: repo });
  const source = start(first, ['ignore', 'pipe', 'inherit']);
  const readers = others.map((command) => start(command, ['pipe', 'inherit', 'inherit']));
  // A frame goes to the next program when all of them have taken the last one.
  for (const reader of readers) source.stdout.pipe(reader.stdin);
  const ended = (child, name) =>
    new Promise((done, fail) => {
      child.on('error', fail);
      child.on('exit', (code) => (code === 0 ? done() : fail(new Error(`${name} ended with ${code}`))));
    });
  return Promise.all([ended(source, first[0]), ...readers.map((reader, n) => ended(reader, others[n][0]))]);
}

const browser = await chromium.launch(
  process.env.DEMO_BROWSER ? { executablePath: process.env.DEMO_BROWSER } : { channel: 'msedge' },
);
const work = mkdtempSync(join(tmpdir(), 'deskuse-demo-'));
try {
  for (const language of languages) {
    const pictures = join(work, language);
    mkdirSync(pictures);
    const page = await browser.newPage({ viewport: SIZE, deviceScaleFactor: SCALE });
    await page.goto(pathToFileURL(join(here, 'app.html')).href);
    await page.evaluate((to) => speak(to), language);
    const places = await page.evaluate(() => places());
    writeFileSync(join(pictures, 'places.txt'), [SCALE, ...places, ''].join('\n'));
    for (const [name, state] of Object.entries(states(language))) {
      await page.evaluate((to) => show(to), state);
      await page.screenshot({ path: join(pictures, `${name}.png`) });
    }
    await page.close();

    const film = [ffmpeg, '-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgb24'];
    film.push('-s', `${SIZE.width * SCALE}x${SIZE.height * SCALE}`, '-r', '30', '-i', '-');
    const suffix = language === 'en' ? '' : `-${language}`;
    const picture = join(repo, 'assets/readme', `demo${suffix}.webp`);
    const video = join(repo, 'website/public/media', `demo${suffix}.mp4`);
    await run(
      ['cargo', 'run', '-q', '-p', 'winuse-win32', '--features', LOCALES, '--release', '--example', 'live_demo', '--', pictures, language],
      [
        [...film, '-vf', 'scale=1280:800:flags=lanczos', '-c:v', 'libwebp_anim', '-lossless', '0', '-q:v', '72', '-compression_level', '5', '-loop', '0', picture],
        [...film, '-c:v', 'libx264', '-crf', '21', '-preset', 'slow', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', video],
        // A still for the video: the menu is open and the pointer is on its way.
        [...film, '-vf', "select='eq(n,109)'", '-fps_mode', 'vfr', '-update', '1', join(repo, 'website/public/media', `demo-poster${suffix}.webp`)],
      ],
    );
    console.log(`${language}: ${picture}, ${video}`);
  }
} finally {
  await browser.close();
  rmSync(work, { recursive: true });
}
