// ---------------------------------------------------------------- settings
// The server says which settings exist, what they are and whether a change needs a restart;
// their words are here. A setting this page has no words for is shown by its name.
const KEYS_KEY = 'winuse_single_keys';
const FIELDS = {
  'control_guard.overlay.pointer': { group: 'overlay', name: 'web.set.pointer', help: 'web.set.pointer_help' },
  'control_guard.enable_amber_border': { group: 'overlay', name: 'web.set.edges', help: 'web.set.edges_help' },
  'control_guard.overlay.status': { group: 'overlay', name: 'web.set.status', help: 'web.set.status_help' },
  'control_guard.overlay.linger_sec': { group: 'overlay', name: 'web.set.linger', help: 'web.set.linger_help', unit: 's' },
  'control_guard.overlay.motion': { group: 'overlay', name: 'web.set.motion', help: 'web.set.motion_help' },
  'control_guard.overlay.show_in_recordings': { group: 'overlay', name: 'web.set.recordings', help: 'web.set.recordings_help' },
  'control_guard.look_only': { group: 'control', name: 'web.set.look_only', help: 'web.set.look_only_help' },
  'control_guard.prefer_background': { group: 'control', name: 'web.set.background', help: 'web.set.background_help' },
  'control_guard.enable_human_yield': { group: 'control', name: 'web.set.yield', help: 'web.set.yield_help' },
  'control_guard.count_remote_input': { group: 'control', name: 'web.set.remote', help: 'web.set.remote_help' },
  'control_guard.resume_after_idle_sec': { group: 'control', name: 'web.set.resume', help: 'web.set.resume_help', unit: 's' },
  'control_guard.human_yield_cooldown_ms': { group: 'control', name: 'web.set.cooldown', help: 'web.set.cooldown_help', unit: 'ms' },
  'control_guard.enable_global_hotkey': { group: 'control', name: 'web.set.hotkey', help: 'web.set.hotkey_help' },
  autonomous_mode: { group: 'approvals', name: 'web.set.approvals', help: 'web.set.approvals_help', inverted: true },
  'system_tools.enable_shell': { group: 'tools', name: 'web.set.shell', help: 'web.set.shell_help' },
  'system_tools.enable_filesystem': { group: 'tools', name: 'web.set.files', help: 'web.set.files_help' },
  'system_tools.enable_documents': { group: 'tools', name: 'web.set.documents', help: 'web.set.documents_help' },
  'system_tools.enable_browser': { group: 'tools', name: 'web.set.browser', help: 'web.set.browser_help' },
  'system_tools.enable_chrome_extension': { group: 'tools', name: 'web.set.chrome', help: 'web.set.chrome_help' },
  'system_tools.chrome_allow_javascript': { group: 'tools', name: 'web.set.chrome_js', help: 'web.set.chrome_js_help' },
  'system_tools.chrome_blocked_sites': { group: 'tools', name: 'web.set.blocked', help: 'web.set.blocked_help' },
  'capture.max_image_edge': { group: 'picture', name: 'web.set.edge', help: 'web.set.edge_help', unit: 'px' },
  'capture.jpeg_quality': { group: 'picture', name: 'web.set.quality', help: 'web.set.quality_help', unit: '%' },
  'capture.enable_ocr_fallback': { group: 'picture', name: 'web.set.ocr', help: 'web.set.ocr_help' },
  language: { group: 'system', name: 'web.set.language', help: 'web.set.language_help' }
};
const CHOICES = { auto: 'web.set.c_auto', full: 'web.set.c_full', reduced: 'web.set.c_reduced' };
let fields = [];
let settingsAsked = null; // the answer that is on its way
const drafts = new Map(); // key -> a list that was typed and not accepted, and the one it was made from
let settingsFailed = false;
let fileError = ''; // why config.json cannot be read; nothing can be changed then
const fieldNotes = new Map(); // key -> { text, tone } shown under a setting after a change
let demoScene = null;
let demoTimers = [];

function loadSettings() {
  if (!settingsAsked) {
    settingsAsked = getJson('/api/local/settings').catch(() => null).then((d) => {
      // The controls of a row hold on to its field, so the fields that are known stay.
      fields = ((d && Array.isArray(d.fields)) ? d.fields : []).map((f) => {
        const known = fieldOf(f.key);
        // What was said about a value says nothing about another one.
        if (known && JSON.stringify(known.value) !== JSON.stringify(f.value)) fieldNotes.delete(f.key);
        return Object.assign(known || {}, f);
      });
      settingsFailed = !fields.length;
      fileError = d && d.file_error ? String(d.file_error) : '';
      settingsAsked = null;
      setText($('setPath'), d && d.path ? String(d.path) : '');
      renderSettings();
    });
  }
  return settingsAsked;
}
function forgetSettings() {
  fields = [];
  fieldNotes.clear();
  drafts.clear();
  for (const box of document.querySelectorAll('[data-rows]')) { box.replaceChildren(); box.rowsByKey = null; }
}
const fieldOf = (key) => fields.find((f) => f.key === key);
// Whoever takes the mouse away from the AI must not be told that a comma is missing: this one
// holds whatever becomes of the file.
const isShut = (f) => !!f.locked_by || (!!fileError && f.key !== 'control_guard.look_only');
const fieldName = (f) => FIELDS[f.key] ? t(FIELDS[f.key].name) : f.key;

function choiceText(f, value) {
  if (CHOICES[value]) return t(CHOICES[value]);
  const lang = I18N.locales().find((l) => l.tag === value);
  return lang ? lang.name : String(value);
}
// Does this change give the AI more room? Then the person is asked first.
function loosens(f, value) {
  if (f.loosens === 'any') return true;
  if (f.loosens === 'on') return value === true;
  if (f.loosens === 'off') return value === false;
  // A wait before the AI goes on by itself: a shorter one. 0 can stand for "never".
  if (f.loosens === 'lower_or_from_zero' && (!value || !f.value)) return value > 0;
  if (String(f.loosens).startsWith('lower')) return value < f.value;
  return false;
}
function change(f, value, from) {
  if (JSON.stringify(value) === JSON.stringify(f.value)) return;
  const undo = () => renderSettings(true);
  if (loosens(f, value)) {
    const words = FIELDS[f.key] || {};
    confirmLoosening(f, words, () => save(f, value, from));
    undo();
  } else {
    save(f, value, from);
  }
}
const LOOSEN_TEXT = {
  autonomous_mode: 'web.set.loosen_approvals',
  'control_guard.look_only': 'web.set.loosen_look',
  'control_guard.prefer_background': 'web.set.loosen_background',
  'control_guard.enable_human_yield': 'web.set.loosen_yield',
  'control_guard.count_remote_input': 'web.set.loosen_remote',
  'control_guard.enable_global_hotkey': 'web.set.loosen_hotkey',
  'control_guard.resume_after_idle_sec': 'web.set.loosen_wait',
  'control_guard.human_yield_cooldown_ms': 'web.set.loosen_wait',
  'system_tools.chrome_allow_javascript': 'web.set.loosen_chrome_js',
  'system_tools.chrome_blocked_sites': 'web.set.loosen_blocked'
};
function confirmLoosening(f, words, onYes) {
  confirmFirst(t('web.set.loosen_title', { name: fieldName(f) }), t(LOOSEN_TEXT[f.key] || 'web.set.loosen_tool'), t('web.set.loosen_ok'), onYes);
}
// `from`: the list that `value` was made from. A list is sent as what was added and removed, so
// that what somebody else has put into the file in the meantime stays there.
async function save(f, value, from) {
  const changes = {};
  changes[f.key] = f.kind === 'list' ? { add: value.filter((v) => !from.includes(v)), remove: from.filter((v) => !value.includes(v)) } : value;
  const answer = await post('/api/local/settings', { changes: changes });
  if (!answer) { renderSettings(true); return; }
  const error = answer.errors && answer.errors[f.key];
  if (error) {
    if (f.live) await loadSettings(); // it may be in force all the same
    fieldNotes.set(f.key, { text: String(error), tone: 'error' });
    if (f.kind === 'list') drafts.set(f.key, { list: value, from: from });
  } else {
    drafts.delete(f.key);
    f.value = value;
    const later = (answer.restart_needed || []).includes(f.key);
    f.restart_pending = later;
    fieldNotes.delete(f.key);
    if (!later) {
      fieldNotes.set(f.key, { text: t('web.set.saved'), tone: 'ok' });
      setTimeout(() => { fieldNotes.delete(f.key); if (view === 'settings') renderSettings(); }, 2500);
    }
    if (f.kind === 'list') loadSettings();
    if (FIELDS[f.key] && FIELDS[f.key].group === 'overlay') playDemo();
  }
  renderSettings(true);
}

function switchControl(f) {
  const inverted = !!(FIELDS[f.key] && FIELDS[f.key].inverted);
  const on = inverted ? !f.value : !!f.value;
  const btn = button('switch', null, () => change(f, !f.value));
  btn.setAttribute('role', 'switch');
  btn.setAttribute('aria-checked', on ? 'true' : 'false');
  btn.appendChild(el('span', 'switch-knob'));
  return btn;
}
function numberControl(f) {
  const box = el('span', 'number');
  const input = el('input', 'number-in');
  input.type = 'text';
  input.inputMode = 'numeric';
  input.value = String(f.value);
  input.setAttribute('role', 'spinbutton');
  if (f.min != null) input.setAttribute('aria-valuemin', String(f.min));
  if (f.max != null) input.setAttribute('aria-valuemax', String(f.max));
  input.setAttribute('aria-valuenow', String(f.value));
  const span = (Number(f.max) || 100) - (Number(f.min) || 0);
  const stepBy = span > 2000 ? 100 : (span > 300 ? 10 : 1);
  const within = (v) => Math.min(f.max == null ? v : f.max, Math.max(f.min == null ? v : f.min, v));
  const commit = () => { const v = Math.round(Number(input.value)); if (!input.value.trim() || isNaN(v)) { input.value = String(f.value); return; } const w = within(v); input.value = String(w); change(f, w); };
  const move = (by) => { input.value = String(within((Math.round(Number(input.value)) || 0) + by)); clearTimeout(input.wait); input.wait = setTimeout(commit, 500); };
  input.addEventListener('change', commit);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowUp') { e.preventDefault(); move(stepBy); } else if (e.key === 'ArrowDown') { e.preventDefault(); move(-stepBy); } else if (e.key === 'Enter') { clearTimeout(input.wait); commit(); }
  });
  const less = button('number-btn', '−', () => move(-stepBy)), plus = button('number-btn', '+', () => move(stepBy));
  for (const b of [less, plus]) { b.tabIndex = -1; b.setAttribute('aria-hidden', 'true'); }
  const unit = FIELDS[f.key] && FIELDS[f.key].unit;
  box.append(less, input);
  if (unit) box.appendChild(el('span', 'number-unit', unit));
  box.appendChild(plus);
  box.field = input;
  return box;
}
function choiceControl(f) {
  const sel = el('select', 'select');
  for (const value of f.choices || []) {
    const opt = el('option', '', choiceText(f, value));
    opt.value = value;
    sel.appendChild(opt);
  }
  sel.value = String(f.value);
  sel.addEventListener('change', () => change(f, sel.value));
  return sel;
}
function textControl(f) {
  const input = el('input', 'input');
  input.type = 'text';
  input.value = String(f.value == null ? '' : f.value);
  input.addEventListener('change', () => change(f, input.value.trim()));
  return input;
}
function listControl(f) {
  const box = el('div', 'list-edit');
  const area = el('textarea', 'input mono');
  const draft = drafts.get(f.key);
  const from = draft ? draft.from : (Array.isArray(f.value) ? f.value : []);
  const list = draft ? draft.list : from;
  area.value = list.join('\n');
  area.rows = Math.min(9, Math.max(3, list.length));
  area.spellcheck = false;
  const saveBtn = button('btn btn--sm btn--primary', t('web.set.save_list'), () => change(f, area.value.split('\n').map((s) => s.trim()).filter(Boolean), from));
  saveBtn.disabled = !draft;
  // Kept until it is saved: another switch, or a second thought, builds this row again.
  area.addEventListener('input', () => { saveBtn.disabled = false; drafts.set(f.key, { list: area.value.split('\n'), from: from }); });
  box.append(area, saveBtn);
  box.field = area;
  return box;
}
function settingRow(f) {
  const words = FIELDS[f.key];
  const row = el('div', 'row' + (f.kind === 'list' ? ' row--wide' : ''));
  row.dataset.key = f.key;
  row.dataset.find = '';
  const id = 'set-' + f.key.replace(/[^a-z0-9]+/gi, '-');
  const text = el('div', 'row-text');
  const head = el('h3', '', fieldName(f));
  head.id = id;
  const line = el('div', 'row-head');
  line.appendChild(head);
  if (!f.live) line.appendChild(el('span', 'tag', t('web.set.restart')));
  if (f.locked_by) line.appendChild(el('span', 'tag', t(f.locked_by === 'environment' ? 'web.set.locked_env' : 'web.set.locked')));
  text.appendChild(line);
  if (words) text.appendChild(el('p', '', t(words.help)));
  const note = fieldNotes.get(f.key) || (f.restart_pending ? { text: t('web.set.saved_later'), tone: 'ok' } : null);
  if (note) { const said = el('p', 'row-note', note.text); said.dataset.tone = note.tone; said.setAttribute('role', 'status'); text.appendChild(said); }
  const ctl = el('div', 'row-ctl');
  const make = { bool: switchControl, int: numberControl, choice: choiceControl, list: listControl }[f.kind] || textControl;
  const node = make(f);
  const field = node.field || node;
  field.setAttribute('aria-labelledby', id);
  if (isShut(f)) { for (const c of [node, ...node.querySelectorAll('*')]) if ('disabled' in c) c.disabled = true; }
  // Back to the value the program comes with; never for one whose default gives more room.
  const differs = JSON.stringify(f.value) !== JSON.stringify(f.default) && f.default !== undefined;
  if (differs && !isShut(f) && f.kind !== 'bool') {
    const back = button('ibtn row-reset', null, () => change(f, f.default, f.value));
    back.setAttribute('aria-label', t('web.set.reset'));
    back.title = t('web.set.reset');
    back.appendChild(icon('i-undo'));
    ctl.appendChild(back);
  }
  ctl.appendChild(node);
  row.append(text, ctl);
  return row;
}
// Rows are built once and again after a change; while a person types in one, it stays.
function renderSettings(force) {
  if (view !== 'settings') return;
  for (const box of document.querySelectorAll('[data-rows]')) {
    const own = fields.filter((f) => (FIELDS[f.key] ? FIELDS[f.key].group : 'system') === box.dataset.rows);
    syncList(box, own, (f) => f.key, (f) => JSON.stringify([f.value, f.locked_by, isShut(f), f.restart_pending, fieldNotes.get(f.key)]) + (force ? Math.random() : ''), settingRow);
  }
  show($('restartNote'), fields.some((f) => f.restart_pending));
  show($('setError'), settingsFailed || !!fileError);
  setText($('setErrorWhy'), fileError);
  renderSettingsStatic();
  findSettings();
}
function renderSettingsStatic() {
  const d = S.status;
  setAttr($('keysSwitch'), 'aria-checked', singleKeys() ? 'true' : 'false');
  if (!d) return;
  const a = d.autostart || {};
  let key = '';
  if (a.enabled && a.matches_this_exe === false) key = 'web.autostart.on_other_path';
  else if (a.command && !a.enabled && a.approved === false) key = 'web.autostart.disabled_by_os';
  else if (a.command && !a.enabled && a.target_exists === false) key = 'web.autostart.stale_path';
  setAttr($('autostartBtn'), 'aria-checked', a.enabled ? 'true' : 'false');
  $('autostartBtn').disabled = link.kind === 'lost';
  show($('autostartState'), !!key);
  if (key) setText($('autostartState'), t(key));
  setText($('tunnelState'), tunnelNow(d).text);
  setText($('aboutVersion'), 'DeskUse ' + (d.version ? String(d.version) : ''));
}
function renderSetNav() {
  $('setNav').replaceChildren(...Array.from(document.querySelectorAll('.group')).map((g) => {
    const link = button('set-link', g.querySelector('h2').textContent, () => g.scrollIntoView({ behavior: reducedMotion.matches ? 'auto' : 'smooth', block: 'start' }));
    link.dataset.for = g.dataset.group;
    return link;
  }));
  spyGroups();
}
function spyGroups() {
  const box = document.querySelector('[data-view-id="settings"]');
  const top = box.getBoundingClientRect().top + 120;
  let current = '';
  for (const g of document.querySelectorAll('.group')) if (!g.hidden && g.getBoundingClientRect().top <= top) current = g.dataset.group;
  if (box.scrollTop + box.clientHeight >= box.scrollHeight - 4) current = 'system';
  for (const link of $('setNav').children) { if (link.dataset.for === (current || 'page')) link.setAttribute('aria-current', 'true'); else link.removeAttribute('aria-current'); }
}
function findSettings() {
  const words = $('setSearch').value.trim().toLowerCase().split(/\s+/).filter(Boolean);
  let any = false;
  for (const group of document.querySelectorAll('.group')) {
    const title = group.querySelector('h2').textContent.toLowerCase();
    let hits = 0;
    for (const row of group.querySelectorAll('[data-find]')) {
      const text = title + ' ' + row.textContent.toLowerCase() + ' ' + (row.dataset.key || '');
      const hit = words.every((w) => text.includes(w));
      show(row, hit);
      if (hit) hits++;
    }
    show(group, hits > 0 || !words.length);
    group.classList.toggle('is-searched', words.length > 0);
    if (hits) any = true;
  }
  show($('setNone'), words.length > 0 && !any);
}
function showSetting(key) {
  const row = document.querySelector('.row[data-key="' + CSS.escape(key) + '"]');
  if (!row) return;
  $('setSearch').value = '';
  findSettings();
  row.scrollIntoView({ block: 'center' });
  row.classList.remove('is-found');
  void row.offsetWidth;
  row.classList.add('is-found');
  // The row, not its switch: the Enter that chose it in the palette may still be held down.
  row.tabIndex = -1;
  row.focus({ preventScroll: true });
}

// A small desktop that shows what the overlay settings do. It plays once when the group is
// opened and after a change, so nothing on the page moves for ever.
function overlayValue(key, fallback) {
  const f = fieldOf(key);
  return f ? f.value : fallback;
}
function playDemo() {
  if (view !== 'settings' || document.hidden) return;
  if (!demoScene) {
    demoScene = createScene($('demoScene'));
    demoScene.options.small = 840;
    demoScene.setView([0, 0, 1600, 900]);
  }
  for (const timer of demoTimers) clearTimeout(timer);
  demoTimers = [];
  const o = demoScene.options;
  o.pointer = !!overlayValue('control_guard.overlay.pointer', true);
  o.edges = !!overlayValue('control_guard.enable_amber_border', true);
  o.status = !!overlayValue('control_guard.overlay.status', true);
  o.calm = overlayValue('control_guard.overlay.motion', 'auto') === 'reduced';
  o.linger = Math.min(4000, 600 + 120 * Number(overlayValue('control_guard.overlay.linger_sec', 12)));
  $('demoRec').dataset.on = overlayValue('control_guard.overlay.show_in_recordings', false) ? 'true' : 'false';
  demoScene.clear();
  demoScene.size();
  const at = (ms, fn) => demoTimers.push(setTimeout(fn, ms));
  const field = { left: 372, top: 330, right: 1010, bottom: 402 }, ok = { left: 1006, top: 640, right: 1220, bottom: 712 };
  at(250, () => { demoScene.status(t('overlay.status.click')); demoScene.cue({ cue: 'aim', action: 'click', point: [560, 366], target: field }); });
  at(700, () => demoScene.cue({ cue: 'press', point: [560, 366], button: 'left', clicks: 1 }));
  at(900, () => { demoScene.status(t('overlay.status.type')); demoScene.cue({ cue: 'aim', action: 'type', point: [560, 366], target: field }); demoScene.cue({ cue: 'typing', chars: 12 }); $('demoDesk').dataset.typed = 'true'; });
  at(2000, () => { demoScene.status(t('overlay.status.click')); demoScene.cue({ cue: 'aim', action: 'click', point: [1118, 676], target: ok }); });
  at(2500, () => demoScene.cue({ cue: 'press', point: [1118, 676], button: 'left', clicks: 1 }));
  at(2700, () => demoScene.cue({ cue: 'done', action: 'click', ok: true }));
  at(3200, () => demoScene.status(t('overlay.status.thinking')));
  at(2700 + o.linger, () => { demoScene.status(''); delete $('demoDesk').dataset.typed; });
}
