// ---------------------------------------------------------------- approvals
// One request is in focus, the others wait in the queue next to it. The request in focus is
// always the first card of #approvalList; the other cards are hidden.
const approvalNodes = new Map(); // ticket id -> { el, deadline, total }
// After a card appeared or went away, the remaining cards may sit where another control was a
// moment ago. For this long, a click or key press on an approving button is ignored, so the
// second half of a double click or a held Enter cannot approve a request nobody has read.
// Denying is never held back.
const APPROVE_SETTLE_MS = 800;
let approveGuardUntil = 0;
let approveGuardTimer = 0;
let grants = [];

function holdApprovals() {
  approveGuardUntil = Date.now() + APPROVE_SETTLE_MS;
  setAttr($('approvals'), 'data-settling', 'true');
  clearTimeout(approveGuardTimer);
  approveGuardTimer = setTimeout(() => { setAttr($('approvals'), 'data-settling', 'false'); }, APPROVE_SETTLE_MS);
}
function resolveApproval(id, decision, btn, why) {
  const body = { decision: decision };
  if (decision === 'deny' && why) body.feedback = why;
  return post('/api/local/approvals/' + encodeURIComponent(id), body, btn);
}
// The server says what is asked for in a line for the log. Here are those lines as sentences in
// the language of the page. What a line quotes is taken over whole.
const named = (name) => t('web.ask.named', { name: name });
const spot = (x, y) => t('web.ask.point', { x: x, y: y });
const chord = (keys) => t('web.ask.press', { keys: keys.split('+').map((k) => k.charAt(0).toUpperCase() + k.slice(1)).join(' + ') });
const CLICKS = { left1: 'web.ask.click', left2: 'web.ask.click_double', right1: 'web.ask.click_right' };
const ASKS = [
  [/^click (\w+) x(\d+)(?: on (?:#\d+ )?'(.*)')?(?: at \((-?\d+), (-?\d+)\))?$/s, (m) => CLICKS[m[1] + m[2]] && (m[3] || m[4]) && t(CLICKS[m[1] + m[2]], { what: m[3] ? named(m[3]) : spot(m[4], m[5]) })],
  [/^click-to-focus \((-?\d+), (-?\d+)\)/, (m) => t('web.ask.click', { what: spot(m[1], m[2]) })],
  [/^click '(.+)' in Chrome$/s, (m) => t('web.ask.click', { what: named(m[1]) })],
  [/^tick '(.+)' in Chrome$/s, (m) => t('web.ask.tick', { what: named(m[1]) })],
  [/^type (\d+) char(?:s \(enter=(\w+)\)|acters in Chrome)$/, (m) => t(m[2] === 'true' ? 'web.ask.type_enter' : 'web.ask.type', { n: numberText(m[1]) })],
  [/^hotkey (.+)$/, (m) => chord(m[1])],
  [/^press (.+) in Chrome$/, (m) => chord(m[1])],
  [/^drag \((-?\d+),(-?\d+)\) -> \((-?\d+),(-?\d+)\)$/, (m) => t('web.ask.drag', { a: m[1] + ', ' + m[2], b: m[3] + ', ' + m[4] })],
  [/^close hwnd=/, (m, a) => t('web.ask.close', { what: named(a.target_window_title || a.target_process) })],
  [/^launch (?:'([^']*)'$)?/, (m, a) => t('web.ask.launch', { what: m[1] || a.summary.slice(7) })],
  [/^cwd: (.+)$/s, (m) => t('web.ask.folder', { what: m[1] })],
  [/^(?:open|navigate Chrome to) '(.+?)'(?: in Chrome)?$/s, (m) => t('web.ask.open', { what: m[1] })],
  [/^switch isolation mode from '(.*)' to '(.*)'$/, (m) => t('web.ask.mode', { a: m[1], b: m[2] })],
  [/^run JavaScript in (.*?):\n(.*)$/s, (m) => t('web.ask.js', { site: m[1] }) + '\n' + m[2]],
  [/^upload (\d+) file\(s\) to (.*?):\n(.*)$/s, (m) => t('web.ask.upload', { n: numberText(m[1]), site: m[2] }) + '\n' + m[3]],
  [/^answer OK to "(.*)" in Chrome$/s, (m) => t('web.ask.dialog', { what: named(m[1]) })],
  [/^set a form field in Chrome$/, () => t('web.ask.field')],
  [/^stdin\([^)]*\): (.*)$/s, (m) => m[1]]
];
// What is asked for, whole. A command stands alone, without the word the log puts before it.
function requestText(a) {
  const text = String(a.summary || '');
  for (const [form, say] of ASKS) {
    const m = form.exec(text), said = m && say(m, a);
    if (said) return said;
  }
  return actionName(a) === 'shell_start' ? text.replace(/^run: /, '') : text;
}
// Why DeskUse asks, by the name of the rule that made it ask.
const RULES = {
  high_risk_process_click: 'web.rule.process', high_risk_process_type: 'web.rule.process',
  high_risk_element_click: 'web.rule.element', high_risk_element_key: 'web.rule.element',
  messaging_send_enter: 'web.rule.send', messaging_send_hotkey: 'web.rule.send',
  high_risk_hotkey: 'web.rule.hotkey', window_close: 'web.rule.close', isolation_mode_switch: 'web.rule.mode',
  loopback_url_launch: 'web.rule.loopback', loopback_url_navigate: 'web.rule.loopback',
  script_interpreter_launch: 'web.rule.script', whitelisted_app_risky_args: 'web.rule.script', non_whitelisted_app_launch: 'web.rule.app',
  shell_input_control: 'web.rule.input', high_risk_shell_command: 'web.rule.shell',
  activation_key_unverified: 'web.rule.blind', chrome_frame_unresolved: 'web.rule.blind',
  chrome_upload: 'web.rule.upload', chrome_javascript: 'web.rule.js'
};
function buildApproval(a) {
  const node = $('tplApproval').content.firstElementChild.cloneNode(true);
  const id = String(a.ticket_id || '');
  const why = node.querySelector('.a-why');
  node.querySelectorAll('button[data-decision]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const decision = btn.getAttribute('data-decision');
      if (decision !== 'deny' && Date.now() < approveGuardUntil) return; // see APPROVE_SETTLE_MS
      if (btn.getAttribute('aria-disabled') === 'true') return; // nobody waits for it any more
      resolveApproval(id, decision, btn, why.value.trim());
    });
  });
  I18N.apply(node); // the template was rendered in the server language; follow the switcher
  return node;
}
function renderApprovals() {
  const list = S.approvals;
  const minutes = grantMinutes();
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
    if (!entry.deadline) entry.deadline = Math.min(Date.now(), isNaN(created) ? Date.now() : created) + entry.total * 1000;
    const q = (sel) => entry.el.querySelector(sel);
    const name = actionName(a);
    setText(q('.approval-top .tag'), actionTitle(name) || t('web.approval.needed'));
    setText(q('.approval-summary'), requestText(a));
    setAttr(q('.approval-summary'), 'data-code', /^(run|stdin\([^)]*\)): /.test(a.summary) ? 'true' : 'false');
    setText(q('.a-raw'), String(a.tool_name || '') + ' · ' + String(a.risk_rule || '') + '\n' + String(a.summary || ''));
    setText(q('.a-program'), String(a.target_process || ''));
    show(q('.a-program').parentNode, !!a.target_process && a.target_process !== 'system');
    setText(q('.a-window'), String(a.target_window_title || ''));
    show(q('.a-window-row'), !!a.target_window_title);
    setText(q('.a-rule'), RULES[a.risk_rule] ? t(RULES[a.risk_rule]) : String(a.risk_rule || '').replace(/_/g, ' '));
    setText(q('.a-reason'), String(a.reason || t('web.approval.no_reason')));
    show(q('.a-reason-note'), !!a.reason);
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
  showFirstApproval();
  if (focusLost) {
    // The answered card took the keyboard focus with it. It goes to the text of the next
    // request (a heading: Enter and Space do nothing there, and a screen reader reads it), or
    // to the page when none is left. It must never land on a button that approves something.
    const next = $('approvalList').querySelector('.approval-summary');
    (next || $('main')).focus({ preventScroll: true });
  }
  show($('approvals'), list.length > 0);
  if (fresh.length) {
    $('approvalLive').textContent = fresh.map((a) => t('web.approval.announce', { summary: requestText(a) || String(a.tool_name || '') })).join(' ');
  }
  renderTitle();
  tickApprovals();
}
function grantMinutes() {
  return Math.max(1, Math.round((Number(S.status && S.status.session_grant_ttl_sec) || 600) / 60));
}
function showFirstApproval() {
  const first = $('approvalList').firstElementChild;
  for (const entry of approvalNodes.values()) show(entry.el, entry.el === first);
  // What "Allow similar" means is said when the request in focus has that button.
  const note = $('approvals').querySelector('.approvals-note');
  setText(note, t('web.approval.session_note', { min: grantMinutes() }));
  show(note, !!first && !first.querySelector('.a-session').hidden);
  // The whole text is there; say so when only its beginning is in sight.
  if (first && view === 'approvals') { const text = first.querySelector('.approval-summary'); show(first.querySelector('.approval-more'), text.scrollHeight > text.clientHeight + 4); }
  renderQueue();
}
// Reading another request puts its card first. The cards move, so approving is held back.
function pickApproval(id) {
  const entry = approvalNodes.get(id);
  if (!entry || entry.el === $('approvalList').firstElementChild) return;
  $('approvalList').prepend(entry.el);
  holdApprovals();
  showFirstApproval();
  renderApprovalShots();
}
function renderQueue() {
  const queue = $('approvalQueue');
  const first = $('approvalList').firstElementChild;
  syncList(queue, S.approvals, (a) => String(a.ticket_id), (a) => (approvalNodes.get(String(a.ticket_id)).el === first ? '1' : '0'), (a) => {
    const id = String(a.ticket_id);
    const li = el('li');
    const btn = button('queue-btn', '', () => pickApproval(id));
    if (approvalNodes.get(id).el === first) btn.setAttribute('aria-current', 'true');
    const mark = el('span', 'kind-ico');
    mark.appendChild(icon(actionInfo(actionName(a)).icon));
    btn.append(mark, el('span', 'queue-text', requestText(a) || String(a.tool_name || '')), el('span', 'queue-left'));
    btn.dataset.id = id;
    li.appendChild(btn);
    return li;
  });
  show(queue, S.approvals.length > 1);
  setText($('apprMore'), S.approvals.length > 1 ? t('web.approval.count', { n: numberText(S.approvals.length) }) : '');
}
function tickApprovals() {
  const now = Date.now();
  for (const [id, entry] of approvalNodes) {
    const left = Math.max(0, Math.ceil((entry.deadline - now) / 1000));
    setText(entry.el.querySelector('.approval-left'), left > 0 ? t('web.approval.left', { sec: left }) : t('web.approval.expired'));
    entry.el.querySelector('.approval-bar span').style.transform = 'scaleX(' + Math.max(0, Math.min(1, (entry.deadline - now) / (entry.total * 1000))).toFixed(4) + ')';
    setAttr(entry.el, 'data-expired', left > 0 ? 'false' : 'true');
    if (left <= 0) for (const btn of entry.el.querySelectorAll('.btn:not([data-decision="deny"])')) setAttr(btn, 'aria-disabled', 'true');
    setAttr(entry.el, 'data-urgent', left > 0 && left <= 10 ? 'true' : 'false');
    const row = $('approvalQueue').rowsByKey && $('approvalQueue').rowsByKey.get(id);
    if (row) setText(row.querySelector('.queue-left'), left > 0 ? left + ' s' : '');
  }
}
// What the AI sees, with the thing it wants to use marked on it.
function renderApprovalShots() {
  const frame = S.frames.length ? S.frames.slice().reverse().find((f) => f.url) : null;
  for (const [id, entry] of approvalNodes) {
    const shot = entry.el.querySelector('.approval-shot');
    const mark = S.approvalMarks.get(id);
    show(shot, !!frame && !!mark);
    if (!frame || !mark) continue;
    setAttr(shot.querySelector('img'), 'src', frame.url);
    placeMark(shot.querySelector('.shot-mark'), frame, mark);
  }
}
function renderApprovalsView() {
  renderApprovals();
  renderAsk();
  if (view !== 'approvals') return;
  renderApprovalShots();
  showFirstApproval();
  const d = S.status || {};
  const strict = d.autonomous_mode === false;
  show($('approvalsEmpty'), !S.approvals.length);
  setText($('apprEmptyDesc'), t(strict ? 'web.approval.none_on' : 'web.approval.none_off'));
  setAttr($('tileApprovals'), 'data-mode', strict ? 'on' : 'off');
  setAttr($('modeIcon'), 'href', strict ? '#i-shield' : '#i-shield-off');
  setText($('modeTitle'), t(strict ? 'web.approvals.on.title' : 'web.approvals.off.title'));
  setText($('modeDesc'), t(strict ? 'web.approvals.on.desc' : 'web.approvals.off.desc'));
}

// ---------------------------------------------------------------- "allow similar" that still holds
async function refreshGrants() {
  try {
    const d = await getJson('/api/local/grants');
    grants = (d && d.grants) || [];
  } catch (_) {}
  renderGrants();
}
function renderGrants() {
  const now = Date.now();
  const held = grants.filter((g) => Date.parse(g.expires_at) > now);
  show($('grants'), held.length > 0);
  syncList($('grantList'), held, (g) => String(g.id), (g) => Math.ceil((Date.parse(g.expires_at) - now) / 60000), (g) => {
    const li = el('li');
    const name = actionName({ tool: String(g.tool || '') });
    const mark = el('span', 'kind-ico');
    mark.appendChild(icon(actionInfo(name).icon));
    const text = el('span', 'grant-text');
    text.append(el('b', '', actionTitle(name)), el('span', 'mono', String(g.scope || '').replace(/^[a-z_]+:/, '')));
    const end = button('btn btn--sm', t('web.grants.revoke'), () => revoke({ id: g.id }, end));
    li.append(mark, text, el('span', 'muted grant-left', t('web.grants.left', { min: Math.max(1, Math.ceil((Date.parse(g.expires_at) - now) / 60000)) })), end);
    return li;
  });
}
async function revoke(body, btn) {
  if (await post('/api/local/grants/revoke', body, btn)) { toast('web.grants.revoked'); refreshGrants(); }
}
