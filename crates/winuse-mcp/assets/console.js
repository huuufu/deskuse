// DeskUse local console logic. Inlined into console.html after i18n.js.
//
// Texts: never hard-code a user-facing string here. Call t(key) with a key defined in
// locales/en.json, and always write the key as one quoted literal: a test scans this file for
// quoted keys, fails on one that is not in the catalog and on a catalog key nothing uses.
// Security: the console key lives only in sessionStorage (origin-isolated, no cookies) and is
// sent in the X-WinUse-Console-Token header. Everything from /api/local/status and every
// catalog text is untrusted for HTML purposes. Status data is written with textContent,
// attributes with setAttribute, and links only after safeHttpUrl(). innerHTML is used in one
// place, setRich(), and only for catalog text that I18N.rich() has escaped first (it lets
// bare <strong> and <code> through and nothing else); never for anything from the server's
// status.
// Polling: one status request every POLL_MS. Rendering updates existing nodes in place and
// touches the DOM only when a value changed, so focus, scroll position and layout are stable.
const I18N = window.WinUseI18n;
const t = I18N.t;

const TOKEN_KEY = 'winuse_console_token';
const TAB_KEY = 'winuse_guide_tab';
const POLL_MS = 1500;
const AI_HOLD_MS = 4000; // a tool call is short: keep "AI in control" this long after the last one
const READY_ANNOUNCE_MS = 10000;
const ACTIVE_CLIENT_SEC = 90;

const $ = (id) => document.getElementById(id);
const root = document.documentElement;
const app = $('app');

let lastStatus = null;
let lockErrKey = '';
let failCount = 0;
let offline = false;
let autostartEnabled = false;
let frameObjectUrl = '';
let frameSignature = '';
let aiHoldUntil = 0;
let shownState = 'loading';
let announcedState = '';
let readySince = 0;
let pollTimer = 0;
let toastTimer = 0;
const approvalNodes = new Map(); // ticket id -> { el, deadline, total }
// After a card appeared or went away, the remaining cards may sit where another control was a
// moment ago. For this long, a click or key press on an approving button is ignored, so the
// second half of a double click or a held Enter cannot approve a request nobody has read.
// Denying is never held back.
const APPROVE_SETTLE_MS = 800;
let approveGuardUntil = 0;
let approveGuardTimer = 0;
const logNodes = new Map(); // action key -> <li>

// ---------------------------------------------------------------- helpers
function getToken() {
  try { return sessionStorage.getItem(TOKEN_KEY) || ''; } catch (_) { return ''; }
}
function setToken(tok) {
  try {
    if (tok) sessionStorage.setItem(TOKEN_KEY, tok);
    else sessionStorage.removeItem(TOKEN_KEY);
  } catch (_) {}
}
function authHeaders(extra) {
  return Object.assign({ 'X-WinUse-Local': '1', 'X-WinUse-Console-Token': getToken() }, extra || {});
}
function safeHttpUrl(u) {
  try {
    const parsed = new URL(String(u || ''));
    return (parsed.protocol === 'https:' || parsed.protocol === 'http:') ? parsed.href : '';
  } catch (_) { return ''; }
}
function setText(el, text) {
  const value = String(text == null ? '' : text);
  if (el.hasAttribute('data-i18n')) el.removeAttribute('data-i18n'); // this script owns the text now
  if (el.textContent !== value) el.textContent = value;
}
function setAttr(el, name, value) {
  if (el.getAttribute(name) !== value) el.setAttribute(name, value);
}
function show(el, on) {
  if (el.hidden === !!on) el.hidden = !on;
}
// Catalog text with <strong>/<code> (escaped by I18N.rich). The key stays on the element, so
// the language switcher renders it again.
function setRich(el, key) {
  if (el.getAttribute('data-i18n-html') === key) return;
  el.setAttribute('data-i18n-html', key);
  el.innerHTML = I18N.rich(t(key));
}
function icon(id) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', 'icon');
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

// Locale-aware numbers, clock times and "n seconds ago" (no catalog keys needed).
const fmtCache = {};
function fmt(kind, make) {
  const key = I18N.lang() + '|' + kind;
  if (!fmtCache[key]) {
    try { fmtCache[key] = make(I18N.lang()); } catch (_) { fmtCache[key] = make('en'); }
  }
  return fmtCache[key];
}
// Chinese catalog text and the docs put a space between a number and its unit; Intl writes
// relative times and durations without one. Make both read alike. (This file stays free of
// Chinese text: it is compiled into every build, also those without the zh-CN catalog.)
function unitSpacing(text) {
  if (I18N.lang().toLowerCase().indexOf('zh') !== 0) return text;
  return String(text).replace(/(\d)(?=[\u4e00-\u9fff])/g, '$1 ');
}
function agoText(sec) {
  const s = Math.max(0, Math.round(Number(sec) || 0));
  if (s < 3) return fmt('now', (l) => new Intl.RelativeTimeFormat(l, { numeric: 'auto' })).format(0, 'second');
  const rtf = fmt('ago', (l) => new Intl.RelativeTimeFormat(l, { numeric: 'always', style: 'short' }));
  if (s < 60) return unitSpacing(rtf.format(-s, 'second'));
  if (s < 3600) return unitSpacing(rtf.format(-Math.floor(s / 60), 'minute'));
  if (s < 86400) return unitSpacing(rtf.format(-Math.floor(s / 3600), 'hour'));
  return unitSpacing(rtf.format(-Math.floor(s / 86400), 'day'));
}
function msText(ms) {
  const v = Number(ms) || 0;
  const digits = v < 10 ? 1 : 0;
  return fmt('ms' + digits, (l) => new Intl.NumberFormat(l, { maximumFractionDigits: digits })).format(v);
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

function toast(key, tone) {
  const box = $('toast');
  box.textContent = t(key);
  if (tone) box.setAttribute('data-tone', tone); else box.removeAttribute('data-tone');
  box.setAttribute('role', tone === 'error' ? 'alert' : 'status'); // failures interrupt, confirmations wait
  box.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { box.hidden = true; }, tone === 'error' ? 6000 : 2600);
}

// ---------------------------------------------------------------- lock screen
// errKey: optional catalog key of the message shown on the lock screen.
function showLock(errKey) {
  lockErrKey = errKey || '';
  root.classList.remove('has-session');
  app.inert = true;
  $('lockErr').textContent = lockErrKey ? t(lockErrKey) : '';
  // Nothing sensitive stays readable behind the lock screen.
  if (frameObjectUrl) { URL.revokeObjectURL(frameObjectUrl); frameObjectUrl = ''; frameSignature = ''; }
  $('frameImg').removeAttribute('src');
  show($('frameImg'), false);
  show($('frameEmpty'), true);
  show($('frameZoom'), false);
  renderPairCode('');
  for (const id of ['confirmDlg', 'frameDlg']) { if ($(id).open) $(id).close(); }
  if (document.activeElement === document.body || app.contains(document.activeElement)) {
    try { $('unlockToken').focus({ preventScroll: true }); } catch (_) {}
  }
}
function hideLock() {
  lockErrKey = '';
  root.classList.add('has-session');
  app.inert = false;
  $('lockErr').textContent = '';
}
async function unlockSubmit(ev) {
  ev.preventDefault();
  const inp = $('unlockToken');
  const tok = (inp.value || '').trim();
  if (!tok) return false;
  try {
    const r = await fetch('/ui/auth', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-WinUse-Local': '1' },
      body: JSON.stringify({ token: tok })
    });
    if (r.ok) {
      setToken(tok);
      inp.value = '';
      hideLock();
      refresh();
    } else {
      showLock('web.lock.err_bad_key');
    }
  } catch (_) {
    showLock('web.lock.err_unreachable');
  }
  return false;
}

// ---------------------------------------------------------------- server calls
// POST to a local control endpoint, then refresh. Returns true when the server accepted it.
async function post(u, body, busyBtn) {
  if (!getToken()) { showLock(); return false; }
  if (busyBtn) busyBtn.setAttribute('aria-busy', 'true');
  let ok = false;
  let reached = true;
  try {
    const r = await fetch(u, { method: 'POST', headers: authHeaders({ 'Content-Type': 'application/json' }), body: JSON.stringify(body) });
    if (r.status === 403) { setToken(''); showLock('web.lock.err_session_invalid'); return false; }
    ok = r.ok;
    if (ok) {
      // Endpoints answer 200 with { ok: false } when they could not do it (e.g. no tunnel manager).
      try { const data = await r.clone().json(); if (data && data.ok === false) ok = false; } catch (_) {}
    }
  } catch (_) {
    ok = false;
    reached = false;
  } finally {
    if (busyBtn) busyBtn.removeAttribute('aria-busy');
  }
  if (!ok) toast(reached ? 'web.toast.failed' : 'web.lock.err_unreachable', 'error');
  await refresh();
  return ok;
}
// Copy to the clipboard and say so on the button for a moment. The label keeps its data-i18n
// key, so the normal text comes back by itself (also after a language switch).
async function copyText(text, btn) {
  if (!text) return;
  const label = btn.querySelector('span');
  const use = btn.querySelector('use');
  try {
    await navigator.clipboard.writeText(text);
    label.textContent = t('web.copied');
    if (use) use.setAttribute('href', '#i-check');
    clearTimeout(btn.copyTimer);
    btn.copyTimer = setTimeout(() => {
      label.textContent = t(label.getAttribute('data-i18n'));
      if (use) use.setAttribute('href', '#i-copy');
    }, 1400);
  } catch (_) {
    toast('web.copy_failed', 'error');
  }
}
async function restartTunnel(btn) {
  if (await post('/api/local/tunnel/restart', {}, btn)) toast('web.toast.reconnect');
}
async function resolveApproval(id, decision, btn) {
  await post('/api/local/approvals/' + encodeURIComponent(id), { decision: decision }, btn);
}

// ---------------------------------------------------------------- control state
const STATE_VIEW = {
  loading: { title: 'web.state.loading.title', desc: 'web.state.loading.desc', icon: 'i-clock' },
  offline: { title: 'web.state.offline.title', desc: 'web.state.offline.desc', icon: 'i-offline' },
  ready: { title: 'web.state.ready.title', desc: 'web.state.ready.desc', icon: 'i-check' },
  ai: { title: 'web.state.ai.title', desc: 'web.state.ai.desc', icon: 'i-pointer' },
  takeover: { title: 'web.state.takeover.title', desc: 'web.state.takeover.desc', icon: 'i-user' },
  yielded: { title: 'web.state.yielded.title', desc: 'web.state.yielded.desc', icon: 'i-pause' },
  estop: { title: 'web.state.estop.title', desc: 'web.state.estop.desc', icon: 'i-stop' }
};
function newestAction(d) {
  const list = (d.runtime && d.runtime.recent_actions) || [];
  for (let i = list.length - 1; i >= 0; i--) {
    if (!String(list[i].tool || '').startsWith('oauth_')) return list[i];
  }
  return null;
}
function waitingApprovals(d) {
  return Array.isArray(d.pending_approvals) ? d.pending_approvals.length : 0;
}
// The engine reports "busy" only while one input call runs, which a poll can miss, and not at
// all while an action waits for approval (the wait comes before the input). So an action logged
// in the last few seconds, or an approval that is pending, also counts as "AI in control".
function controlState(d, now) {
  const s = String(d.runtime.state || '');
  if (s === 'emergency_stopped') return 'estop';
  if (s === 'human_takeover') return 'takeover';
  if (s === 'user_yielded') return 'yielded';
  const last = newestAction(d);
  const lastAt = last ? Date.parse(last.timestamp) : NaN;
  if (s === 'busy' || waitingApprovals(d) > 0 || (!isNaN(lastAt) && now - lastAt < AI_HOLD_MS)) aiHoldUntil = now + AI_HOLD_MS;
  return now < aiHoldUntil ? 'ai' : 'ready';
}
function renderControl(state, d) {
  const view = STATE_VIEW[state];
  const box = $('control');
  setAttr(box, 'data-state', state);
  setAttr($('ctlIcon'), 'href', '#' + view.icon);
  setText($('ctlTitle'), t(view.title));
  setText($('ctlDesc'), t(view.desc));

  let detail = '';
  if (d && state === 'ai' && waitingApprovals(d) > 0) {
    detail = t('web.control.waiting_approval');
  } else if (d && state === 'ai') {
    const last = newestAction(d);
    if (last) detail = t('web.control.last_action', { tool: String(last.tool || ''), ago: agoText((Date.now() - Date.parse(last.timestamp)) / 1000) });
  } else if (d && state === 'yielded' && d.runtime.user_yield_reason) {
    detail = t('web.control.reason', { reason: String(d.runtime.user_yield_reason) });
  }
  setText($('ctlDetail'), detail);
  show($('ctlDetail'), !!detail);

  // The emergency-stop hotkey is named only when the server says it is registered. Without
  // the guards (--no-guards), or when Windows refused the key, a sentence says so instead.
  // hotkey_registered is null until the guards have asked Windows; nothing is shown then,
  // nor while the status cannot be read.
  const guardsOn = !!d && d.guards_enabled === true;
  show($('hotkeyOn'), guardsOn && d.hotkey_registered === true);
  show($('hotkeyFailed'), guardsOn && d.hotkey_registered === false);
  show($('hotkeyOff'), !!d && d.guards_enabled === false);

  // Stop, pause and resume are never disabled: even when the status cannot be read, the
  // request itself may still get through, and a stop control must not refuse a click.
  const paused = state === 'takeover' || state === 'yielded' || state === 'estop';
  const focused = document.activeElement;
  show($('btnResume'), paused);
  show($('btnPause'), !paused);
  show($('btnStop'), state !== 'estop');
  // Keep keyboard focus on the control that replaced the one just used.
  if (focused && focused.hidden && (focused.id === 'btnPause' || focused.id === 'btnStop' || focused.id === 'btnResume')) {
    (paused ? $('btnResume') : $('btnPause')).focus({ preventScroll: true });
  }
  shownState = state;
}
// Screen readers hear a state once when it changes; "Ready" only after it has lasted a while,
// so a task made of many short actions is not announced as stop-and-go.
function announceState(state, now) {
  if (state === 'loading') return;
  if (state === 'ready') {
    if (!readySince) readySince = now;
    if (announcedState === 'ready' || announcedState === '') { announcedState = 'ready'; return; }
    if (now - readySince < READY_ANNOUNCE_MS && announcedState === 'ai') return;
  } else {
    readySince = 0;
  }
  if (state === announcedState) return;
  const first = announcedState === '';
  announcedState = state;
  if (first) return; // the page just loaded: the heading itself says it
  const view = STATE_VIEW[state];
  $('stateLive').textContent = t(view.title) + '. ' + t(view.desc);
}

// ---------------------------------------------------------------- reachability, setup, address
const PROVIDER_KEY = {
  none: 'web.provider.none',
  tsnet_embedded: 'web.provider.tsnet',
  tailscale_funnel: 'web.provider.tailscale',
  cloudflare_quick: 'web.provider.cloudflare_quick',
  cloudflare_named: 'web.provider.cloudflare_named'
};
const PHASE_KEY = {
  idle: 'web.phase.idle',
  starting: 'web.phase.starting',
  needs_login: 'web.phase.needs_login',
  needs_funnel_enable: 'web.phase.needs_funnel',
  issuing_cert: 'web.phase.issuing_cert',
  ready: 'web.phase.ready',
  error: 'web.phase.error'
};
const REACH_VIEW = {
  local: { title: 'web.reach.local.title', desc: 'web.reach.local.desc', icon: 'i-pc', tone: 'neutral', note: 'web.connect.note_local' },
  own: { title: 'web.reach.own.title', desc: 'web.reach.own.desc', icon: 'i-globe', tone: 'ok', note: 'web.connect.note_own' },
  starting: { title: 'web.reach.starting.title', desc: 'web.reach.starting.desc', icon: 'i-clock', tone: 'todo', note: 'web.connect.note_local' },
  setup: { title: 'web.reach.setup.title', desc: 'web.reach.setup.desc', icon: 'i-clock', tone: 'todo', note: 'web.connect.note_local' },
  public: { title: 'web.reach.public.title', desc: 'web.reach.public.desc', icon: 'i-globe', tone: 'ok', note: 'web.connect.note_public' },
  temporary: { title: 'web.reach.temporary.title', desc: 'web.reach.temporary.desc', icon: 'i-globe', tone: 'ok', note: 'web.connect.note_temporary' },
  error: { title: 'web.reach.error.title', desc: 'web.reach.error.desc', icon: 'i-alert', tone: 'error', note: 'web.connect.note_local' }
};
const SETUP_STEP = { needs_login: 1, needs_funnel_enable: 2, issuing_cert: 3 };

function reachKind(provider, phase, tun) {
  if (phase === 'ready') return provider === 'none' ? 'own' : (tun.permanent ? 'public' : 'temporary');
  if (phase === 'error') return 'error';
  if (SETUP_STEP[phase]) return 'setup';
  if (phase === 'idle' || provider === 'none') return 'local';
  return 'starting';
}
function renderReach(d) {
  const tun = d.runtime.tunnel || {};
  const provider = String(tun.provider || d.runtime.tunnel_provider || 'none');
  const phase = String(tun.phase || 'idle');
  const kind = reachKind(provider, phase, tun);
  const view = REACH_VIEW[kind];
  const step = SETUP_STEP[phase] || 0;
  const providerText = PROVIDER_KEY[provider] ? t(PROVIDER_KEY[provider]) : provider;
  const phaseText = PHASE_KEY[phase] ? t(PHASE_KEY[phase]) : phase;
  // Server status text: every compiled locale is in message_i18n; diagnostics only have `message`.
  const serverMsg = I18N.pick(tun.message_i18n, tun.message ? String(tun.message) : '');

  // auth.require_auth / auth.require_pairing_code can be switched off in config.json. Then the
  // usual "a client needs the pairing code" would be false, so the page says what is true.
  // (A server that does not send the two fields is treated as the default: both on.)
  const authOn = d.require_auth !== false;
  const pairOn = d.require_pairing_code !== false;
  const open = kind === 'public' && !(authOn && pairOn);
  show($('authOff'), !authOn);
  show($('pairOff'), authOn && !pairOn);
  show($('pairBox'), authOn && pairOn);
  // The connection steps follow the same two settings: no "type the pairing code" when
  // pairing codes are off, and no consent page when the server asks for no sign-in at all.
  setRich($('guideRemote2'), authOn ? 'web.guide.remote.step2' : 'web.guide.no_auth');
  setRich($('guideRemote3'), pairOn ? 'web.guide.remote.step3' : 'web.guide.remote.step3_no_code');
  show($('guideRemote3'), authOn);
  setRich($('guideGemini3'), !authOn ? 'web.guide.no_auth' : (pairOn ? 'web.guide.gemini.step3' : 'web.guide.gemini.step3_no_code'));

  setAttr($('tileReach'), 'data-tone', open ? 'error' : view.tone);
  setAttr($('reachIcon'), 'href', '#' + view.icon);
  setText($('reachTitle'), kind === 'setup' ? t('web.reach.setup.title', { n: step }) : t(view.title));
  setText($('reachDesc'), open ? t('web.reach.public.desc_open') : t(view.desc));
  setText($('reachProvider'), providerText);
  setText($('tunnelState'), providerText + ' · ' + phaseText);
  setText($('mcpNote'), open ? t('web.connect.note_public_open') : t(view.note));
  show($('needPublic'), !(kind === 'public' || kind === 'temporary' || kind === 'own'));

  // Guided setup: only while a tunnel is on its way. The four steps are the Tailscale flow.
  const box = $('setup');
  const inSetup = kind === 'setup' || kind === 'starting' || kind === 'error';
  show(box, inSetup);
  if (!inSetup) return;
  const tailscale = provider === 'tsnet_embedded' || provider === 'tailscale_funnel';
  setAttr(box, 'data-tone', kind === 'error' ? 'error' : 'info');
  // The steps describe the first-time Tailscale flow; a failed tunnel only needs the message.
  setText($('setupTitle'), t(kind === 'error' ? 'web.reach.error.title' : 'web.setup.title'));
  show($('setupSteps'), tailscale && kind !== 'error');
  show($('setupIntro'), tailscale && kind !== 'error');
  const items = $('setupSteps').children;
  for (let i = 0; i < items.length; i++) {
    const n = i + 1;
    const status = step === 0 ? 'todo' : (n < step ? 'done' : (n === step ? 'current' : 'todo'));
    setAttr(items[i], 'data-status', status);
    if (status === 'current') items[i].setAttribute('aria-current', 'step'); else items[i].removeAttribute('aria-current');
  }

  // One sentence per state. While starting and while the certificate is requested, the
  // server's own status line says it best (it names the helper and the domain); the catalog
  // text is the fallback. Sign-in and Funnel get the instruction and a button instead.
  let desc = serverMsg || t('web.setup.starting');
  let msg = '';
  let linkKey = '';
  if (phase === 'needs_login') { desc = t('web.setup.login'); linkKey = 'web.setup.login_btn'; }
  else if (phase === 'needs_funnel_enable') { desc = t('web.setup.funnel'); linkKey = 'web.setup.funnel_btn'; }
  else if (phase === 'issuing_cert') { desc = serverMsg || t('web.setup.cert'); }
  else if (kind === 'error') { desc = t('web.setup.error'); msg = serverMsg || t('web.setup.error_fallback'); }
  const url = linkKey ? safeHttpUrl(tun.action_url) : '';
  if (linkKey && !url) msg = t('web.setup.no_link');
  setText($('setupDesc'), desc);
  setText($('setupMsg'), msg);
  show($('setupMsg'), !!msg);
  const link = $('setupLink');
  if (url) { setAttr(link, 'href', url); setText($('setupLinkText'), t(linkKey)); } else { link.removeAttribute('href'); }
  show(link, !!url);
  show($('setupRetry'), kind === 'error');
}

function renderPairCode(code) {
  const box = $('pairCode');
  const clean = /^\d{6}$/.test(code) ? code : '';
  const a = clean ? clean.slice(0, 3) : '–––';
  const b = clean ? clean.slice(3) : '–––';
  setText(box.children[0], a);
  setText(box.children[1], b);
  if (clean) setAttr(box, 'aria-label', clean.split('').join(' ')); else box.removeAttribute('aria-label');
  $('copyCodeBtn').disabled = !clean;
}
function renderPairTtl() {
  const tag = $('pairTtl');
  const exp = lastStatus && lastStatus.pairing ? Date.parse(lastStatus.pairing.expires_at) : NaN;
  const left = isNaN(exp) ? -1 : (exp - Date.now()) / 1000;
  show(tag, left > 0 && !offline);
  if (left > 0) setText(tag, t('web.connect.pair_ttl', { time: mmss(left) }));
}

// ---------------------------------------------------------------- approvals
function holdApprovals() {
  approveGuardUntil = Date.now() + APPROVE_SETTLE_MS;
  setAttr($('approvals'), 'data-settling', 'true');
  clearTimeout(approveGuardTimer);
  approveGuardTimer = setTimeout(() => { setAttr($('approvals'), 'data-settling', 'false'); }, APPROVE_SETTLE_MS);
}
function buildApproval(a) {
  const node = $('tplApproval').content.firstElementChild.cloneNode(true);
  const id = String(a.ticket_id || '');
  node.querySelectorAll('button[data-decision]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const decision = btn.getAttribute('data-decision');
      if (decision !== 'deny' && Date.now() < approveGuardUntil) return; // see APPROVE_SETTLE_MS
      resolveApproval(id, decision, btn);
    });
  });
  I18N.apply(node); // the template was rendered in the server language; follow the switcher
  return node;
}
function renderApprovals(d) {
  const list = Array.isArray(d.pending_approvals) ? d.pending_approvals : [];
  const minutes = Math.max(1, Math.round((Number(d.session_grant_ttl_sec) || 600) / 60));
  const seen = new Set();
  const fresh = [];
  for (const a of list) {
    const id = String(a.ticket_id || '');
    seen.add(id);
    let entry = approvalNodes.get(id);
    if (!entry) {
      entry = { el: buildApproval(a), deadline: 0, total: 0 };
      approvalNodes.set(id, entry);
      $('approvalList').appendChild(entry.el);
      fresh.push(a);
    }
    const created = Date.parse(a.created_at);
    entry.total = Math.max(1, Number(a.timeout_sec) || 60);
    entry.deadline = (isNaN(created) ? Date.now() : created) + entry.total * 1000;
    const q = (sel) => entry.el.querySelector(sel);
    setText(q('.approval-summary'), String(a.summary || ''));
    setText(q('.a-tool'), String(a.tool_name || ''));
    setText(q('.a-program'), String(a.target_process || '–'));
    setText(q('.a-window'), String(a.target_window_title || ''));
    show(q('.a-window-row'), !!a.target_window_title);
    setText(q('.a-rule'), String(a.risk_rule || ''));
    setText(q('.a-reason'), String(a.reason || '–'));
    // "Allow similar" exists only for actions that can get a grant.
    setText(q('.a-session'), t('web.approval.approve_session', { min: minutes }));
    show(q('.a-session'), !!a.grant_scope_key);
  }
  let removed = false;
  let focusLost = false;
  for (const [id, entry] of approvalNodes) {
    if (seen.has(id)) continue;
    if (entry.el.contains(document.activeElement)) focusLost = true;
    entry.el.remove();
    approvalNodes.delete(id);
    removed = true;
  }
  if (removed || fresh.length) holdApprovals();
  if (focusLost) {
    // The answered card took the keyboard focus with it. It goes to the text of the next
    // request (a heading: Enter and Space do nothing there, and a screen reader reads it), or
    // to the page when none is left. It must never land on a button that approves something.
    const next = $('approvalList').querySelector('.approval-summary');
    (next || $('main')).focus({ preventScroll: true });
  }
  show($('approvals'), list.length > 0);
  setText($('approvals').querySelector('.approvals-note'), t('web.approval.session_note', { min: minutes }));
  if (fresh.length) {
    $('approvalLive').textContent = fresh.map((a) => t('web.approval.announce', { summary: String(a.summary || a.tool_name || '') })).join(' ');
  }
  renderTitle();
  tickApprovals();
}
function tickApprovals() {
  const now = Date.now();
  for (const entry of approvalNodes.values()) {
    const left = Math.max(0, Math.ceil((entry.deadline - now) / 1000));
    setText(entry.el.querySelector('.approval-left'), left > 0 ? t('web.approval.left', { sec: left }) : t('web.approval.expired'));
    entry.el.querySelector('.approval-bar span').style.width = Math.max(0, Math.min(100, ((entry.deadline - now) / (entry.total * 1000)) * 100)) + '%';
    setAttr(entry.el, 'data-expired', left > 0 ? 'false' : 'true');
    setAttr(entry.el, 'data-urgent', left > 0 && left <= 10 ? 'true' : 'false');
  }
}
// The tab title carries the number of waiting approvals. It still contains the protected title.
function renderTitle() {
  const base = t('title.console');
  const n = approvalNodes.size;
  const want = n > 0 ? '(' + n + ') ' + base : base;
  if (document.title !== want) document.title = want;
}

// ---------------------------------------------------------------- observation frame
async function refreshFrame(signatureHint) {
  try {
    const r = await fetch('/api/local/latest-frame?t=' + Date.now(), { headers: authHeaders() });
    if (!r.ok) return;
    const blob = await r.blob();
    const signature = signatureHint + '|' + blob.size;
    if (signature === frameSignature && frameObjectUrl) return; // same picture: leave the <img> alone
    const nextUrl = URL.createObjectURL(blob);
    const img = $('frameImg');
    const previous = frameObjectUrl;
    frameObjectUrl = nextUrl;
    frameSignature = signature;
    img.onload = () => { if (previous) URL.revokeObjectURL(previous); };
    img.src = nextUrl;
    show(img, true);
    show($('frameEmpty'), false);
    show($('frameZoom'), true);
    if ($('frameDlg').open) $('frameBig').src = nextUrl;
  } catch (_) {}
}

// ---------------------------------------------------------------- activity log
const RISK_KEY = {
  L0_READ_ONLY: 'web.risk.l0',
  L1_LOW: 'web.risk.l1',
  L2_MEDIUM: 'web.risk.l2',
  L3_HIGH_APPROVAL: 'web.risk.l3',
  L4_DENY: 'web.risk.l4'
};
function buildLogRow(a) {
  const ok = a.status === 'ok';
  const li = el('li');
  li.setAttribute('data-status', ok ? 'ok' : 'error');
  const ico = el('span', 'log-ico');
  ico.appendChild(icon(ok ? 'i-check' : 'i-x'));
  ico.appendChild(el('span', 'sr-only', t(ok ? 'web.log.ok' : 'web.log.error')));
  const body = el('div', 'log-body');
  body.appendChild(el('span', 'log-tool mono', String(a.tool || '')));
  body.appendChild(document.createTextNode(' '));
  body.appendChild(el('span', 'log-sum', String(a.summary || '')));
  const sub = el('div', 'log-sub');
  const time = el('time', '', clockText(a.timestamp));
  time.setAttribute('datetime', String(a.timestamp || ''));
  sub.appendChild(time);
  if (a.risk_level && RISK_KEY[a.risk_level]) {
    sub.appendChild(el('span', 'tag' + (a.risk_level === 'L4_DENY' ? ' tag--danger' : (a.risk_level === 'L3_HIGH_APPROVAL' ? ' tag--warn' : '')), t(RISK_KEY[a.risk_level])));
  }
  if (!ok && a.detail) sub.appendChild(el('span', 'tag tag--danger mono', String(a.detail).slice(0, 80)));
  body.appendChild(sub);
  li.appendChild(ico);
  li.appendChild(body);
  li.appendChild(el('span', 'log-ms', t('web.log.ms', { ms: msText(a.elapsed_ms) })));
  return li;
}
// Newest first. Rows are keyed, so a poll only inserts the new ones at the top.
function renderLog(d, rebuild) {
  const list = (d.runtime.recent_actions || []).slice().reverse();
  const ol = $('logList');
  if (rebuild) { ol.replaceChildren(); logNodes.clear(); }
  const seen = new Set();
  const repeats = new Map();
  let anchor = ol.firstChild;
  for (const a of list) {
    const base = String(a.timestamp) + '|' + String(a.tool) + '|' + String(a.elapsed_ms);
    const nth = repeats.get(base) || 0;
    repeats.set(base, nth + 1);
    const key = base + '#' + nth;
    seen.add(key);
    let row = logNodes.get(key);
    if (!row) {
      row = buildLogRow(a);
      logNodes.set(key, row);
      ol.insertBefore(row, anchor);
    } else {
      anchor = row.nextSibling;
    }
  }
  for (const [key, row] of logNodes) {
    if (!seen.has(key)) { row.remove(); logNodes.delete(key); }
  }
  show($('logEmpty'), list.length === 0);
  show(ol, list.length > 0);
  setText($('actCnt'), fmt('int', (l) => new Intl.NumberFormat(l)).format(Number(d.runtime.total_actions) || 0));
}

// ---------------------------------------------------------------- settings
function renderAutostart(d) {
  const a = d.autostart || {};
  autostartEnabled = !!a.enabled;
  let key = 'web.autostart.off';
  if (autostartEnabled && a.matches_this_exe === false) key = 'web.autostart.on_other_path';
  else if (autostartEnabled) key = 'web.autostart.on';
  else if (a.command && a.approved === false) key = 'web.autostart.disabled_by_os';
  else if (a.command && a.target_exists === false) key = 'web.autostart.stale_path';
  const btn = $('autostartBtn');
  setAttr(btn, 'aria-checked', autostartEnabled ? 'true' : 'false');
  btn.disabled = false;
  setText($('autostartState'), t(key));
}
function renderAbout(d) {
  setText($('aboutVersion'), d.version ? String(d.version) : '–');
  setText($('aboutIsolation'), String(d.runtime.isolation_mode || ''));
  setText($('aboutTools'), d.compact_tool_mode ? t('web.about.tools_unified') : t('web.about.tools_full', { n: Number(d.tools_count) || 0 }));
  setText($('aboutUptime'), durationText(d.uptime_sec));
}
function renderClient(d) {
  const sec = d.last_mcp_request_sec;
  const has = typeof sec === 'number' && sec >= 0;
  const active = has && sec <= ACTIVE_CLIENT_SEC;
  setAttr($('tileClient'), 'data-tone', active ? 'ok' : 'neutral');
  setText($('clientTitle'), !has ? t('web.client.none.title') : t(active ? 'web.client.active.title' : 'web.client.idle.title'));
  setText($('clientDesc'), has ? t('web.client.last_request', { ago: agoText(sec) }) : t('web.client.none.desc'));
}
function renderMode(d) {
  const strict = d.autonomous_mode === false;
  setAttr($('tileApprovals'), 'data-mode', strict ? 'on' : 'off');
  setAttr($('modeIcon'), 'href', strict ? '#i-shield' : '#i-shield-off');
  setText($('modeTitle'), t(strict ? 'web.approvals.on.title' : 'web.approvals.off.title'));
  setText($('modeDesc'), t(strict ? 'web.approvals.on.desc' : 'web.approvals.off.desc'));
}

// ---------------------------------------------------------------- one status payload
// Also called again (fetchFrame = false, rebuild = true) when the language changes.
function renderStatus(d, fetchFrame, rebuild) {
  const now = Date.now();
  app.classList.remove('is-loading');
  const state = controlState(d, now);
  renderControl(state, d);
  announceState(state, now);
  renderApprovals(d);
  renderReach(d);
  renderClient(d);
  renderMode(d);

  const url = String(d.mcp_url || '');
  setText($('mcpUrl'), url);
  $('copyUrlBtn').disabled = !url;
  renderPairCode(d.pairing && d.pairing.code ? String(d.pairing.code) : '');
  renderPairTtl();

  const obsMs = d.runtime.latest_observation_ms;
  setText($('obsMeta'), d.runtime.has_observation && obsMs ? t('web.preview.took', { ms: msText(obsMs) }) : '');
  if (fetchFrame && d.runtime.has_observation) refreshFrame(String(obsMs) + '|' + String(d.runtime.total_actions));

  renderLog(d, rebuild);
  renderAutostart(d);
  renderAbout(d);
}
function setOffline(on) {
  if (offline === on) return;
  offline = on;
  app.classList.toggle('is-offline', on);
  show($('offlineBar'), on);
  if (on) {
    renderControl('offline', null);
    for (const id of ['copyUrlBtn', 'copyCodeBtn', 'rotateBtn', 'reconnectBtn', 'switchAccountBtn', 'autostartBtn']) $(id).disabled = true;
    renderPairTtl();
  } else {
    for (const id of ['rotateBtn', 'reconnectBtn', 'switchAccountBtn']) $(id).disabled = false;
  }
}

async function refresh() {
  if (!getToken()) { showLock(); return; }
  try {
    const r = await fetch('/api/local/status', { headers: authHeaders() });
    if (r.status === 403) { setToken(''); showLock('web.lock.err_session_expired'); return; }
    if (!r.ok) throw new Error('status ' + r.status);
    const d = await r.json();
    failCount = 0;
    hideLock();
    setOffline(false);
    lastStatus = d;
    renderStatus(d, true, false);
  } catch (e) {
    failCount++;
    if (failCount >= 2) setOffline(true); // one lost poll is not worth an alarm
  }
}
function schedule() {
  clearTimeout(pollTimer);
  pollTimer = setTimeout(async () => { await refresh(); schedule(); }, POLL_MS);
}

// ---------------------------------------------------------------- wiring
function selectTab(tab, focus) {
  const tabs = Array.from(document.querySelectorAll('.tabs [role="tab"]'));
  for (const item of tabs) {
    const on = item === tab;
    item.setAttribute('aria-selected', on ? 'true' : 'false');
    item.tabIndex = on ? 0 : -1;
    $(item.getAttribute('aria-controls')).hidden = !on;
  }
  if (focus) tab.focus();
  try { localStorage.setItem(TAB_KEY, tab.id); } catch (_) {}
}
function wire() {
  $('unlockForm').addEventListener('submit', unlockSubmit);
  $('btnPause').addEventListener('click', (e) => post('/api/local/control/takeover', { active: true }, e.currentTarget));
  $('btnResume').addEventListener('click', (e) => post('/api/local/control/resume', {}, e.currentTarget));
  $('btnStop').addEventListener('click', (e) => post('/api/local/control/emergency-stop', {}, e.currentTarget));
  $('copyUrlBtn').addEventListener('click', (e) => copyText(lastStatus ? String(lastStatus.mcp_url || '') : '', e.currentTarget));
  $('copyCodeBtn').addEventListener('click', (e) => copyText(lastStatus && lastStatus.pairing ? String(lastStatus.pairing.code || '') : '', e.currentTarget));
  $('copyStdioBtn').addEventListener('click', (e) => copyText($('stdioSnippet').textContent, e.currentTarget));
  $('rotateBtn').addEventListener('click', async (e) => { if (await post('/api/local/pairing/rotate', {}, e.currentTarget)) toast('web.toast.rotated'); });
  $('setupRetry').addEventListener('click', (e) => restartTunnel(e.currentTarget));
  $('reconnectBtn').addEventListener('click', (e) => restartTunnel(e.currentTarget));
  $('autostartBtn').addEventListener('click', (e) => post('/api/local/autostart', { enabled: !autostartEnabled }, e.currentTarget));
  $('switchAccountBtn').addEventListener('click', () => { $('confirmDlg').returnValue = 'cancel'; $('confirmDlg').showModal(); });
  $('confirmDlg').addEventListener('close', () => {
    // Consume the answer: one confirmation can never send the request twice, even if a close
    // event of an earlier, cancelled dialog is delivered late.
    const confirmed = $('confirmDlg').returnValue === 'ok';
    $('confirmDlg').returnValue = 'cancel';
    if (confirmed) post('/api/local/tunnel/reset-tsnet', {}, $('switchAccountBtn'));
  });
  $('frameZoom').addEventListener('click', () => { if (frameObjectUrl) { $('frameBig').src = frameObjectUrl; $('frameDlg').showModal(); } });
  for (const dlg of [$('confirmDlg'), $('frameDlg')]) {
    dlg.addEventListener('click', (e) => { if (e.target === dlg) dlg.close('cancel'); }); // click on the backdrop
  }

  const tabs = Array.from(document.querySelectorAll('.tabs [role="tab"]'));
  tabs.forEach((tab, i) => {
    tab.addEventListener('click', () => selectTab(tab, false));
    tab.addEventListener('keydown', (e) => {
      let next = -1;
      if (e.key === 'ArrowRight') next = (i + 1) % tabs.length;
      else if (e.key === 'ArrowLeft') next = (i + tabs.length - 1) % tabs.length;
      else if (e.key === 'Home') next = 0;
      else if (e.key === 'End') next = tabs.length - 1;
      if (next >= 0) { e.preventDefault(); selectTab(tabs[next], true); }
    });
  });
  try {
    const stored = $(localStorage.getItem(TAB_KEY) || '');
    if (stored && stored.getAttribute('role') === 'tab') selectTab(stored, false);
  } catch (_) {}

  // Countdowns move every second without waiting for a poll.
  setInterval(() => { tickApprovals(); renderPairTtl(); }, 1000);
}

// Language switched in the browser: static texts were re-applied by i18n.js already; redo
// everything this script rendered from catalog keys.
I18N.onChange(function () {
  $('lockErr').textContent = lockErrKey ? t(lockErrKey) : '';
  if (offline) renderControl('offline', null);
  if (lastStatus) {
    try { renderStatus(lastStatus, false, true); } catch (e) {}
    if (offline) renderControl('offline', null);
  } else {
    renderTitle();
  }
});

app.classList.add('is-loading');
wire();
if (getToken()) { app.inert = false; } else { showLock(); }
refresh().then(schedule);
