// Builds the README illustrations from the editable sources in this folder.
//
//   src/<name>.svg  ->  ../<name>-dark.svg, ../<name>-light.svg   (text outlined, colours inlined, no CSS)
//                   ->  ../<name>-dark.png, ../<name>-light.png   (2x, rendered from the outlined SVG)
//
// The packages are resolved from the CURRENT WORKING DIRECTORY, so nothing is installed into the
// repository. See ../README.md for the exact commands.
//
//   node <repo>/assets/readme/src/render.mjs [name ...] [--out <dir>]
//
// Source format (kept deliberately small so this script can stay a few regular expressions):
//   * One <style> block. Plain rules (.name{...}) are the dark theme; rules inside
//     @media (prefers-color-scheme: light) { ... } override them for the light theme.
//     Only single-class selectors are understood.
//   * Every word sits in <g id="words">. A <text> element holds plain characters only (no <tspan>) and
//     takes font-size, font-weight (400/500/600/700), text-anchor, letter-spacing and font-family from
//     itself or from an enclosing <g>. A font-family that contains "Mono" selects the monospace face.
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';

const require = createRequire(pathToFileURL(path.join(process.cwd(), 'noop.js')));
const need = name => {
  try {
    return require(name);
  } catch (err) {
    console.error(`Cannot load "${name}" from ${process.cwd()}.\nRun this script from a folder where the packages listed in assets/readme/README.md are installed.\n(${err.message})`);
    process.exit(1);
  }
};
const fontkit = need('fontkit');
const { Resvg } = need('@resvg/resvg-js');
const sharp = need('sharp');

const here = path.dirname(fileURLToPath(import.meta.url));
const argv = process.argv.slice(2);
const outFlag = argv.indexOf('--out');
const outDir = outFlag >= 0 ? path.resolve(argv[outFlag + 1]) : path.resolve(here, '..');
const names = argv.filter((a, i) => !a.startsWith('--') && (outFlag < 0 || i !== outFlag + 1));
const sources = names.length ? names : fs.readdirSync(here).filter(f => f.endsWith('.svg')).map(f => f.slice(0, -4));
const SCALE = 2;
const MAX_BYTES = 300 * 1024;

// ---- fonts (both under the SIL Open Font License 1.1) -------------------------------------------
const pkgDir = name => path.dirname(require.resolve(`${name}/package.json`));
const fontFile = {
  sans: w => path.join(pkgDir('inter-ui'), 'web', `Inter-${{ 400: 'Regular', 500: 'Medium', 600: 'SemiBold', 700: 'Bold' }[w]}.woff2`),
  mono: w => path.join(pkgDir('@fontsource/cascadia-mono'), 'files', `cascadia-mono-latin-${w}-normal.woff`),
};
const fonts = new Map();
function font(family, weight) {
  const key = `${family}-${weight}`;
  if (!fonts.has(key)) {
    const file = fontFile[family](weight);
    if (!fs.existsSync(file)) throw new Error(`No font file for ${family} ${weight}: ${file}`);
    fonts.set(key, fontkit.openSync(file));
  }
  return fonts.get(key);
}

const unescapeXml = s => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&#(\d+);/g, (_, d) => String.fromCodePoint(+d)).replace(/&amp;/g, '&');
const attrsOf = s => Object.fromEntries([...s.matchAll(/([\w:-]+)\s*=\s*"([^"]*)"/g)].map(m => [m[1], m[2]]));

/** One line of text -> SVG path data, baseline at (x, y). Fails on any glyph the font does not have. */
function outline(str, { x, y, size, weight, family, anchor, spacing }) {
  const f = font(family, weight);
  const run = f.layout(str);
  const k = size / f.unitsPerEm;
  const missing = run.glyphs.filter(g => g.id === 0);
  if (missing.length) throw new Error(`Font ${family} ${weight} has no glyph for a character in "${str}"`);
  const total = run.positions.reduce((a, p) => a + p.xAdvance * k, 0) + spacing * Math.max(0, run.glyphs.length - 1);
  let pen = anchor === 'middle' ? x - total / 2 : anchor === 'end' ? x - total : x;
  // Points are rounded to 1/100 px as absolute positions and written as relative commands (differences of
  // the rounded positions, so nothing accumulates). Relative numbers are short: the files are about half the size.
  const num = n => { const s = String(Math.round(n) / 100); return s.replace(/^(-?)0\./, '$1.'); };
  const join = list => list.map(num).reduce((a, s) => a + (a && !s.startsWith('-') ? ' ' : '') + s, '');
  let d = '';
  let cx = 0, cy = 0, sx = 0, sy = 0;
  run.glyphs.forEach((g, i) => {
    const p = run.positions[i];
    const ox = pen + p.xOffset * k;
    const oy = y - p.yOffset * k;
    for (const c of g.path.commands) {
      if (c.command === 'closePath') { d += 'z'; cx = sx; cy = sy; continue; }
      const abs = c.args.map((v, j) => Math.round((j % 2 === 0 ? ox + v * k : oy - v * k) * 100));
      const ex = abs[abs.length - 2], ey = abs[abs.length - 1];
      if (c.command === 'moveTo') { d += 'M' + join(abs); sx = ex; sy = ey; }
      else d += { lineTo: 'l', quadraticCurveTo: 'q', bezierCurveTo: 'c' }[c.command] + join(abs.map((v, j) => v - (j % 2 === 0 ? cx : cy)));
      cx = ex; cy = ey;
    }
    pen += p.xAdvance * k + spacing;
  });
  return d;
}

/** Split the <style> block into the two themes: { dark: {class: {prop: value}}, light: {...} }. */
function readThemes(css) {
  const parse = block => {
    const out = {};
    for (const m of block.matchAll(/\.([\w-]+)\s*\{([^}]*)\}/g)) {
      out[m[1]] = { ...(out[m[1]] || {}), ...Object.fromEntries(m[2].split(';').map(s => s.trim()).filter(Boolean).map(s => s.split(':').map(t => t.trim()))) };
    }
    return out;
  };
  css = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const media = css.match(/@media[^{]*prefers-color-scheme:\s*light[^{]*\{((?:[^{}]*\{[^}]*\})*)\s*\}/);
  const dark = parse(media ? css.replace(media[0], '') : css);
  const lightOver = media ? parse(media[1]) : {};
  const light = {};
  for (const k of new Set([...Object.keys(dark), ...Object.keys(lightOver)])) light[k] = { ...(dark[k] || {}), ...(lightOver[k] || {}) };
  return { dark, light };
}

function build(src, theme, name) {
  const styleMatch = src.match(/<style[^>]*>([\s\S]*?)<\/style>\s*/);
  const classes = styleMatch ? readThemes(styleMatch[1])[theme] : {};
  let svg = styleMatch ? src.replace(styleMatch[0], '') : src;
  svg = svg.replace(/<!--[\s\S]*?-->\s*/g, '');

  // 1. Text -> paths. Walk the tags so font attributes can be inherited from enclosing groups.
  const fontProps = ['font-family', 'font-size', 'font-weight', 'text-anchor', 'letter-spacing'];
  const stack = [];
  let out = '';
  let last = 0;
  const tagRe = /<(\/?)([\w:-]+)((?:\s+[\w:-]+\s*=\s*"[^"]*")*)\s*(\/?)>/g;
  for (let m; (m = tagRe.exec(svg)); ) {
    const [whole, close, tag, attrText, selfClose] = m;
    if (close) { stack.pop(); continue; }
    const attrs = attrsOf(attrText);
    if (tag !== 'text') { if (!selfClose) stack.push(attrs); continue; }
    const end = svg.indexOf('</text>', tagRe.lastIndex);
    const content = svg.slice(tagRe.lastIndex, end);
    if (content.includes('<')) throw new Error(`${name}: <text> must hold plain characters only: ${content}`);
    const get = p => attrs[p] ?? [...stack].reverse().find(a => a[p] !== undefined)?.[p];
    const size = parseFloat(get('font-size'));
    if (!(size >= 14)) throw new Error(`${name}: text "${content}" is ${size}px; the minimum is 14px as shown`);
    const d = outline(unescapeXml(content), {
      x: parseFloat(attrs.x || 0), y: parseFloat(attrs.y || 0), size,
      weight: parseInt(get('font-weight') || '400', 10),
      family: /mono/i.test(get('font-family') || '') ? 'mono' : 'sans',
      anchor: get('text-anchor') || 'start',
      spacing: parseFloat(get('letter-spacing') || 0),
    });
    const keep = Object.entries(attrs).filter(([k]) => !fontProps.includes(k) && k !== 'x' && k !== 'y').map(([k, v]) => ` ${k}="${v}"`).join('');
    out += svg.slice(last, m.index) + `<path${keep} d="${d}"/>`;
    last = end + '</text>'.length;
    tagRe.lastIndex = last;
  }
  svg = out + svg.slice(last);
  svg = svg.replace(new RegExp(`\\s(?:${fontProps.join('|')})="[^"]*"`, 'g'), '');

  // 2. Classes -> literal presentation attributes (an attribute already on the element wins).
  svg = svg.replace(/<([\w:-]+)((?:\s+[\w:-]+\s*=\s*"[^"]*")*)\s*(\/?)>/g, (whole, tag, attrText, selfClose) => {
    const attrs = attrsOf(attrText);
    if (attrs.class === undefined) return whole;
    const add = {};
    for (const c of attrs.class.split(/\s+/).filter(Boolean)) {
      if (!classes[c]) throw new Error(`${name}: class "${c}" is not defined in <style>`);
      Object.assign(add, classes[c]);
    }
    delete attrs.class;
    const merged = { ...add, ...attrs };
    return `<${tag}${Object.entries(merged).map(([k, v]) => ` ${k}="${v}"`).join('')}${selfClose ? '/' : ''}>`;
  });

  // 3. Tidy and stamp.
  svg = svg.replace(/[ \t]+$/gm, '').replace(/\n{2,}/g, '\n');
  svg = svg.replace(/(<svg[^>]*>)/, `$1\n  <!-- Generated from src/${name}.svg by src/render.mjs (${theme} theme). Edit the source, not this file. Text is outlined: Inter and Cascadia Mono, SIL OFL 1.1. -->`);
  for (const bad of ['<text', '<image', '<script', '<style', 'href', 'class=', '@import', 'url(http']) {
    if (svg.includes(bad)) throw new Error(`${name}-${theme}: exported SVG still contains ${bad}`);
  }
  return svg;
}

async function toPng(svg) {
  const vb = svg.match(/viewBox="0 0 ([\d.]+) ([\d.]+)"/);
  const width = Math.round(parseFloat(vb[1]) * SCALE);
  const raw = new Resvg(svg, { fitTo: { mode: 'width', value: width }, font: { loadSystemFonts: false } }).render().asPng();
  // Lossless first; an adaptive 256-colour palette only if the file is still over the limit.
  let png = await sharp(raw).png({ compressionLevel: 9, effort: 10, adaptiveFiltering: true }).toBuffer();
  let mode = 'truecolour, lossless';
  if (png.length > MAX_BYTES) {
    png = await sharp(raw).png({ compressionLevel: 9, effort: 10, palette: true, colours: 256, dither: 0.6 }).toBuffer();
    mode = '256-colour palette';
  }
  const meta = await sharp(png).metadata();
  return { png, mode, meta };
}

fs.mkdirSync(outDir, { recursive: true });
for (const name of sources) {
  const src = fs.readFileSync(path.join(here, `${name}.svg`), 'utf8').replace(/\r\n/g, '\n');
  for (const theme of ['dark', 'light']) {
    const svg = build(src, theme, name);
    fs.writeFileSync(path.join(outDir, `${name}-${theme}.svg`), svg);
    const { png, mode, meta } = await toPng(svg);
    fs.writeFileSync(path.join(outDir, `${name}-${theme}.png`), png);
    const kb = (png.length / 1024).toFixed(0);
    console.log(`${name}-${theme}: svg ${(svg.length / 1024).toFixed(0)} KB, png ${meta.width}x${meta.height} ${kb} KB (${mode})${png.length > MAX_BYTES ? '  ** over 300 KB **' : ''}`);
  }
}
