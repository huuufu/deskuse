// DeskUse local console. Its files are inlined into console.html, in the order given there and
// in one <script>, so they share one scope: core.js first, main.js last.
//
// Texts: never hard-code a user-facing string. Call t(key) with a key defined in
// locales/en.json, and always write the key as one quoted literal: a test scans these files for
// quoted keys, fails on one that is not in the catalog and on a catalog key nothing uses.
// Security: the console key lives only in sessionStorage (origin-isolated, no cookies) and is
// sent in the X-WinUse-Console-Token header, never in an address. Everything from the server
// and every catalog text is untrusted for HTML purposes: data is written with textContent,
// attributes with setAttribute, and links only after safeHttpUrl(). innerHTML is used in one
// place, setRich(), and only for catalog text that I18N.rich() has escaped first (it lets bare
// <strong> and <code> through and nothing else).
// Keys: no key press approves a request, gives control back to the AI or loosens a rule, other
// than on a button the person has moved the focus to.
const I18N = window.WinUseI18n;
const t = I18N.t;

const $ = (id) => document.getElementById(id);
const root = document.documentElement;
const app = $('app');
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');

function setText(node, text) {
  const value = String(text == null ? '' : text);
  if (node.hasAttribute('data-i18n')) node.removeAttribute('data-i18n'); // this script owns the text now
  if (node.textContent !== value) node.textContent = value;
}
function setAttr(node, name, value) {
  if (node.getAttribute(name) !== value) node.setAttribute(name, value);
}
function show(node, on) {
  if (node.hidden === !!on) node.hidden = !on;
}
// Catalog text with <strong>/<code> (escaped by I18N.rich). The key stays on the element, so
// the language switcher renders it again.
function setRich(node, key) {
  if (node.getAttribute('data-i18n-html') === key) return;
  node.setAttribute('data-i18n-html', key);
  node.innerHTML = I18N.rich(t(key));
}
function icon(id, className) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', className || 'icon');
  svg.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  use.setAttribute('href', '#' + id);
  svg.appendChild(use);
  return svg;
}
function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = String(text);
  return node;
}
function button(className, text, onClick) {
  const node = el('button', className, text);
  node.type = 'button';
  if (onClick) node.addEventListener('click', onClick);
  return node;
}
function safeHttpUrl(u) {
  try {
    const parsed = new URL(String(u || ''));
    return (parsed.protocol === 'https:' || parsed.protocol === 'http:') ? parsed.href : '';
  } catch (_) { return ''; }
}

// What the visitor chose for this browser. Nothing secret goes in here.
function remember(key, value) {
  try { localStorage.setItem(key, value); } catch (_) {}
}
function recall(key) {
  try { return localStorage.getItem(key) || ''; } catch (_) { return ''; }
}

// Work that many events ask for is done once, before the next picture of the page.
const pendingWork = new Set();
let workFrame = 0;
function soon(work) {
  pendingWork.add(work);
  if (workFrame) return;
  workFrame = 1;
  const run = () => {
    workFrame = 0;
    const list = Array.from(pendingWork);
    pendingWork.clear();
    for (const fn of list) fn();
  };
  // A hidden tab draws no pictures, but its title still counts the waiting approvals.
  if (document.hidden) setTimeout(run, 250); else requestAnimationFrame(run);
}

// ---------------------------------------------------------------- one press, one effect
// What a press leads to is often there before the second half of a double click, and then
// something else is in that place: the button that undoes it, another view, what was under a
// dialog. For a moment a click there still belongs to the first one and does nothing. So does a
// second Enter on the same button, and a held Enter is one press. What holds the AI back is
// never held back itself.
const SETTLE_MS = 800;
const HOLDS_BACK = '#btnPause, #btnStop, [data-decision="deny"]';
const SAME_PLACE_PX = 24;
let press = { node: null, x: 0, y: 0, at: 0, until: 0 }; // the last click that did something
// An answer can come long after the click, and changes the page then. A view or a dialog that
// the click itself has opened or closed is there at once.
function settle(one, since) {
  one.until = Math.max(one.until, (since === undefined ? Date.now() : since) + SETTLE_MS);
}
document.addEventListener('click', (e) => {
  const node = e.target.closest('button') || e.target;
  // A click that comes from a key has no place.
  const again = e.detail ? Math.hypot(e.clientX - press.x, e.clientY - press.y) < SAME_PLACE_PX : node === press.node;
  // While the answer is awaited, too: the first press is the one that it settles.
  const waits = node.getAttribute('aria-busy') === 'true';
  if ((waits || (again && Date.now() < press.until)) && !node.matches(HOLDS_BACK)) {
    e.preventDefault();
    e.stopPropagation();
    return;
  }
  press = { node: node, x: e.clientX, y: e.clientY, at: Date.now(), until: 0 };
}, true);
document.addEventListener('keydown', (e) => {
  if (e.repeat && e.key === 'Enter' && e.target.closest('button, input')) e.preventDefault();
}, true);

// ---------------------------------------------------------------- numbers and times
// Locale-aware, without catalog keys.
const fmtCache = {};
function fmt(kind, make) {
  const key = I18N.lang() + '|' + kind;
  if (!fmtCache[key]) {
    try { fmtCache[key] = make(I18N.lang()); } catch (_) { fmtCache[key] = make('en'); }
  }
  return fmtCache[key];
}
// Chinese catalog text and the docs put a space between a number and its unit; Intl writes
// relative times and durations without one. Make both read alike. (These files stay free of
// Chinese text: they are compiled into every build, also those without the zh-CN catalog.)
function unitSpacing(text) {
  if (I18N.lang().toLowerCase().indexOf('zh') !== 0) return text;
  return String(text).replace(/(\d)(?=[\u4e00-\u9fff])/g, '$1 ');
}
function agoText(sec) {
  const s = Math.max(0, Math.round(Number(sec) || 0));
  if (s < 2) return fmt('now', (l) => new Intl.RelativeTimeFormat(l, { numeric: 'auto' })).format(0, 'second');
  const rtf = fmt('ago', (l) => new Intl.RelativeTimeFormat(l, { numeric: 'always', style: 'short' }));
  if (s < 60) return unitSpacing(rtf.format(-s, 'second'));
  if (s < 3600) return unitSpacing(rtf.format(-Math.floor(s / 60), 'minute'));
  if (s < 86400) return unitSpacing(rtf.format(-Math.floor(s / 3600), 'hour'));
  return unitSpacing(rtf.format(-Math.floor(s / 86400), 'day'));
}
function numberText(value, digits) {
  const d = digits || 0;
  return fmt('n' + d, (l) => new Intl.NumberFormat(l, { minimumFractionDigits: d, maximumFractionDigits: d })).format(Number(value) || 0);
}
const stepsText = (n) => Number(n) === 1 ? t('web.act.step_one') : t('web.act.steps', { n: numberText(n) });
// "0.4 ms", "128 ms", "2.4 s", "1:05"
function msText(ms) {
  const v = Math.max(0, Number(ms) || 0);
  if (v < 10) return numberText(v, 1) + ' ms';
  if (v < 1000) return numberText(Math.round(v)) + ' ms';
  if (v < 60000) return numberText(v / 1000, v < 10000 ? 2 : 1) + ' s';
  return mmss(v / 1000);
}
function clockText(iso) {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return '';
  return fmt('clock', (l) => new Intl.DateTimeFormat(l, { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false })).format(d);
}
function durationText(sec) {
  const s = Math.max(0, Math.floor(Number(sec) || 0));
  const unit = (u) => fmt('unit-' + u, (l) => new Intl.NumberFormat(l, { style: 'unit', unit: u, unitDisplay: 'short' }));
  const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
  if (d > 0) return unitSpacing(unit('day').format(d) + ' ' + unit('hour').format(h));
  if (h > 0) return unitSpacing(unit('hour').format(h) + ' ' + unit('minute').format(m));
  if (m > 0) return unitSpacing(unit('minute').format(m));
  return unitSpacing(unit('second').format(s));
}
function mmss(sec) {
  const s = Math.max(0, Math.floor(sec));
  return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0');
}

// ---------------------------------------------------------------- messages
let toastTimer = 0;
function toast(key, tone) {
  const box = $('toast');
  box.hidden = true;
  box.textContent = t(key);
  if (tone) box.setAttribute('data-tone', tone); else box.removeAttribute('data-tone');
  box.setAttribute('role', tone === 'error' ? 'alert' : 'status'); // failures interrupt, confirmations wait
  void box.offsetWidth; // starts the animation again when one message follows another
  box.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { box.hidden = true; }, tone === 'error' ? 6000 : 2600);
}
// Copy to the clipboard and say so on the button for a moment. The label keeps its data-i18n
// key, so the normal text comes back by itself (also after a language switch).
async function copyText(text, btn) {
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
  } catch (_) {
    toast('web.copy_failed', 'error');
    return;
  }
  const label = btn && btn.querySelector('span[data-i18n]');
  if (!label) { toast('web.copied'); return; }
  const use = btn.querySelector('use');
  label.textContent = t('web.copied');
  if (use) use.setAttribute('href', '#i-check');
  clearTimeout(btn.copyTimer);
  btn.copyTimer = setTimeout(() => {
    label.textContent = t(label.getAttribute('data-i18n'));
    if (use) use.setAttribute('href', '#i-copy');
  }, 1400);
}
// Ask before something that cannot be taken back or that gives the AI more room. The answer is
// used once: closing the dialog in any other way is a no.
function confirmFirst(title, text, okText, onYes) {
  const dlg = $('confirmDlg');
  setText($('confirmTitle'), title);
  setText($('confirmText'), text);
  setText($('confirmOk'), okText);
  dlg.returnValue = 'cancel';
  settle(press, press.at);
  dlg.onclose = () => {
    const yes = dlg.returnValue === 'ok';
    dlg.returnValue = 'cancel';
    dlg.onclose = null;
    if (yes) onYes();
  };
  dlg.showModal();
}
