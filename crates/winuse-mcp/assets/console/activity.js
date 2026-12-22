// ---------------------------------------------------------------- activity: every action
const PAGE_ROWS = 100;
let filter = 'all';
let kindFilter = '';
let search = '';
let rowsShown = PAGE_ROWS;
let loadingOlder = false;
let openEntry = null;
let openFrom = null; // the row to give the focus back to
let shotChoice = 'after';
const drawerCovers = matchMedia('(max-width: 68rem)'); // as in activity.css

const isRisky = (e) => e.risk_level === 'L3_HIGH_APPROVAL' || e.risk_level === 'L4_DENY';
const isFailed = (e) => e.status !== 'ok';
const filtering = () => filter !== 'all' || !!kindFilter || !!search;
function matches(entry) {
  if (filter === 'failed' && !isFailed(entry)) return false;
  if (filter === 'risk' && !isRisky(entry)) return false;
  const name = actionName(entry);
  if (kindFilter && actionInfo(name).kind !== kindFilter) return false;
  if (!search) return true;
  const text = [name, actionTitle(name), entry.summary, entry.target, entry.detail, entry.seen].join(' ').toLowerCase();
  return search.toLowerCase().split(/\s+/).every((word) => text.includes(word));
}

async function loadOlder(count) {
  if (loadingOlder || !S.more) return;
  loadingOlder = true;
  setAttr($('btnOlder'), 'aria-busy', 'true');
  const last = S.log[S.log.length - 1];
  try {
    const d = await getJson('/api/local/actions?limit=' + (count || PAGE_ROWS) + (last && last.id ? '&before=' + last.id : ''));
    S.more = !!d && !!d.more;
    for (const entry of (d && d.actions) || []) keep(entry, true);
  } catch (_) {}
  loadingOlder = false;
  $('btnOlder').removeAttribute('aria-busy');
  renderActivity();
}

const RISK = { L0_READ_ONLY: 'web.risk.l0', L1_LOW: 'web.risk.l1', L2_MEDIUM: 'web.risk.l2', L3_HIGH_APPROVAL: 'web.risk.l3', L4_DENY: 'web.risk.l4' };
function logRow(entry) {
  const li = el('li', 'log-item');
  const failed = isFailed(entry);
  li.dataset.status = failed ? 'error' : 'ok';
  const name = actionName(entry);
  const row = button('log-row', '', () => openAction(entry, row));
  row.dataset.key = entry.key;
  row.appendChild(el('span', 'log-time', clockText(entry.timestamp)));
  const mark = el('span', 'kind-ico');
  mark.appendChild(icon(actionInfo(name).icon));
  row.appendChild(mark);
  const text = el('span', 'log-text');
  text.appendChild(el('b', '', actionTitle(name)));
  text.append(...aboutNodes(subject(entry)));
  row.appendChild(text);
  const tags = el('span', 'log-tags');
  if (failed) tags.appendChild(el('span', 'tag tag--danger', errorCode(entry) || t('web.log.error')));
  else if (isRisky(entry)) tags.appendChild(el('span', 'tag', t(entry.risk_level === 'L4_DENY' ? 'web.risk.l4' : 'web.act.f_risk')));
  row.appendChild(tags);
  row.appendChild(phaseBar(entry));
  row.appendChild(el('span', 'log-ms', entry.elapsed_ms > 0 ? msText(entry.elapsed_ms) : ''));
  li.appendChild(row);
  return li;
}
const closedBatches = new Set();
function logBatch(g, old) {
  const li = old || el('li', 'log-batch');
  const closed = closedBatches.has(g.batch);
  if (!old) {
    const head = button('log-group', '', () => {
      if (closedBatches.has(g.batch)) closedBatches.delete(g.batch); else closedBatches.add(g.batch);
      head.setAttribute('aria-expanded', closedBatches.has(g.batch) ? 'false' : 'true');
      li.lastChild.hidden = closedBatches.has(g.batch);
    });
    head.setAttribute('aria-expanded', closed ? 'false' : 'true');
    li.append(head, el('ol', 'log-steps'));
  }
  const at = g.whole || g.steps[0];
  const failed = g.steps.some(isFailed) || (g.whole && isFailed(g.whole));
  li.dataset.status = failed ? 'error' : 'ok';
  li.firstChild.replaceChildren(
    el('span', 'log-time', clockText(at.timestamp)), icon('i-chev', 'icon log-chev'), icon('i-layers'),
    el('b', '', t('web.action.batch')), el('span', 'batch-sum', batchSummary(g)), el('span', 'grow'),
    el('span', 'log-ms', g.whole ? msText(g.whole.elapsed_ms) : '')
  );
  li.lastChild.hidden = closed;
  syncList(li.lastChild, g.steps, stepKey, stepStamp, logRow);
  return li;
}

function renderActivity() {
  if (openEntry) renderDrawerNav();
  if (view !== 'activity') return;
  const list = filtering() ? S.log.filter(matches) : S.log;
  const page = list.slice(0, rowsShown);
  const items = filtering() ? page.map((entry) => ({ entry: entry })) : groupLog(page, new Map());
  syncList($('logList'), items, itemKey, groupStamp, (item, old) => item.batch ? logBatch(item, old) : logRow(item.entry));
  show($('logList'), items.length > 0);
  show($('logEmpty'), !items.length);
  setText($('logEmptyTitle'), t(filtering() ? 'web.act.none' : 'web.log.empty'));
  setText($('logEmptyDesc'), t(!filtering() ? 'web.log.empty_desc' : (S.more ? 'web.act.none_desc' : 'web.act.none_all')));
  show($('btnClearFilter'), filtering());
  const more = list.length > page.length || S.more;
  show($('btnOlder'), more && S.log.length > 0);
  show($('logEnd'), !more && items.length > 20);
  renderStats();
  // The status brings the last thirty; this view shows a page.
  if (S.more && S.log.length < PAGE_ROWS && S.log.length > 0) loadOlder();
}
function renderStats() {
  const timed = S.log.filter(countsForSpeed);
  const times = timed.map(ownTime).sort((a, b) => a - b);
  const failed = S.log.filter((e) => isFailed(e) && actionName(e) !== 'batch').length;
  const counted = S.log.filter((e) => actionName(e) !== 'batch').length;
  setText($('actCnt'), numberText(S.total));
  setText($('statP50'), times.length ? msText(percentile(times, .5)) : '–');
  setText($('statP95'), times.length ? msText(percentile(times, .95)) : '–');
  setText($('statFail'), numberText(failed));
  setText($('statFailNote'), counted ? t('web.act.of_last', { n: numberText(counted) }) : '');
  setAttr($('statFailed'), 'data-tone', failed ? 'bad' : 'none');
  setAttr($('statFailed'), 'aria-pressed', filter === 'failed' ? 'true' : 'false');
  renderChart(S.log.filter((e) => countsForSpeed(e) || (isFailed(e) && actionName(e) !== 'batch')).slice(0, 64).reverse(), percentile(times, .95));
}
// The last actions as columns, oldest first. A column that would leave the chart is cut there.
function renderChart(entries, p95) {
  const chart = $('chart');
  const stamp = I18N.lang() + entries.map((e) => e.key + e.status).join();
  if (chart.stamp === stamp) return;
  chart.stamp = stamp;
  const top = Math.max(20, p95 * 1.25);
  chart.replaceChildren(...entries.map((entry) => {
    const col = el('i', 'col');
    col.dataset.key = entry.key;
    const fill = el('b');
    fill.style.transform = 'scaleY(' + Math.max(.04, Math.min(1, ownTime(entry) / top)).toFixed(3) + ')';
    if (isFailed(entry)) col.dataset.status = 'error';
    col.appendChild(fill);
    return col;
  }));
  chart.setAttribute('aria-label', t('web.act.chart_alt', { n: numberText(entries.length) }));
}
function chartTip(col) {
  const entry = col && entryOf(col.dataset.key);
  setText($('chartTip'), entry ? actionTitle(actionName(entry)) + ' · ' + msText(ownTime(entry)) : '');
}
function renderLegend() {
  $('legend').replaceChildren(...PHASES.map((p) => {
    const li = el('li');
    const dot = el('i');
    dot.dataset.phase = p.id;
    li.append(dot, t(p.name));
    return li;
  }));
}
function setFilter(next) {
  filter = next;
  for (const chip of $('actFilter').children) chip.setAttribute('aria-pressed', chip.dataset.filter === filter ? 'true' : 'false');
  rowsShown = PAGE_ROWS;
  renderActivity();
}

// ---------------------------------------------------------------- one action in detail
// Where the drawer lies over the list, the keyboard must not walk through the rows below it.
function coverList() {
  document.querySelector('.act-main').inert = drawerCovers.matches && !!openEntry;
}
function openAction(entry, from) {
  if (from) openFrom = from;
  openEntry = entry;
  shotChoice = 'after';
  show($('drawer'), true);
  app.classList.add('has-drawer');
  coverList();
  renderDrawer();
  if (from) $('drawerTitle').focus({ preventScroll: true });
  if (location.hash !== '#/activity/' + entry.key) history.replaceState(null, '', '#/activity/' + encodeURIComponent(entry.key));
}
function closeDrawer() {
  if (!openEntry) return;
  const key = openEntry.key;
  openEntry = null;
  show($('drawer'), false);
  app.classList.remove('has-drawer');
  coverList();
  markOpenRow();
  if (readRoute() && readRoute().view === 'activity') history.replaceState(null, '', '#/activity');
  // Back to the row; an entry that was opened from another view has one here too.
  const row = openFrom && openFrom.isConnected ? openFrom : Array.from($('logList').querySelectorAll('.log-row')).find((r) => r.dataset.key === key);
  (row && row.offsetParent ? row : $('logBox')).focus({ preventScroll: true });
  openFrom = null;
}
function markOpenRow() {
  for (const row of $('logList').querySelectorAll('.log-row')) {
    if (openEntry && row.dataset.key === openEntry.key) row.setAttribute('aria-current', 'true'); else row.removeAttribute('aria-current');
  }
}
// The pictures around an action: the last one before it began, and the one taken at its end.
// The steps of a batch share the one that is taken when all of them are done.
function shotsOf(entry) {
  const start = Date.parse(entry.timestamp) - (Number(entry.elapsed_ms) || 0);
  const whole = entry.batch && S.byId.get(Number(entry.batch));
  const id = entry.observation_id || (whole && whole.observation_id);
  let before = null;
  for (const frame of S.frames) if (frame.at < start) before = frame;
  return { before: before, after: (id && S.frames.find((f) => f.id === id)) || null };
}
function placeMark(node, frame, mark) {
  const on = !!(frame && mark && mark.point && frame.rect && holds(frame.rect, mark.point));
  show(node, on);
  if (!on) return;
  const w = frame.rect[2] - frame.rect[0], h = frame.rect[3] - frame.rect[1];
  const r = mark.target || { left: mark.point[0] - w * .012, right: mark.point[0] + w * .012, top: mark.point[1] - w * .012, bottom: mark.point[1] + w * .012 };
  node.dataset.round = mark.target ? 'false' : 'true';
  node.style.left = (r.left - frame.rect[0]) / w * 100 + '%';
  node.style.top = (r.top - frame.rect[1]) / h * 100 + '%';
  node.style.width = (r.right - r.left) / w * 100 + '%';
  node.style.height = (r.bottom - r.top) / h * 100 + '%';
}
function factRow(list, name, value, mono) {
  if (value == null || value === '') return;
  const row = el('div');
  row.append(el('dt', '', name), el('dd', mono ? 'mono' : '', value));
  list.appendChild(row);
}
function renderDrawer() {
  const entry = openEntry;
  if (!entry) return;
  const name = actionName(entry);
  $('drawerIcon').replaceChildren(icon(actionInfo(name).icon));
  setAttr($('drawerIcon'), 'data-status', isFailed(entry) ? 'error' : 'ok');
  setText($('drawerTitle'), actionTitle(name));
  setText($('drawerSum'), isFailed(entry) ? (entry.seen || entry.target || '') : String(entry.summary || ''));
  show($('drawerSum'), !!$('drawerSum').textContent);
  show($('drawerErr'), isFailed(entry));
  if (isFailed(entry)) {
    const code = errorCode(entry);
    setText($('drawerErrCode'), code || t('web.log.error'));
    const plain = errorText(entry), raw = String(entry.detail || entry.summary || '').replace(/^[A-Z_]+(: |$)/, '');
    setText($('drawerErrText'), !raw || raw.includes(plain) ? raw || plain : plain + ' ' + raw);
  }
  const shots = shotsOf(entry);
  if (!shots[shotChoice]) shotChoice = shots.after ? 'after' : 'before';
  const frame = shots[shotChoice];
  const ready = !!(frame && frame.url);
  show($('drawerShot'), ready);
  show($('drawerNoShot'), !ready);
  if (ready) {
    setAttr($('drawerImg'), 'src', frame.url);
    placeMark($('drawerMark'), frame, shotChoice === 'before' ? entry.mark : null);
    for (const btn of $('drawerWhich').children) {
      setAttr(btn, 'aria-pressed', btn.dataset.which === shotChoice ? 'true' : 'false');
      btn.disabled = !shots[btn.dataset.which] || !shots[btn.dataset.which].url;
    }
  }
  const parts = phasesOf(entry);
  const whole = Math.max(.001, Number(entry.elapsed_ms) || 0);
  $('drawerBar').replaceChildren(...parts.map((p) => { const i = el('i'); i.dataset.phase = p.id; i.style.flexGrow = String(Math.max(.012, p.ms / whole)); return i; }));
  const row = (id, label, ms, sum) => {
    const tr = el('tr', sum ? 'sum' : '');
    const th = el('th');
    th.scope = 'row';
    if (id) { const dot = el('i'); dot.dataset.phase = id; th.appendChild(dot); }
    th.append(label);
    tr.append(th, el('td', '', msText(ms)), el('td', 'share', Math.round(ms / whole * 100) + ' %'));
    return tr;
  };
  $('drawerPhases').replaceChildren(...parts.map((p) => row(p.id, t(p.name), p.ms)), row('', t('web.part.sum'), whole, true));
  const facts = $('drawerFacts');
  facts.replaceChildren();
  factRow(facts, t('web.act.f_time'), clockText(entry.timestamp));
  factRow(facts, t('web.act.f_result'), t(isFailed(entry) ? 'web.log.error' : 'web.log.ok'));
  if (RISK[entry.risk_level]) factRow(facts, t('web.act.f_level'), t(RISK[entry.risk_level]));
  factRow(facts, t('web.approval.tool'), String(entry.tool || ''), true);
  if (entry.id) factRow(facts, t('web.act.f_number'), numberText(entry.id));
  if (entry.batch) factRow(facts, t('web.action.batch'), numberText(entry.batch));
  markOpenRow();
  renderDrawerNav();
}
function neighbour(step) {
  const list = filtering() ? S.log.filter(matches) : S.log;
  const at = list.indexOf(openEntry);
  return at < 0 ? null : list[at + step] || null;
}
function renderDrawerNav() {
  $('drawerPrev').disabled = !neighbour(-1);
  $('drawerNext').disabled = !neighbour(1);
}
function moveDrawer(step) {
  const next = neighbour(step);
  if (!next) return;
  openAction(next);
  const row = $('logList').querySelector('.log-row[aria-current]');
  if (row) { openFrom = row; row.scrollIntoView({ block: 'nearest' }); }
}
function entryJson(entry) {
  const out = {};
  for (const key of ['id', 'batch', 'timestamp', 'tool', 'action', 'target', 'status', 'summary', 'detail', 'risk_level', 'elapsed_ms', 'phases', 'observation_id']) if (entry[key] !== undefined) out[key] = entry[key];
  return JSON.stringify(out, null, 2);
}
