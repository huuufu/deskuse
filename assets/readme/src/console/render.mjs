// Makes the pictures of the console for the READMEs and the website, in both themes.
//
//   node <repo>/assets/readme/src/console/render.mjs [language ...]
//
// The page is the real one, from the real server; the example `console_stage` of winuse-mcp tells
// it a story in place of what happens on somebody's desktop. The application in the story is the
// one of the film (../live-demo/app.html). It needs what the film needs: the npm package
// playwright-core in the folder it is run from, Microsoft Edge or the browser that DEMO_BROWSER
// names, cargo, and ffmpeg with libwebp (FFMPEG names another one).

import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../../../..');
const { chromium } = createRequire(join(process.cwd(), 'package.json'))('playwright-core');
const ffmpeg = process.env.FFMPEG ?? 'ffmpeg';
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** What the story says in each language. The names of controls come from the application. */
const WORDS = {
  en: { typed: 'Overdue', pdf: 'PDF document', reason: 'Make room for the exports of this year' },
  'zh-CN': { typed: '逾期', pdf: 'PDF 文档', reason: '为今年的导出文件腾出空间' },
  ja: { typed: '期限超過', pdf: 'PDF 文書', reason: '今年の書き出しのために場所を空けます' },
};
const languages = process.argv.slice(2).length ? process.argv.slice(2) : Object.keys(WORDS);
const DESKTOP = { width: 1280, height: 800 };
const PAGE = { width: 1300, height: 812 };

/** Start the server with its story. `tell` adds a line to it, `ask` waits for the answer. */
async function stage(folder, language) {
  const free = createServer().listen(0, '127.0.0.1');
  await new Promise((done) => free.on('listening', done));
  const { port } = free.address();
  await new Promise((done) => free.close(done));
  const features = 'winuse-common/locale-zh-cn,winuse-common/locale-ja';
  const cargo = ['run', '-q', '-p', 'winuse-mcp', '--example', 'console_stage', '--features', features];
  const server = spawn('cargo', [...cargo, '--', folder, String(port), language], {
    cwd: repo,
    stdio: ['pipe', 'pipe', 'inherit'],
  });
  const lines = createInterface({ input: server.stdout })[Symbol.asyncIterator]();
  const answer = async () => (await lines.next()).value;
  const tell = (line) => server.stdin.write(`${JSON.stringify(line)}\n`);
  const key = await answer();
  if (!key) throw new Error('the stage did not start');
  return {
    address: `http://127.0.0.1:${port}/ui`,
    key,
    tell,
    ask: async (line) => {
      tell(line);
      return Number(await answer());
    },
    close: () => server.kill(),
  };
}

/** The actions before the one that is shown, with the pictures the AI got. */
async function past(server, pictures, words) {
  const did = async (action, target, elapsed_ms, ago_sec, more = {}) => {
    const id = await server.ask({ do: 'begin', action, target, batch: more.batch });
    server.tell({ do: 'log', ago_sec, entry: { id, action, target, elapsed_ms, ...more } });
  };
  const seen = (id, name, ago_sec) => {
    const file = join(pictures, `${name}.jpg`);
    server.tell({ do: 'frame', id, file, size: [DESKTOP.width, DESKTOP.height], ago_sec });
    return id;
  };
  await did('list_windows', undefined, 5.2, 48, { summary: 'listed 5 windows' });
  await did('observe', undefined, 41, 46, {
    summary: 'captured 1280x800 (44 elements)',
    observation_id: seen('first', 'start', 46),
    phases: [{ name: 'screenshot', ms: 14 }],
  });
  await did('fs_read', 'C:\\Users\\sam\\Documents\\Ledger\\customers.csv', 2.1, 31);
  await did('shell_start', 'python report.py --month 3', 940, 27, { risk_level: 'L2_MEDIUM' });
  const batch = await server.ask({ do: 'begin', action: 'batch' });
  const parts = (find, settle) => [{ name: 'find', ms: find }, { name: 'settle', ms: settle }];
  await did('click', words.search, 118, 9, { batch, phases: parts(31, 64) });
  await did('type', words.search, 74, 9, {
    batch,
    summary: `typed ${words.typed.length} chars`,
    phases: parts(12, 40),
  });
  await did('click', words.export, 126, 8, { batch, phases: parts(28, 70) });
  const observation_id = seen('second', 'typed', 8);
  const entry = { id: batch, action: 'batch', elapsed_ms: 352, observation_id };
  server.tell({ do: 'log', ago_sec: 8, entry: { ...entry, summary: 'batch executed 3 steps' } });
  seen('third', 'menu', 1);
}

/** A picture of `page`, or of a part of it, on a card with round corners. */
async function picture(browser, shot, width, file) {
  const page = await browser.newPage({ deviceScaleFactor: 2 });
  await page.setContent(`<style>body{margin:0;padding:1px}img{display:block;width:${width}px;border-radius:12px;
    box-shadow:0 0 0 1px #7f8ea34d}</style><img src="data:image/png;base64,${shot.toString('base64')}">`);
  const card = await page.screenshot({
    omitBackground: true,
    clip: { x: 0, y: 0, width: width + 2, height: 2 + (await page.locator('img').evaluate((i) => i.height)) },
  });
  await page.close();
  mkdirSync(dirname(file), { recursive: true });
  const webp = ['-v', 'error', '-y', '-f', 'png_pipe', '-i', '-', '-c:v', 'libwebp', '-pix_fmt', 'yuva420p'];
  const made = spawnSync(ffmpeg, [...webp, '-q:v', '90', '-compression_level', '6', file], { input: card });
  if (made.status !== 0) throw new Error(`${file}: ${made.stderr}`);
  console.log(file);
}

const browser = await chromium.launch(
  process.env.DEMO_BROWSER ? { executablePath: process.env.DEMO_BROWSER } : { channel: 'msedge' },
);
const work = mkdtempSync(join(tmpdir(), 'deskuse-console-'));
try {
  for (const language of languages) {
    const pictures = join(work, language);
    mkdirSync(pictures);
    const app = await browser.newPage({ viewport: DESKTOP });
    await app.goto(pathToFileURL(join(here, '../live-demo/app.html')).href);
    await app.evaluate((to) => speak(to), language);
    const { typed } = WORDS[language];
    const states = { start: {}, typed: { text: typed }, menu: { text: typed, menu: 1 } };
    for (const [name, state] of Object.entries(states)) {
      await app.evaluate((to) => show(to), state);
      await app.screenshot({ path: join(pictures, `${name}.jpg`), type: 'jpeg', quality: 86 });
    }
    const words = {
      ...WORDS[language],
      ...(await app.evaluate(() => ({ search: say('Search invoices'), export: say('Export') }))),
    };
    const place = (await app.evaluate(() => places())).find((line) => line.startsWith('pdf '));
    const [left, top, right, bottom] = place.split(' ').slice(1).map(Number).map(Math.round);
    await app.close();

    const suffix = language === 'en' ? '' : `-${language}`;
    for (const theme of ['light', 'dark']) {
      const server = await stage(join(work, `${language}-${theme}`), language);
      const context = await browser.newContext({
        viewport: PAGE,
        deviceScaleFactor: 2,
        colorScheme: theme,
        locale: language,
        // The clock in the pictures is not that of whoever makes them.
        timezoneId: 'UTC',
      });
      const page = await context.newPage();
      await page.addInitScript((key) => sessionStorage.setItem('winuse_console_token', key), server.key);
      server.tell({ do: 'address', url: 'https://my-pc.example.ts.net' });
      await page.goto(`${server.address}#/connect`);
      await sleep(900);
      const dark = theme === 'dark' ? '-dark' : '';
      const docs = join(repo, 'website/src/assets/docs');
      const [ready, connect] = [`start/console-ready${suffix}${dark}`, `clients/console-connect${suffix}${dark}`];
      await picture(browser, await page.screenshot(), 830, join(docs, `${ready}.webp`));
      await picture(browser, await page.locator('.connect-side').screenshot(), 400, join(docs, `${connect}.webp`));

      await past(server, pictures, words);
      await page.goto(`${server.address}#/live`);
      await page.reload();
      await sleep(700);
      await server.ask({ do: 'begin', action: 'click', target: words.pdf });
      const point = [Math.round((left + right) / 2), Math.round((top + bottom) / 2)];
      const target = { left, top, right, bottom };
      server.tell({ do: 'cue', cue: { cue: 'aim', action: 'click', point, target, name: words.pdf } });
      await sleep(900);
      const name = (what) => join(repo, 'assets/readme', `${what}-${theme}${suffix}.webp`);
      await picture(browser, await page.screenshot(), 830, name('console'));

      const [tool, rule] = ['shell_start', 'high_risk_shell_command'];
      const command = { tool, rule, summary: 'run: Remove-Item .\\exports\\2025 -Recurse' };
      const folder = 'C:\\Users\\sam\\Documents\\Ledger';
      const grant = 'shell:remove-item';
      server.tell({ do: 'ask', ...command, program: 'powershell.exe', folder, grant, reason: words.reason });
      await page.evaluate(() => (location.hash = '#/approvals'));
      await sleep(1500);
      await picture(browser, await page.screenshot(), 830, name('console-approval'));
      await context.close();
      server.close();
    }
  }
} finally {
  await browser.close();
  // The server may still hold a file for a moment.
  await sleep(500);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
