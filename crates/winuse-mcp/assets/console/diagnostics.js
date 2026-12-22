// ---------------------------------------------------------------- diagnostics
const DIAG_EVERY_MS = 3000;
let diag = null;
let diagAt = 0; // when the report was asked for
let diagRead = false; // an answer has come, also when it was that there is no report

async function loadDiagnostics(btn) {
  if (btn) btn.setAttribute('aria-busy', 'true');
  diagAt = Date.now();
  try { diag = (await getJson('/api/local/diagnostics')) || diag; diagRead = true; } catch (_) {}
  if (btn) btn.removeAttribute('aria-busy');
  renderDiagnostics();
}
// The view stays true while it is open: the ages count on, and the report is read again after
// the AI has done something.
function tickDiagnostics() {
  if (!S.status) return;
  if (S.touched > diagAt && Date.now() - diagAt > DIAG_EVERY_MS) { loadDiagnostics(); return; }
  const rows = $('checks').children;
  healthChecks().forEach((check, n) => { if (rows[n]) setText(rows[n].querySelector('p'), check[2]); });
  renderUptime();
}
const upFor = () => durationText((Date.now() - S.startedAt) / 1000);
function renderUptime() {
  if (link.kind === 'lost') { setText($('verdictDesc'), t('web.state.last_seen', { ago: agoText((Date.now() - link.heard) / 1000) }) + ' · ' + t('web.diag.v_last')); return; }
  setText($('verdictDesc'), t('web.diag.v_desc', { version: String(S.status.version || ''), time: upFor() }));
}
// What is worth a look, each in one line. "note" is a fact that is neither good nor bad.
function healthChecks() {
  const lost = link.kind === 'lost';
  const d = S.status || {};
  const tunnel = tunnelNow(d);
  const strict = d.autonomous_mode === false;
  const guards = d.guards_enabled !== false;
  const yields = guards && (!diag || !diag.guards || diag.guards.human_yield !== false);
  const checks = [
    link.kind === 'live' ? ['ok', 'web.diag.c_link', t('web.diag.link_live')] : (lost ? ['bad', 'web.diag.c_link', t('web.state.offline')] : ['warn', 'web.diag.c_link', t('web.diag.link_poll')]),
    guards && d.hotkey_registered ? ['ok', 'web.diag.c_hotkey', t('web.diag.hotkey_on')] : ['warn', 'web.diag.c_hotkey', t(!guards ? 'web.diag.guards_off' : (d.hotkey_at_work ? 'web.diag.hotkey_at_work' : 'web.diag.hotkey_failed'))],
    yields ? ['ok', 'web.diag.c_yield', t('web.diag.yield_on')] : ['warn', 'web.diag.c_yield', t(guards ? 'web.diag.yield_off' : 'web.diag.guards_off')],
    [strict ? 'ok' : 'note', 'web.diag.c_approvals', t(strict ? 'web.diag.approvals_on' : 'web.diag.approvals_off')],
    [tunnel.kind === 'error' ? 'bad' : (tunnel.phase === 'ready' ? 'ok' : 'note'), 'web.diag.c_tunnel', tunnel.text],
    [S.askedAt ? 'ok' : 'note', 'web.diag.c_client', lastRequest() || t('web.diag.client_none')]
  ];
  // Of a server that does not answer only the last state is known, which is neither good nor bad.
  if (lost) for (const check of checks.slice(1)) check[0] = 'note';
  return checks;
}
const CHECK_ICON = { ok: 'i-check', warn: 'i-alert', bad: 'i-x', note: 'i-info' };
function renderDiagnosticsLink() {
  if (view === 'diagnostics') renderDiagnostics();
}
function renderDiagnostics() {
  if (view !== 'diagnostics' || !S.status) return;
  const checks = healthChecks();
  const bad = checks.filter((c) => c[0] === 'bad').length, warn = checks.filter((c) => c[0] === 'warn').length;
  setAttr($('verdict'), 'data-tone', bad ? 'bad' : (warn ? 'warn' : 'ok'));
  setAttr($('verdictIcon'), 'href', '#' + CHECK_ICON[bad ? 'bad' : (warn ? 'warn' : 'ok')]);
  setText($('verdictTitle'), link.kind === 'lost' ? t('web.state.offline') : bad || warn ? t('web.diag.v_look', { n: numberText(bad + warn) }) : t('web.diag.v_ok'));
  renderUptime();
  $('checks').replaceChildren(...checks.map(([tone, key, text]) => {
    const li = el('li', 'check');
    li.dataset.tone = tone;
    const mark = el('span', 'check-ico');
    mark.appendChild(icon(CHECK_ICON[tone]));
    const words = el('div');
    words.append(el('h3', '', t(key)), el('p', '', text));
    li.append(mark, words);
    return li;
  }));
  // The blocks below come all at once, with the report, so that none of them pushes another.
  show($('diagMore'), diagRead);
  renderLatency((diag && diag.latency) || {});
  // The same error again and again is one line with a number.
  const errors = [];
  for (const e of (diag && diag.recent_errors) || []) {
    const last = errors[errors.length - 1];
    if (last && last.action === e.action && last.code === e.code) last.times++; else errors.push(Object.assign({ times: 1 }, e));
  }
  $('errList').replaceChildren(...errors.slice(0, 10).map((e) => {
    const li = el('li');
    const words = el('span', 'err-words');
    const says = ERROR_TEXT[e.code] || ERROR_KIND[e.code];
    words.append(el('b', '', actionTitle(String(e.action || '')) + (e.times > 1 ? ' × ' + numberText(e.times) : '')), el('span', 'muted', says ? t(says) : ''));
    li.append(el('span', 'log-time', clockText(e.at)), words, el('span', 'tag tag--danger', String(e.code || '')));
    return li;
  }));
  show($('errEmpty'), !errors.length);
  renderEnvironment();
}
function renderLatency(lat) {
  const rows = (lat.by_action || []).filter((r) => r.count > 0).sort((a, b) => b.count - a.count).slice(0, 12);
  show($('latTable'), rows.length > 0);
  show($('latEmpty'), !rows.length);
  setText($('latMeta'), rows.length ? t('web.diag.latency_meta', { n: numberText(lat.count), p50: msText(lat.p50_ms), p95: msText(lat.p95_ms) }) : '');
  // From a file that is read in 2 ms to a command that runs for a minute: every step of the
  // scale is ten times the one before.
  const decades = Math.max(3, Math.ceil(Math.log10(Math.max(1, ...rows.map((r) => Number(r.p95_ms) || 0)))));
  const place = (ms) => Math.log10(Math.max(1, Number(ms) || 0)) / decades * 100;
  $('latScale').replaceChildren(...Array.from({ length: decades + 1 }, (_, n) => {
    const tick = el('i', '', n === 0 ? '1 ms' : msText(10 ** n).replace(/([.,]0+)(?= s)/, ''));
    tick.style.left = n / decades * 100 + '%';
    return tick;
  }));
  $('latBody').replaceChildren(...rows.map((r) => {
    const tr = el('tr');
    const head = el('th');
    head.scope = 'row';
    head.append(icon(actionInfo(r.action).icon), actionTitle(r.action));
    const plot = el('td', 'lat-plot');
    const track = el('span', 'lat-track');
    track.style.setProperty('--decades', String(decades));
    const from = place(r.p50_ms), to = place(r.p95_ms);
    const line = el('i', 'lat-line'), a = el('i', 'k50'), b = el('i', 'k95');
    line.style.left = from + '%'; line.style.width = Math.max(0, to - from) + '%';
    a.style.left = from + '%'; b.style.left = to + '%';
    track.append(line, b, a);
    plot.appendChild(track);
    tr.append(head, el('td', 'num', numberText(r.count)), plot, el('td', 'num', msText(r.p50_ms)), el('td', 'num', msText(r.p95_ms)));
    return tr;
  }));
}
function renderEnvironment() {
  const list = $('envFacts');
  const d = S.status;
  list.replaceChildren();
  factRow(list, t('web.about.version'), String(d.version || ''));
  if (diag && diag.windows) factRow(list, 'Windows', t(diag.windows.remote_session ? 'web.diag.windows_remote' : 'web.diag.windows', { build: String(diag.windows.build || '–') }));
  for (const m of (diag && diag.monitors) || []) {
    const r = Array.isArray(m.rect) ? m.rect : [m.rect.left, m.rect.top, m.rect.right, m.rect.bottom];
    const scale = Number(m.scale) || 1;
    factRow(list, t('web.diag.screen', { n: numberText(Number(m.index) + 1) }), (r[2] - r[0]) + ' × ' + (r[3] - r[1]) + ' · ' + Math.round(scale < 10 ? scale * 100 : scale) + ' %');
  }
  factRow(list, t('web.about.isolation'), String((d.runtime && d.runtime.isolation_mode) || ''));
  factRow(list, t('web.about.tools'), d.compact_tool_mode ? t('web.about.tools_unified') : t('web.about.tools_full', { n: numberText(d.tools_count) }));
}
// The report is for an issue on GitHub, so it is in English whatever the page speaks. It holds
// what the server puts into its diagnostics and nothing else: no window titles, no paths.
async function copyReport(btn) {
  await loadDiagnostics();
  const d = S.status || {};
  if (!diag) { toast('web.toast.failed', 'error'); return; }
  const text = 'DeskUse ' + (d.version || '') + '\nLive connection: ' + link.kind + '\nBrowser: ' + navigator.userAgent + '\n\n```json\n' + JSON.stringify(diag, null, 2) + '\n```\n';
  copyText(text, btn);
}
