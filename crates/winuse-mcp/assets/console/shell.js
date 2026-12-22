// ---------------------------------------------------------------- views
const VIEWS = ['live', 'activity', 'approvals', 'recipes', 'connect', 'settings', 'diagnostics'];
let view = '';
let viewDetail = '';
let chosenByPerson = false; // the first view is the page's choice until the person makes one

function readRoute() {
  const m = /^#\/([a-z]+)(?:\/(.+))?$/.exec(location.hash);
  if (!m || !VIEWS.includes(m[1])) return null;
  let detail = '';
  try { detail = decodeURIComponent(m[2] || ''); } catch (_) {} // an address somebody typed
  return { view: m[1], detail: detail };
}
function go(name, detail) {
  chosenByPerson = true;
  const hash = '#/' + name + (detail ? '/' + encodeURIComponent(detail) : '');
  if (location.hash === hash) applyRoute(); else location.hash = hash;
}
function applyRoute() {
  const route = readRoute() || { view: 'live', detail: '' };
  const changed = route.view !== view;
  view = route.view;
  viewDetail = route.detail;
  if (changed) {
    settle(press, press.at);
    app.dataset.view = view;
    for (const node of document.querySelectorAll('[data-view-id]')) show(node, node.dataset.viewId === view);
    for (const link of document.querySelectorAll('[data-nav]')) {
      if (link.dataset.nav === view) link.setAttribute('aria-current', 'page'); else link.removeAttribute('aria-current');
    }
    renderViewTitle();
  }
  onView(changed);
}
function renderViewTitle() {
  const node = document.querySelector('[data-view-id="' + view + '"]');
  if (node) setText($('viewTitle'), t(node.dataset.viewTitle));
}

// ---------------------------------------------------------------- lock screen
let lockErrKey = '';
let viewIsEmpty = false; // the view was opened, or emptied, without a key
// errKey: optional catalog key of the message shown on the lock screen.
function showLock(errKey) {
  lockErrKey = errKey || lockErrKey;
  viewIsEmpty = true;
  disconnect();
  root.classList.remove('has-session');
  app.inert = true;
  $('lockErr').textContent = lockErrKey ? t(lockErrKey) : '';
  // Nothing sensitive stays readable behind the lock screen. And a key is good for one run of
  // the server: the next one counts its actions from one again.
  forgetServer();
  for (const dlg of document.querySelectorAll('dialog[open]')) dlg.close('cancel');
  if (document.activeElement && app.contains(document.activeElement)) document.activeElement.blur();
}
function hideLock() {
  lockErrKey = '';
  root.classList.add('has-session');
  app.inert = false;
  $('lockErr').textContent = '';
}
async function unlock(ev) {
  ev.preventDefault();
  const field = $('unlockToken');
  const key = (field.value || '').trim();
  if (!key) return;
  try {
    const r = await fetch('/ui/auth', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-WinUse-Local': '1' },
      body: JSON.stringify({ token: key })
    });
    if (!r.ok) { showLock('web.lock.err_bad_key'); return; }
    setToken(key);
    field.value = '';
    hideLock();
    connect();
  } catch (_) {
    showLock('web.lock.err_unreachable');
  }
}

// ---------------------------------------------------------------- who is in control
const AI_LINGER_MS = 12000; // as long as the overlay on the desktop stays
const THINKING_AFTER_MS = 500;
let shownState = '';
let announced = '';
let readySince = 0;

function controlState(now) {
  if (link.kind === 'lost') return 'offline';
  if (!S.status) return 'loading';
  if (S.engine === 'emergency_stopped') return 'estop';
  if (S.engine === 'human_takeover') return 'takeover';
  if (S.engine === 'user_yielded') return 'yielded';
  if (S.approvals.length) return 'approval';
  if (S.running.size || now - S.touched < AI_LINGER_MS || (S.now && now < S.now.over)) return 'ai';
  return 'ready';
}
function secondsLeft(now) {
  return S.resumesAt ? Math.max(0, Math.ceil((S.resumesAt - now) / 1000)) : 0;
}
// The words of the pill: what it says, and what stands behind it in grey.
function pillWords(state, now) {
  switch (state) {
    case 'loading': return [t('web.state.loading'), ''];
    case 'offline': return [t('web.state.offline'), link.heard ? t('web.state.last_seen', { ago: agoText((now - link.heard) / 1000) }) : ''];
    case 'estop': return [t('overlay.status.stopped'), t('web.state.until_resume')];
    case 'takeover': return [t('overlay.status.paused'), t('web.state.until_resume')];
    case 'yielded': return [t('overlay.status.paused'), S.resumesAt ? t('overlay.status.resumes_in', { sec: secondsLeft(now) }) : t('web.state.until_resume')];
    case 'approval': return [t('overlay.status.approval'), S.approvals.length > 1 ? t('web.approval.count', { n: S.approvals.length }) : ''];
    case 'ready':
      if (!S.clientSeen) return [t('web.state.no_client'), ''];
      return [t(S.status.look_only ? 'web.state.look_only' : 'web.state.ready'), S.log.length ? t('web.state.last_action', { ago: agoText((now - Date.parse(S.log[0].timestamp)) / 1000) }) : ''];
    default:
  }
  const steps = Array.from(S.running.values());
  const step = steps.filter((r) => r.action !== 'batch').pop();
  // A command that goes on after a pause sends no cue.
  const current = S.now || (step && { action: step.action, about: onDesktop(step) ? '' : targetOf(step).text, at: step.at });
  const resting = !steps.length && (!current || now - (current.over || current.at) > THINKING_AFTER_MS);
  if (!current || (resting && !(current.notice && now - current.at < 6000))) return [t('overlay.status.thinking'), ''];
  const parts = [];
  if (step && step.batch) parts.push(t('web.state.step', { n: numberText(1 + S.log.reduce((n, e) => n + (e.batch === step.batch ? 1 : 0), 0)) }));
  if (current.kind === 'type' && current.chars && !current.over) parts.push(t('web.act.chars', { n: numberText(current.chars) }));
  if (step && now - step.at >= 1000) parts.push(numberText((now - step.at) / 1000, 1) + ' s');
  if (current.about) parts.push(current.about); // the last one: a long command is cut at its end
  return [nowText(current), parts.join(' · ')];
}
function renderNow() {
  const now = Date.now();
  const state = controlState(now);
  const box = $('control');
  const [title, detail] = pillWords(state, now);
  setText($('ctlTitle'), title);
  setText($('ctlDetail'), detail);
  // Words of the AI can be longer than the pill.
  const own = state === 'ai' && S.now && S.now.notice ? title : '';
  setAttr($('ctlTitle'), 'title', state === 'yielded' && S.reason ? t('web.control.reason', { reason: S.reason }) : own);
  setAttr(box, 'data-client', S.clientSeen ? 'some' : 'none');
  setAttr(box, 'data-idle', state === 'ai' && title === t('overlay.status.thinking') ? 'true' : 'false');
  if (state === 'yielded') {
    const part = S.resumesAt && S.resumesWhole ? Math.max(0, Math.min(1, (S.resumesAt - now) / S.resumesWhole)) : 1;
    $('ctlRing').style.strokeDashoffset = String(1 - part);
  } else if (state === 'takeover') {
    $('ctlRing').style.strokeDashoffset = '0';
  }
  show($('btnReview'), state === 'approval' && view !== 'approvals');
  const asked = state === 'takeover' ? S.status.asked_for : '';
  if (asked) setText($('askedText'), t('overlay.status.notice', { text: asked }));
  show($('askedBar'), !!asked);
  if (state !== shownState) {
    shownState = state;
    setAttr(box, 'data-state', state);
    const paused = state === 'takeover' || state === 'yielded' || state === 'estop';
    // Stop and pause are never disabled: even when the status cannot be read, the request
    // itself may still get through, and a stop control must not refuse a click.
    show($('btnResume'), paused);
    show($('btnPause'), !paused);
    show($('btnStop'), state !== 'estop');
    renderStageState(state);
    renderWaiting();
  }
  announce(state, now, title);
  beat();
}
// Screen readers hear a state once when it changes; "Ready" only after it has lasted a while,
// so a task made of many short actions is not announced as stop-and-go.
function announce(state, now, title) {
  if (state === 'loading') return;
  if (state === 'ready') {
    if (!readySince) readySince = now;
    if (announced === 'ai' && now - readySince < 10000) return;
  } else {
    readySince = 0;
  }
  if (state === announced) return;
  const first = !announced;
  announced = state;
  if (first || state === 'approval') return; // the approval has an announcement of its own
  $('stateLive').textContent = state === 'ai' ? t('web.state.ai') : title;
}
// The clock of the page. It beats as often as something on it changes, and hardly ever when
// nothing does.
let beatTimer = 0;
function beat() {
  clearTimeout(beatTimer);
  if (document.hidden) return;
  const now = Date.now();
  let wait = 15000;
  if (S.running.size) wait = 200;
  else if (shownState === 'yielded' && S.resumesAt) wait = 250;
  else if (S.approvals.length || shownState === 'offline') wait = 1000;
  else if (shownState === 'ai') wait = S.now && !S.now.over ? 300 : 1000;
  else if (view === 'live' && S.frames.length && now - S.frames[S.frames.length - 1].at < 60000) wait = 1000;
  else if (view === 'connect' || view === 'diagnostics') wait = 1000;
  else if (view === 'recipes') wait = RECIPES_EVERY_MS;
  beatTimer = setTimeout(() => {
    // The server says something every 15 seconds at least. A stream that is silent for longer
    // is dead, for example after the PC was asleep.
    if (link.stop && link.kind === 'live' && Date.now() - link.heard > 45000) connect();
    renderNow();
    renderAge();
    if (S.approvals.length) tickApprovals();
    if (view === 'connect') { renderPairTtl(); renderWaiting(); }
    if (view === 'diagnostics') tickDiagnostics();
    if (view === 'recipes' && Date.now() - recipesAt >= RECIPES_EVERY_MS) loadRecipes();
    if (S.running.size) tickRunning();
  }, wait);
}

// ---------------------------------------------------------------- notices
const dismissed = new Set();
function renderLink() {
  const lost = link.kind === 'lost';
  show($('offlineBar'), lost);
  app.classList.toggle('is-offline', lost);
  renderNow();
  renderDiagnosticsLink();
}
function renderNotices() {
  const d = S.status;
  if (!d) return;
  // The emergency-stop hotkey is named only when the server says it is registered. Without
  // the guards (--no-guards), or when Windows refused the key, a sentence says so instead.
  // hotkey_registered is null until the guards have asked Windows; nothing is shown then.
  const guardsOn = d.guards_enabled === true;
  show($('hotkeyOn'), guardsOn && d.hotkey_registered === true);
  setText($('hotkeyFailedText'), t(d.hotkey_at_work ? 'web.control.hotkey_at_work' : 'web.control.hotkey_failed'));
  show($('hotkeyFailed'), guardsOn && d.hotkey_registered === false && !dismissed.has('hotkeyFailed'));
  show($('hotkeyOff'), d.guards_enabled === false && !dismissed.has('hotkeyOff'));
  const tunnel = (d.runtime && d.runtime.tunnel) || {};
  show($('tunnelBar'), tunnel.phase === 'error' && view !== 'connect');
}
// The tab title carries the number of waiting approvals. It still contains the protected title.
function renderTitle() {
  const base = t('title.console');
  const n = S.approvals.length;
  const want = n > 0 ? '(' + n + ') ' + base : base;
  if (document.title !== want) document.title = want;
  const badge = $('navCount');
  setText(badge, n > 9 ? '9+' : n);
  show(badge, n > 0);
}

// ---------------------------------------------------------------- pause, stop, resume
// The focus goes to the words of the pill, never to the button that undoes what was just done:
// a held Enter on "Pause" would otherwise pause and resume in turns.
async function control(path, body, btn) {
  const had = document.activeElement === btn;
  const answer = await post(path, body, btn);
  renderNow();
  if (had && btn.hidden) $('ctlTitle').focus({ preventScroll: true });
  return answer;
}
const pauseAi = () => control('/api/local/control/takeover', { active: true }, $('btnPause'));
const stopAi = () => control('/api/local/control/emergency-stop', {}, $('btnStop'));
