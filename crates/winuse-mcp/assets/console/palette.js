// ---------------------------------------------------------------- command palette and keys
// Nothing in the list approves a request, resumes the AI or loosens a rule: it leads to the
// place where the person can do that.
function singleKeys() {
  return recall(KEYS_KEY) !== 'off';
}
function commands() {
  const list = [];
  const add = (group, text, iconId, run, keys, words) => list.push({ group: group, text: text, icon: iconId, run: run, keys: keys || '', words: words || '' });
  const goTo = t('web.palette.g_go');
  add(goTo, t('web.nav.live'), 'i-live', () => go('live'), '1', 'live');
  add(goTo, t('web.nav.activity'), 'i-steps', () => go('activity'), '2', 'activity log history');
  add(goTo, t('web.nav.approvals'), 'i-shield', () => go('approvals'), '3', 'approvals');
  add(goTo, t('web.nav.recipes'), 'i-recipe', () => go('recipes'), '4', 'recipes steps macro');
  add(goTo, t('web.nav.connect'), 'i-plug', () => go('connect'), '5', 'connect address pairing code');
  add(goTo, t('web.nav.settings'), 'i-sliders', () => go('settings'), '6', 'settings');
  add(goTo, t('web.nav.diagnostics'), 'i-pulse', () => go('diagnostics'), '7', 'diagnostics health latency');
  const act = t('web.palette.g_do');
  const running = shownState !== 'takeover' && shownState !== 'yielded' && shownState !== 'estop';
  if (running) add(act, t('web.btn.takeover'), 'i-pause', pauseAi, 'P', 'pause');
  if (shownState !== 'estop') add(act, t('web.btn.estop'), 'i-stop', stopAi, '', 'emergency stop');
  if (S.status && S.status.mcp_url) add(act, t('web.connect.copy_url'), 'i-copy', () => copyText(String(S.status.mcp_url)), '', 'copy address url');
  add(act, t('web.act.f_failed_long'), 'i-alert', () => { go('activity'); setFilter('failed'); }, '', 'failed errors');
  add(act, t('web.diag.copy'), 'i-copy', () => copyReport(), '', 'report');
  add(act, t('web.keys.title'), 'i-keyboard', openKeys, '?', 'shortcuts keys help');
  const page = t('web.set.g_page');
  add(page, t('web.theme.system'), 'i-pc', () => window.WinUseTheme.set('system'), '', 'theme system');
  add(page, t('web.theme.light'), 'i-sun', () => window.WinUseTheme.set('light'), '', 'theme light');
  add(page, t('web.theme.dark'), 'i-moon', () => window.WinUseTheme.set('dark'), '', 'theme dark');
  for (const loc of I18N.locales()) if (loc.tag !== I18N.lang()) add(page, loc.name, 'i-globe', () => I18N.setLang(loc.tag), '', 'language ' + loc.tag);
  const settings = t('web.nav.settings');
  for (const f of fields) if (FIELDS[f.key]) add(settings, fieldName(f), 'i-sliders', () => go('settings', f.key), '', f.key.replace(/[._]/g, ' '));
  return list;
}
let paletteItems = [];
let paletteAt = 0;
let paletteAll = [];

function openPalette() {
  if (document.querySelector('dialog[open]')) return;
  paletteAll = commands();
  if (!fields.length) loadSettings().then(() => { if ($('paletteDlg').open) { paletteAll = commands(); renderPalette(); } }); // the settings are part of the list
  $('paletteInput').value = '';
  renderPalette();
  $('paletteDlg').showModal();
  $('paletteInput').focus();
}
// Every word has to occur; an entry that begins with what was typed comes first.
function rank(item, words, whole) {
  const text = item.text.toLowerCase(), all = text + ' ' + item.group.toLowerCase() + ' ' + item.words;
  if (!words.every((w) => all.includes(w))) return -1;
  if (text.startsWith(whole)) return 0;
  return text.includes(whole) ? 1 : 2;
}
function renderPalette() {
  const whole = $('paletteInput').value.trim().toLowerCase();
  const words = whole.split(/\s+/).filter(Boolean);
  if (!words.length) {
    paletteItems = paletteAll.filter((i) => i.group !== t('web.nav.settings'));
  } else {
    paletteItems = paletteAll.map((item, n) => ({ item: item, n: n, r: rank(item, words, whole) })).filter((x) => x.r >= 0).sort((a, b) => a.r - b.r || a.n - b.n).slice(0, 30).map((x) => x.item);
  }
  paletteAt = 0;
  const list = $('paletteList');
  list.replaceChildren();
  let group = '';
  paletteItems.forEach((item, n) => {
    if (!words.length && item.group !== group) {
      group = item.group;
      const head = el('p', 'palette-group', group);
      head.setAttribute('role', 'presentation');
      list.appendChild(head);
    }
    const row = el('div', 'palette-item');
    row.id = 'pal-' + n;
    row.setAttribute('role', 'option');
    row.append(icon(item.icon), el('span', 'palette-text', item.text));
    if (words.length) row.appendChild(el('span', 'palette-where', item.group));
    if (item.keys && singleKeys()) row.appendChild(el('kbd', '', item.keys));
    row.addEventListener('pointermove', () => { if (paletteAt !== n) markPalette(n, false); });
    row.addEventListener('click', () => runPalette(n));
    list.appendChild(row);
  });
  show($('paletteNone'), !paletteItems.length);
  show(list, paletteItems.length > 0);
  markPalette(0, true);
}
function markPalette(n, scroll) {
  paletteAt = n;
  const rows = $('paletteList').querySelectorAll('.palette-item');
  rows.forEach((row, i) => row.setAttribute('aria-selected', i === n ? 'true' : 'false'));
  if (rows[n]) {
    $('paletteInput').setAttribute('aria-activedescendant', rows[n].id);
    if (scroll) { if (n === 0) $('paletteList').scrollTop = 0; else rows[n].scrollIntoView({ block: 'nearest' }); }
  } else {
    $('paletteInput').removeAttribute('aria-activedescendant');
  }
}
function runPalette(n, byKey) {
  const item = paletteItems[n];
  if (!item) return;
  $('paletteDlg').close();
  // The focus is where it was before, and a second Enter would press that.
  if (byKey) { press = { node: document.activeElement, x: 0, y: 0, at: Date.now(), until: 0 }; settle(press); }
  item.run();
}
function paletteKeys(e) {
  if (e.isComposing) return; // Enter ends the input of a Chinese or Japanese word
  const last = paletteItems.length - 1;
  if (e.key === 'ArrowDown') { e.preventDefault(); markPalette(paletteAt >= last ? 0 : paletteAt + 1, true); }
  else if (e.key === 'ArrowUp') { e.preventDefault(); markPalette(paletteAt <= 0 ? last : paletteAt - 1, true); }
  else if (e.key === 'Enter') { e.preventDefault(); if (!e.repeat) runPalette(paletteAt, true); }
}

// "single" keys can be switched off, and "stop" works only when Windows gave it to DeskUse.
const KEY_LIST = [
  { keys: ['Ctrl', 'K'], text: 'web.palette.open' },
  { keys: ['1', '–', '7'], text: 'web.keys.views', single: true },
  { keys: ['/'], text: 'web.keys.search', single: true },
  { keys: ['P'], text: 'web.btn.takeover', single: true },
  { keys: ['L'], text: 'web.live.back', single: true },
  { keys: ['F'], text: 'web.preview.enlarge', single: true },
  { keys: ['↑', '↓'], text: 'web.keys.rows' },
  { keys: ['Esc'], text: 'web.keys.esc' },
  { keys: ['?'], text: 'web.keys.title', single: true },
  { keys: ['Ctrl', 'Alt', 'F12'], text: 'web.keys.stop', stop: true }
];
// Written each time it is opened, so that it names the keys that work now.
function openKeys() {
  const d = S.status || {}, stop = d.guards_enabled === true && (d.hotkey_registered === true || d.hotkey_at_work === true);
  $('keysList').replaceChildren(...KEY_LIST.filter((k) => (!k.single || singleKeys()) && (!k.stop || stop)).map((k) => {
    const row = el('div');
    const keys = el('dt');
    for (const key of k.keys) keys.appendChild(key === '–' ? el('span', '', key) : el('kbd', '', key));
    row.append(keys, el('dd', '', t(k.text)));
    return row;
  }));
  $('keysDlg').showModal();
}
// Single keys work only while nothing is being typed and no dialog is open, and they can be
// switched off: a speech input program or a cat types letters too.
function onKey(e) {
  if (app.inert || e.isComposing) return;
  if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    if ($('paletteDlg').open) $('paletteDlg').close(); else openPalette();
    return;
  }
  const at = e.target;
  const typing = at instanceof HTMLElement && (at.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(at.tagName));
  if (e.key === 'Escape') {
    if (document.querySelector('dialog[open]')) return;
    if (typing && at.type === 'search') { if (at.value) { at.value = ''; at.dispatchEvent(new Event('input')); } else at.blur(); return; }
    const tip = document.querySelector('.info-tip[open]');
    if (tip) tip.open = false; else if (openEntry) closeDrawer(); else if (pastId) backToLive();
    return;
  }
  if (typing || e.ctrlKey || e.metaKey || e.altKey || document.querySelector('dialog[open]')) return;
  if (view === 'activity' && openEntry && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); moveDrawer(e.key === 'ArrowDown' ? 1 : -1); return; }
  if (view === 'activity' && at.classList && at.classList.contains('log-row') && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
    e.preventDefault();
    const rows = Array.from($('logList').querySelectorAll('.log-row'));
    const next = rows[rows.indexOf(at) + (e.key === 'ArrowDown' ? 1 : -1)];
    if (next) next.focus();
    return;
  }
  if (!singleKeys() || e.repeat) return;
  const n = '1234567'.indexOf(e.key);
  if (n >= 0) { go(VIEWS[n]); return; }
  if (e.key === '/') {
    const field = view === 'settings' ? $('setSearch') : $('actSearch');
    if (view !== 'settings' && view !== 'activity') go('activity');
    e.preventDefault();
    setTimeout(() => field.focus(), 0);
  } else if (e.key === '?') {
    openKeys();
  } else if (e.key.toLowerCase() === 'p') {
    if (!$('btnPause').hidden) pauseAi();
  } else if (e.key.toLowerCase() === 'f') {
    if (view === 'live') toggleWide();
  } else if (e.key.toLowerCase() === 'l') {
    if (view === 'live') backToLive(); else go('live');
  }
}
