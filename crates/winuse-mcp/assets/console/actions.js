// ---------------------------------------------------------------- what the page knows
const FRAMES_KEPT = 24; // the server keeps as many
const LOG_KEPT = 1000;

const S = {
  status: null,
  engine: 'loading', // state of the engine: ready, busy, human_takeover, user_yielded, emergency_stopped
  reason: '',
  resumesAt: 0, // when control returns to the AI by itself (0: never), and how long the wait is
  resumesWhole: 0,
  total: 0,
  log: [], // finished actions, the one that ended last first
  byId: new Map(),
  running: new Map(), // id -> { id, batch, action, target, at }
  more: true, // the server may have older entries
  now: null, // what the AI does: { key, name, action, at } or null
  touched: 0, // last sign of the AI at work
  startedAt: 0, // when the server was started
  askedAt: 0, // last request of a client; 0 when there was none
  frames: [], // pictures the AI saw, oldest first: { id, size, rect, elements, ms, at, url, mark }
  approvals: [],
  approvalMarks: new Map(), // ticket id -> what the AI pointed at when it asked
  aim: null, // last target the AI pointed at: { point, target, name, at }
  clientSeen: false
};

// Every kind of action: its icon, its name, and the group it belongs to in the filter.
const ACTION = {
  observe: { icon: 'i-eye', name: 'web.action.observe', kind: 'screen' },
  list_windows: { icon: 'i-window', name: 'web.action.list_windows', kind: 'screen' },
  find: { icon: 'i-search', name: 'web.action.find', kind: 'screen' },
  read: { icon: 'i-list', name: 'web.action.read', kind: 'screen' },
  zoom: { icon: 'i-expand', name: 'web.action.zoom', kind: 'screen' },
  focus_window: { icon: 'i-window', name: 'web.action.window', kind: 'screen' },
  window_control: { icon: 'i-window', name: 'web.action.window', kind: 'screen' },
  click: { icon: 'i-pointer', name: 'web.action.click', kind: 'screen' },
  move: { icon: 'i-pointer', name: 'web.action.move', kind: 'screen' },
  type: { icon: 'i-type', name: 'web.action.type', kind: 'screen' },
  hotkey: { icon: 'i-keyboard', name: 'web.action.hotkey', kind: 'screen' },
  scroll: { icon: 'i-scroll', name: 'web.action.scroll', kind: 'screen' },
  drag: { icon: 'i-drag', name: 'web.action.drag', kind: 'screen' },
  launch_app: { icon: 'i-launch', name: 'web.action.launch', kind: 'screen' },
  clipboard: { icon: 'i-clipboard', name: 'web.action.clipboard', kind: 'screen' },
  wait: { icon: 'i-clock', name: 'web.action.wait', kind: 'screen' },
  batch: { icon: 'i-layers', name: 'web.action.batch', kind: 'screen' },
  status: { icon: 'i-info', name: 'web.action.status', kind: 'screen' },
  switch_mode: { icon: 'i-swap', name: 'web.action.switch_mode', kind: 'screen' },
  point: { icon: 'i-pointer', name: 'web.action.point', kind: 'screen' },
  notify: { icon: 'i-chat', name: 'web.action.notify', kind: 'screen' },
  request_human: { icon: 'i-user', name: 'web.action.request_human', kind: 'screen' },
  shell_start: { icon: 'i-terminal', name: 'web.action.shell_start', kind: 'shell' },
  shell_read: { icon: 'i-terminal', name: 'web.action.shell_read', kind: 'shell' },
  shell_input: { icon: 'i-terminal', name: 'web.action.shell_input', kind: 'shell' },
  shell_kill: { icon: 'i-terminal', name: 'web.action.shell_kill', kind: 'shell' },
  sys_list_processes: { icon: 'i-list', name: 'web.action.processes', kind: 'shell' },
  fs_list: { icon: 'i-file', name: 'web.action.fs_list', kind: 'files' },
  fs_read: { icon: 'i-file', name: 'web.action.fs_read', kind: 'files' },
  fs_write: { icon: 'i-file', name: 'web.action.fs_write', kind: 'files' },
  fs_edit: { icon: 'i-file', name: 'web.action.fs_edit', kind: 'files' },
  fs_search: { icon: 'i-search', name: 'web.action.fs_search', kind: 'files' },
  doc: { icon: 'i-sheet', name: 'web.action.doc_read', kind: 'files' },
  doc_write: { icon: 'i-sheet', name: 'web.action.doc_write', kind: 'files' },
  page_open: { icon: 'i-globe', name: 'web.action.page_open', kind: 'web' },
  page_read: { icon: 'i-globe', name: 'web.action.page_read', kind: 'web' },
  page_act: { icon: 'i-globe', name: 'web.action.page_act', kind: 'web' },
  page_script: { icon: 'i-code', name: 'web.action.page_script', kind: 'web' },
  tabs: { icon: 'i-globe', name: 'web.action.tabs', kind: 'web' },
  signin: { icon: 'i-key', name: 'web.action.signin', kind: '' }
};
const ACTION_ALIAS = {
  doc_excel_read: 'doc', doc_word_read: 'doc', doc_pdf_read: 'doc', doc_csv_query: 'doc', doc_excel_write: 'doc_write', doc_word_write: 'doc_write',
  browser_list_tabs: 'tabs', chrome_tabs: 'tabs', chrome_close: 'tabs', browser_navigate: 'page_open', chrome_navigate: 'page_open', chrome_open: 'page_open',
  browser_dom_snapshot: 'page_read', browser_scrape: 'page_read', chrome_read_page: 'page_read', chrome_get_text: 'page_read', chrome_find: 'page_read', chrome_screenshot: 'page_read', chrome_console: 'page_read', chrome_network: 'page_read',
  chrome_click: 'page_act', chrome_type: 'page_act', chrome_key: 'page_act', chrome_scroll: 'page_act', chrome_form_input: 'page_act', chrome_upload: 'page_act', chrome_dialog: 'page_act', chrome_javascript: 'page_script'
};
const UNKNOWN_ACTION = { icon: 'i-code', name: '', kind: '' };
function actionName(entry) {
  if (entry.action) return String(entry.action);
  // Entries of an older server carry only the name of the tool.
  const tool = String(entry.tool || entry.tool_name || '');
  if (tool.startsWith('oauth_')) return 'signin';
  return tool.replace(/^batch:/, '').replace(/^desktop_/, '');
}
function actionInfo(name) {
  return ACTION[ACTION_ALIAS[name] || name] || UNKNOWN_ACTION;
}
function actionTitle(name) {
  const info = actionInfo(name);
  return info.name ? t(info.name) : name;
}

// Which cue an action on the desktop sends. With two clients at work, a click must not get the
// name of what the other one waits for.
const CUE_OF = {
  observe: 'look', find: 'look', read: 'look', zoom: 'look', click: 'click', move: 'hover', type: 'type', hotkey: 'keys', scroll: 'scroll', drag: 'drag',
  focus_window: 'window', window_control: 'window', launch_app: 'launch', clipboard: 'clipboard', wait: 'wait'
};
// What the desktop overlay says while the AI does something; the pill says the same.
const DOING = {
  look: { plain: 'overlay.status.look' },
  click: { plain: 'overlay.status.click', named: 'overlay.status.click_name' },
  hover: { plain: 'overlay.status.hover' },
  type: { plain: 'overlay.status.type', named: 'overlay.status.type_name' },
  keys: { plain: 'overlay.status.keys' },
  scroll: { plain: 'overlay.status.scroll' },
  drag: { plain: 'overlay.status.drag' },
  window: { plain: 'overlay.status.window' },
  launch: { plain: 'overlay.status.launch', named: 'overlay.status.launch_name' },
  clipboard: { plain: 'overlay.status.clipboard' },
  wait: { plain: 'overlay.status.wait' },
  point: { plain: 'overlay.status.point' }
};
// What makes no sign on the desktop is named by its group.
const DOING_ELSEWHERE = { shell: 'web.now.shell', files: 'web.now.files', web: 'web.now.web' };
function nowText(now) {
  if (!now) return '';
  if (now.text) return t('overlay.status.notice', { text: now.text }); // the AI's words, not DeskUse's
  const says = DOING[now.kind];
  if (says) {
    const what = now.name && says.named ? t(says.named, { name: now.name }) : t(says.plain);
    return now.behind ? t('overlay.status.behind', { what: what }) : what;
  }
  if (!now.action) return '';
  const group = DOING_ELSEWHERE[actionInfo(now.action).kind];
  return group ? t(group) : actionTitle(now.action);
}

// What an action is about, next to its name: "Click  Save", "Read file  C:\\…\\notes.txt". The
// call itself says it for files, commands and web pages. For the rest it is taken out of the
// summary, a line for the log in English; a form this does not know is shown as it is.
function shortPath(path) {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length > 3 ? parts[0] + '\\…\\' + parts.slice(-2).join('\\') : path;
}
function targetOf(entry) {
  const name = actionName(entry), target = String(entry.target || '');
  const isPath = /^(fs|doc)_/.test(name);
  return { text: isPath ? shortPath(target) : target, mono: isPath || /^(shell|browser|chrome)_/.test(name), full: target };
}
function subject(entry) {
  const name = actionName(entry);
  const text = String(entry.summary || '');
  const called = targetOf(entry);
  // It may have failed before it had found its target, and what was seen then is of another one.
  if (entry.status !== 'ok') return { text: called.text || entry.seen || '', mono: called.mono, full: called.full || entry.seen || '', why: errorText(entry) };
  if (called.text && (called.mono || name === 'launch_app') && name !== 'fs_search') return called;
  // In a page: what it was done with. The number of the tab says nothing to a person.
  const page = /^(?:clicked|typed (\d+) chars|set(?: a form field)?|pressed (.+?))(?: (?:on|into|the field|in the frame) '(.*)')? in Chrome tab \d+$/s.exec(text);
  if (page) return { text: page[3] || page[2] || (page[1] ? t('web.act.chars', { n: numberText(page[1]) }) : ''), full: text };
  const quoted = /'(.*)'/s.exec(text);
  // What the call names: a control, and only then the window it is in.
  const named = entry.seen || (entry.in_window ? '' : called.text);
  const about = (more) => ({ text: named || more || called.text || text, full: text });
  let m;
  switch (name) {
    case 'status':
      return { text: '', full: text };
    case 'click':
      m = /\((-?\d+),\s*(-?\d+)\)/.exec(text);
      return about((quoted && quoted[1]) || called.text || (m ? m[1] + ', ' + m[2] : ''));
    case 'type':
      m = /(\d+) chars/.exec(text);
      return about(m ? t('web.act.chars', { n: numberText(m[1]) }) : '');
    case 'drag': case 'focus_window':
      return about(quoted && quoted[1]);
    case 'window_control':
      m = /action='(\w+)'/.exec(text);
      return { text: [called.text, m ? m[1].replace(/_/g, ' ') : ''].filter(Boolean).join(' · ') || text, full: text };
    case 'hotkey':
      m = /^hotkey (.+)$/.exec(text);
      if (m) return { text: m[1], full: text };
      m = /^Held (.+) for (\d+) ms$/.exec(text);
      if (m) return { text: m[1] + ' · ' + msText(m[2]), full: text };
      return { text: /types a character/.test(text) ? t('web.act.chars', { n: 1 }) : text, full: text }; // which one is not said
    case 'observe':
      m = /(\d+)x(\d+) \((\d+) elements/.exec(text);
      return { text: m ? m[1] + ' × ' + m[2] : text, full: text };
    case 'scroll':
      m = /(up|down|left|right) x(\d+)/.exec(text);
      return about(m ? { up: '↑', down: '↓', left: '←', right: '→' }[m[1]] + ' ' + m[2] : '');
    case 'find': case 'read': case 'zoom': case 'move': case 'point': case 'notify': case 'request_human':
      return { text: called.text || entry.seen || '', full: text };
    case 'wait':
      m = /waited (\d+)ms/.exec(text);
      return { text: called.text || (m ? msText(m[1]) : text), full: text };
    case 'batch':
      m = /executed (\d+) steps/.exec(text);
      return about(m ? stepsText(m[1]) : '');
    default:
  }
  m = /^listed (\d+) /.exec(text);
  if (m) return { text: t('web.act.found', { n: numberText(m[1]) }), full: text };
  if (called.mono && quoted) return { text: quoted[1], mono: true, full: text };
  return { text: text.startsWith(name + ' ') ? text.slice(name.length + 1) : text, full: text };
}

const ERROR_TEXT = {
  EMERGENCY_STOPPED: 'web.err.stopped', HUMAN_TAKEOVER: 'web.err.takeover', USER_CONTROL: 'web.err.user_control', CONTROL_RETURNED: 'web.err.returned', LOOK_ONLY: 'web.err.look_only', POLICY_DENIED: 'web.err.policy',
  APPROVAL_DENIED: 'web.err.denied', APPROVAL_TIMEOUT: 'web.err.approval_timeout', ELEMENT_NOT_FOUND: 'web.err.element', STALE_ELEMENT: 'web.err.stale',
  STALE_OBSERVATION_ID: 'web.err.stale', WINDOW_NOT_FOUND: 'web.err.window', FOCUS_FAILED: 'web.err.focus', INPUT_BLOCKED: 'web.err.blocked',
  AMBIGUOUS: 'web.err.ambiguous', TIMEOUT: 'web.err.timeout'
};
// Codes whose message says more than a sentence here could. The list of errors in the
// diagnostics has only the code, and gets the sentence.
const ERROR_KIND = {
  IO_ERROR: 'web.err.io', INVALID_PARAMS: 'web.err.params', NOT_SUPPORTED: 'web.err.unsupported', INTERNAL: 'web.err.internal', CANCELLED: 'web.err.cancelled'
};
function errorCode(entry) {
  const m = /^([A-Z][A-Z_]{3,})(?::|$)/.exec(String(entry.summary || '')) || /\b(EMERGENCY_STOPPED|HUMAN_TAKEOVER|USER_CONTROL|CONTROL_RETURNED|LOOK_ONLY|POLICY_DENIED|APPROVAL_DENIED|APPROVAL_TIMEOUT|ELEMENT_NOT_FOUND|STALE_ELEMENT|STALE_OBSERVATION_ID|WINDOW_NOT_FOUND|FOCUS_FAILED|INPUT_BLOCKED|AMBIGUOUS|TIMEOUT)\b/.exec(String(entry.summary || ''));
  return m ? m[1] : '';
}
function errorText(entry) {
  const code = errorCode(entry);
  if (ERROR_TEXT[code]) return t(ERROR_TEXT[code]);
  return String(entry.detail || entry.summary || '').replace(/^[A-Z_]+: /, '');
}

// The parts of an action in the order they happen. What the server did not measure on its own
// is the action itself.
const PHASES = [
  { id: 'other', name: 'web.part.other' },
  { id: 'approval', name: 'web.part.approval' },
  { id: 'focus', name: 'web.part.focus' },
  { id: 'find', name: 'web.part.find' },
  { id: 'act', name: 'web.part.act' },
  { id: 'settle', name: 'web.part.settle' },
  { id: 'turn', name: 'web.part.turn' },
  { id: 'shot', name: 'web.part.shot' }
];
const PHASE_OF = { approval: 'approval', person: 'approval', turn: 'turn', focus: 'focus', find: 'find', read: 'act', settle: 'settle', open: 'settle', screenshot: 'shot' };
function phasesOf(entry) {
  const sum = {};
  let known = 0;
  for (const p of entry.phases || []) {
    const id = PHASE_OF[p.name] || 'other';
    const ms = Math.max(0, Number(p.ms) || 0);
    sum[id] = (sum[id] || 0) + ms;
    known += ms;
  }
  const rest = Math.max(0, (Number(entry.elapsed_ms) || 0) - known);
  // An action that only looks is all picture.
  const own = actionName(entry) === 'observe' ? 'shot' : 'act';
  sum[own] = (sum[own] || 0) + rest;
  return PHASES.filter((p) => sum[p.id] > 0).map((p) => ({ id: p.id, name: p.name, ms: sum[p.id] }));
}
// The time the person, another AI app or a fixed wait took says nothing about the speed of an
// action.
const NOT_OWN = ['approval', 'person', 'turn'];
function ownTime(entry) {
  let ms = Number(entry.elapsed_ms) || 0;
  for (const p of entry.phases || []) if (NOT_OWN.includes(p.name)) ms -= Number(p.ms) || 0;
  return Math.max(0, ms);
}
// One that is refused returns at once and would make the rest look fast.
function countsForSpeed(entry) {
  const name = actionName(entry);
  return entry.elapsed_ms > 0 && entry.status === 'ok' && name !== 'batch' && name !== 'wait' && name !== 'signin';
}
function percentile(sorted, part) {
  if (!sorted.length) return 0;
  return sorted[Math.min(sorted.length - 1, Math.ceil(sorted.length * part) - 1)];
}

// ---------------------------------------------------------------- events
function keep(entry, atEnd) {
  const id = Number(entry.id) || 0;
  const key = id || entry.timestamp + '|' + entry.tool + '|' + entry.elapsed_ms;
  if (S.byId.has(key)) return false;
  entry.key = String(key);
  S.byId.set(key, entry);
  if (atEnd) S.log.push(entry); else S.log.unshift(entry);
  if (S.log.length > LOG_KEPT) {
    const old = S.log.pop();
    S.byId.delete(Number(old.id) || old.key);
    S.more = true;
  }
  return true;
}
// An entry by the key its row carries.
const entryOf = (key) => S.byId.get(Number(key)) || S.byId.get(key);
function forgetLog() {
  S.log = [];
  S.byId.clear();
  S.more = true;
}
function forgetServer() {
  forgetLog();
  forgetPictures();
  S.status = null;
  S.engine = 'loading';
  S.now = S.aim = null;
  S.touched = S.askedAt = S.total = 0;
  S.approvals = [];
  S.running.clear();
  S.approvalMarks.clear();
  S.clientSeen = false;
  grants = [];
  diag = null;
  openEntry = null;
  show($('drawer'), false);
  app.classList.remove('has-drawer');
  forgetSettings();
  renderApprovals();
  renderPairCode('');
  recipes = null;
  for (const id of ['sideList', 'logList', 'grantList', 'recipeList']) { $(id).replaceChildren(); $(id).rowsByKey = null; }
}
// What makes no event of its own: the address, the pairing code, autostart and the like.
function takeFacts(d) {
  const now = Date.now();
  // It may have been switched somewhere else.
  const switched = S.status && !!S.status.look_only !== !!d.look_only;
  S.status = d;
  if (switched && view === 'settings') loadSettings();
  S.startedAt = now - (Number(d.uptime_sec) || 0) * 1000;
  if (d.last_mcp_request_sec != null) {
    S.askedAt = Math.max(S.askedAt, now - d.last_mcp_request_sec * 1000);
    S.clientSeen = true;
  }
}
// Cues are about an action on the desktop. Files and commands may be at work beside it, and
// must get neither its name nor its mark.
const onDesktop = (run) => actionInfo(run.action).kind === 'screen' && run.action !== 'batch' && run.action !== 'status';
const desktopRun = (cue) => Array.from(S.running.values()).filter((run) => onDesktop(run) && CUE_OF[run.action] === cue).pop();
function takeRun(run, at) {
  S.running.set(run.id, { id: run.id, batch: run.batch, action: run.action, target: run.target, at: at });
  // The target of an action on the desktop comes with its cue, as the overlay names it.
  if (run.action !== 'batch') S.now = { action: run.action, about: onDesktop(run) ? '' : targetOf(run).text, at: at };
}
function takeStatus(d) {
  takeFacts(d);
  const rt = d.runtime || {};
  S.total = Number(rt.total_actions) || 0;
  S.running.clear();
  for (const run of d.running || []) takeRun(run, Date.now() - run.elapsed_ms);
  let fresh = false;
  const recent = rt.recent_actions || [];
  // After a long silence there may be more new actions than the status lists. The rest is
  // loaded again rather than shown with a hole in it.
  if (recent.length && !recent.some((e) => S.byId.has(Number(e.id)))) forgetLog();
  // The list of a status is oldest first.
  for (const entry of recent) if (keep(entry, false)) fresh = true;
  if (fresh && link.kind === 'polling') {
    const newest = S.log[0];
    if (newest && Date.now() - Date.parse(newest.timestamp) < 4000) { S.touched = Date.now(); S.now = { action: actionName(newest), at: Date.now() }; }
  }
  if (S.log.some((e) => !e.by_person && actionName(e) !== 'signin')) S.clientSeen = true;
  S.approvals = (Array.isArray(d.pending_approvals) ? d.pending_approvals : []).slice().sort((a, b) => String(a.created_at).localeCompare(String(b.created_at)));
  takeState(String(rt.state || 'ready'), String(rt.user_yield_reason || ''), d.resumes_in_ms, d.resumes_after_ms);
  for (const frame of d.frames || []) takeFrame(frame);
}
function takeState(state, reason, inMs, wholeMs) {
  const was = S.engine;
  S.engine = state;
  S.reason = reason;
  S.resumesAt = inMs == null ? 0 : Date.now() + Number(inMs);
  S.resumesWhole = Number(wholeMs) || 0;
  // A command may go on through a pause: the server says of every action when it has ended.
  if ((state !== 'ready' && state !== 'busy') || was === 'human_takeover') {
    S.now = null;
  } else if (state === 'busy') {
    S.touched = Date.now(); // the end of it is not announced
  }
  if (was !== state) onState(state, was);
}

function receive(name, data) {
  const at = Date.now();
  switch (name) {
    case 'snapshot':
      takeStatus(data.status || {});
      soon(renderAll);
      break;
    case 'facts':
      takeFacts(data.status || {});
      soon(renderAll);
      break;
    case 'started':
      S.touched = at;
      // A recipe that the person runs says nothing about a client.
      if (!data.by_person) { S.askedAt = at; S.clientSeen = true; }
      takeRun(data, at);
      soon(renderNow);
      soon(renderTimeline);
      break;
    case 'action': {
      S.touched = at;
      const run = S.running.get(data.id);
      S.running.delete(data.id);
      if (run && S.aim && S.aim.action === CUE_OF[run.action] && S.aim.at >= run.at) {
        data.seen = S.aim.name || '';
        data.mark = S.aim;
      }
      if (keep(data, false)) S.total++;
      soon(renderNow);
      soon(renderTimeline);
      soon(renderActivity);
      if (view === 'recipes' && actionName(data) === 'batch') loadRecipes(); // it may have kept one
      break;
    }
    case 'cue':
      takeCue(data, at);
      break;
    case 'frame':
      S.touched = at;
      takeFrame(data);
      break;
    case 'state':
      if (S.status && S.status.look_only !== !!data.look_only) {
        S.status.look_only = !!data.look_only;
        if (view === 'settings') loadSettings(); // it may have been switched somewhere else
      }
      if (S.status) S.status.asked_for = data.asked_for;
      takeState(String(data.state), String(data.reason || ''), data.resumes_in_ms, data.resumes_after_ms);
      soon(renderNow);
      break;
    case 'approval':
      if (data.ticket) {
        if (!S.approvals.some((a) => a.ticket_id === data.ticket.ticket_id)) S.approvals = S.approvals.concat(data.ticket);
        // Drawn only when the AI pointed at something for this very action.
        const run = S.aim && desktopRun(S.aim.action);
        if (run && run.action === actionName(data.ticket) && S.aim.at >= run.at) S.approvalMarks.set(data.ticket.ticket_id, S.aim);
      } else {
        S.approvals = S.approvals.filter((a) => a.ticket_id !== data.ticket_id);
        S.approvalMarks.delete(data.ticket_id);
        if (data.decision === 'approve_session') refreshGrants();
      }
      soon(renderApprovalsView);
      soon(renderNow);
      break;
    case 'tunnel':
    case 'pairing':
      refreshStatus();
      break;
    default:
  }
}
function takeCue(cue, at) {
  if (cue.cue === 'state') return; // the "state" event says it with the countdown
  if (cue.cue === 'approval') return;
  if (cue.cue === 'notice') {
    S.now = { text: String(cue.text || ''), at: at, notice: true };
  } else if (S.engine !== 'ready' && S.engine !== 'busy') {
    return; // the person is in control: what an interrupted action still reports is not shown
  } else {
    S.touched = at;
    if (cue.cue === 'aim') {
      const again = S.now && S.now.kind === cue.action && !S.now.over;
      S.now = { kind: cue.action, name: cue.name || (again ? S.now.name : ''), at: again ? S.now.at : at, behind: !!cue.behind };
      if (cue.name) {
        const run = desktopRun(cue.action);
        if (run && run.seen !== cue.name) { run.seen = cue.name; soon(renderTimeline); }
      }
      if (cue.point || cue.name) S.aim = { action: cue.action, point: cue.point || (again && S.aim ? S.aim.point : null), target: cue.target || null, name: cue.name || '', at: at };
    } else if (cue.cue === 'point') {
      S.now = { kind: 'point', name: '', at: at, over: at + cue.duration_ms };
    } else if (cue.cue === 'press') {
      markFrame(cue.point);
    } else if (cue.cue === 'typing' && S.now) {
      S.now.chars = cue.chars;
    } else if (cue.cue === 'done' && S.now) {
      S.now.over = at;
    }
  }
  liveCue(cue);
  soon(renderNow);
}
