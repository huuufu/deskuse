// ---------------------------------------------------------------- lists that change in place
// Brings the children of a list in line with its items: rows are kept by key, so focus, scroll
// position and running animations survive, and a row is written again only when it changed. A
// row whose button undoes what was just done says with data-focus where the focus goes instead.
function syncList(list, items, keyOf, stampOf, build) {
  const known = list.rowsByKey || (list.rowsByKey = new Map());
  const seen = new Set(items.map(keyOf));
  const filled = known.size > 0;
  // First of all, so that no other row has to move for it: one that moves loses the focus.
  for (const [key, row] of known) {
    if (!seen.has(key)) { row.remove(); known.delete(key); }
  }
  let anchor = list.firstChild;
  for (const item of items) {
    const key = keyOf(item);
    const stamp = I18N.lang() + '|' + stampOf(item);
    let row = known.get(key);
    if (!row || row.stamp !== stamp) {
      const next = build(item, row);
      next.stamp = stamp;
      if (!row && filled) next.classList.add('is-new');
      if (row && row !== next) {
        const focused = row.contains(document.activeElement);
        if (anchor === row) anchor = next;
        row.replaceWith(next);
        if (focused) { const f = next.matches('button') ? next : next.querySelector('[data-focus]') || next.querySelector('button'); if (f) f.focus({ preventScroll: true }); }
      }
      known.set(key, next);
      row = next;
    }
    if (row === anchor) anchor = anchor.nextSibling;
    else list.insertBefore(row, anchor);
  }
}

// ---------------------------------------------------------------- pictures
let liveScene = null;
let pastId = ''; // the picture the person went back to; '' while the newest one is shown
let shownFrame = null;
let loadingFrame = false;
let widest = 0; // area of the largest part of the desktop a picture has shown

function wantPictures() {
  return !document.hidden && (view === 'live' || view === 'approvals' || view === 'activity');
}
function takeFrame(f) {
  const id = String(f.observation_id || '');
  if (!id || S.frames.some((k) => k.id === id)) return;
  const frame = { id: id, size: f.image_size, rect: f.capture_rect, elements: f.elements, ms: f.total_ms, at: Date.parse(f.at) || Date.now(), url: '', tries: 0 };
  // A clock of the server that runs ahead must not make a picture come from the future.
  frame.at = Math.min(frame.at, Date.now());
  S.frames.push(frame);
  while (S.frames.length > FRAMES_KEPT) dropFrame(S.frames.shift());
  loadPictures();
}
function dropFrame(frame) {
  if (frame.url) URL.revokeObjectURL(frame.url);
  if (pastId === frame.id) backToLive();
}
function forgetPictures() {
  for (const frame of S.frames) if (frame.url) URL.revokeObjectURL(frame.url);
  S.frames = [];
  pastId = '';
  shownFrame = null;
  widest = 0;
  for (const id of ['frameImg', 'frameNext', 'drawerImg']) { $(id).removeAttribute('src'); }
  show($('frameImg'), false);
  show($('frameNext'), false);
  $('strip').replaceChildren();
  $('strip').rowsByKey = null;
  setAttr($('stage'), 'data-mode', 'empty');
}
// One picture at a time, the newest first: when they come faster than they can be fetched, the
// ones in between follow later.
async function loadPictures() {
  if (loadingFrame || !wantPictures()) return;
  const next = S.frames.slice().reverse().find((f) => !f.url && f.tries < 2);
  if (!next) return;
  loadingFrame = true;
  next.tries++;
  try {
    const r = await fetch('/api/local/frames/' + encodeURIComponent(next.id), { headers: authHeaders() });
    if (r.ok) {
      const blob = await r.blob();
      next.url = URL.createObjectURL(blob);
      await makeThumb(next, blob);
      if (!S.frames.includes(next)) URL.revokeObjectURL(next.url);
    } else {
      next.tries = 9; // no longer kept
    }
  } catch (_) {}
  loadingFrame = false;
  if (next.tries >= 9 && !next.url) S.frames = S.frames.filter((f) => f !== next);
  renderPicture();
  soon(renderStrip);
  if (view === 'approvals') soon(renderApprovalShots);
  loadPictures();
}
// A small copy for the film strip, so that two dozen full pictures are not kept decoded.
async function makeThumb(frame, blob) {
  const canvas = document.createElement('canvas');
  const small = await createImageBitmap(blob, { resizeWidth: 288, resizeQuality: 'medium' });
  canvas.width = small.width;
  canvas.height = small.height;
  canvas.getContext('2d').drawImage(small, 0, 0);
  small.close();
  frame.thumb = canvas;
}
const holds = (r, p) => p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3];
// What the AI pressed on the picture that is shown stays with that picture.
function markFrame(point) {
  const frame = S.frames.length ? S.frames[S.frames.length - 1] : null;
  if (frame && point && holds(frame.rect, point)) frame.mark = { point: point, target: S.aim && S.aim.target };
}

function pictureToShow() {
  if (pastId) return S.frames.find((f) => f.id === pastId) || null;
  for (let i = S.frames.length - 1; i >= 0; i--) if (S.frames[i].url) return S.frames[i];
  return null;
}
async function renderPicture() {
  const frame = pictureToShow();
  const mode = !frame ? 'empty' : (pastId ? 'past' : 'live');
  setAttr($('stage'), 'data-mode', mode);
  show($('frameEmpty'), !frame);
  show($('stagePast'), mode === 'past');
  show($('btnBackLive'), mode === 'past');
  $('frameZoom').disabled = !frame;
  if (!frame) { renderEmptyStage(); renderAge(); return; }
  if (mode === 'past') setText($('stagePast').querySelector('span'), t('web.live.past', { time: clockText(frame.at) }));
  if (shownFrame === frame) { renderAge(); return; }
  const first = !shownFrame;
  shownFrame = frame;
  const next = $('frameNext'), now = $('frameImg');
  next.src = frame.url;
  try { await next.decode(); } catch (_) {}
  if (shownFrame !== frame) return;
  const style = $('stage').style, r = frame.rect;
  const ratio = (frame.size[0] / frame.size[1]).toFixed(4), area = (r[2] - r[0]) * (r[3] - r[1]);
  const reshaped = style.getPropertyValue('--ratio') !== ratio;
  if (reshaped) style.setProperty('--ratio', ratio);
  // The box has the shape of the whole screen. A picture of one window is fitted into it, so
  // nothing around the picture moves when the next one has another shape.
  if (area > widest) { widest = area; style.setProperty('--box', Math.min(2.4, Math.max(1.2, ratio))); }
  liveScene.setView(r);
  renderAsk();
  if (first && mode === 'live') drawRunning();
  show(next, true);
  // Two pictures of different shapes are not blended: the old one would be stretched.
  if (!first && !reshaped && !reducedMotion.matches) await next.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 130, easing: 'linear' }).finished.catch(() => {});
  if (shownFrame !== frame) return;
  now.src = frame.url;
  show(now, true);
  try { await now.decode(); } catch (_) {}
  if (shownFrame !== frame) return;
  show(next, false);
  renderAge();
}
function liveCue(cue) {
  if (view === 'live' && !pastId) liveScene.cue(cue);
}
// An action that aimed while the live picture was out of sight is still under way: the view
// opens with its pointer and frame, not with a picture on which nothing seems to happen.
function drawRunning() {
  const run = desktopRun(), aim = S.aim;
  if (run && aim && aim.at >= run.at) liveCue({ cue: 'aim', action: aim.action, point: aim.point, target: aim.target });
}
function lookBack(id) {
  const newest = S.frames.length ? S.frames[S.frames.length - 1].id : '';
  if (!id || id === newest) { backToLive(); return; }
  pastId = id;
  const frame = pictureToShow();
  renderPicture().then(() => { if (pastId === id && frame) liveScene.still(frame.mark); });
  renderStrip();
}
function backToLive() {
  if (!pastId) return;
  pastId = '';
  liveScene.clear();
  renderPicture().then(drawRunning);
  renderStrip();
}
const ageText = (sec) => sec < 2 ? t('web.live.age_now') : t('web.live.age', { ago: agoText(sec) });
function renderAge() {
  if (view !== 'live') return;
  const frame = shownFrame;
  if (!frame) { setText($('frameAge'), ''); $('obsMeta').replaceChildren(); return; }
  setText($('frameAge'), pastId ? t('web.live.taken_at', { time: clockText(frame.at) }) : ageText((Date.now() - frame.at) / 1000));
  const meta = $('obsMeta'), stamp = I18N.lang() + frame.id;
  if (meta.stamp === stamp) return;
  meta.stamp = stamp;
  meta.replaceChildren();
  meta.appendChild(el('span', 'meta-size', frame.size[0] + ' × ' + frame.size[1]));
  if (frame.elements != null) meta.appendChild(el('span', '', t('web.live.controls', { n: numberText(frame.elements) })));
  if (frame.ms != null) meta.appendChild(el('span', '', t('web.preview.took', { ms: msText(frame.ms) })));
}
function renderStrip() {
  if (view !== 'live') return;
  const strip = $('strip');
  const list = S.frames.filter((f) => f.thumb);
  const grew = list.length && !(strip.rowsByKey && strip.rowsByKey.has(list[list.length - 1].id));
  const newest = list.length ? list[list.length - 1].id : '';
  syncList(strip, list, (f) => f.id, (f) => (f.mark ? 'm' : '') + clockText(f.at), (f) => {
    const node = button('thumb', '', () => lookBack(f.id));
    node.dataset.id = f.id;
    node.appendChild(f.thumb);
    if (f.mark) {
      const dot = el('i', 'thumb-mark');
      // The picture is fitted into the 16:10 of the frame around it.
      const w = f.rect[2] - f.rect[0], h = f.rect[3] - f.rect[1], shape = w / h / 1.6;
      dot.style.left = 50 + ((f.mark.point[0] - f.rect[0]) / w - .5) * Math.min(1, shape) * 100 + '%';
      dot.style.top = 50 + ((f.mark.point[1] - f.rect[1]) / h - .5) * Math.min(1, 1 / shape) * 100 + '%';
      node.appendChild(dot);
    }
    node.appendChild(el('span', 'thumb-time', clockText(f.at)));
    node.setAttribute('aria-label', t('web.live.picture_at', { time: clockText(f.at) }));
    return node;
  });
  for (const node of strip.children) setAttr(node, 'aria-pressed', node.dataset.id === (pastId || newest) ? 'true' : 'false');
  show(strip, list.length > 1);
  if (grew && !pastId) strip.scrollTo({ left: strip.scrollWidth, behavior: reducedMotion.matches || document.hidden ? 'auto' : 'smooth' });
}
// The picture alone, as large as the window allows. The signs stay on it, and the pill with
// Pause and Stop stays above it.
function toggleWide() {
  const on = app.classList.toggle('is-wide');
  $('frameZoom').setAttribute('aria-pressed', on ? 'true' : 'false');
  // On a small screen the large picture is wider than the window: begin where the AI is.
  const stage = $('stage');
  requestAnimationFrame(() => requestAnimationFrame(() => { stage.scrollLeft = liveScene.where() * stage.scrollWidth - stage.clientWidth / 2; }));
}
const EMPTY_TEXT = {
  lost: ['web.state.offline', 'web.offline.desc'],
  alone: ['web.live.no_client_title', 'web.live.no_client_desc'],
  fresh: ['web.live.empty_title', 'web.live.empty_desc'],
  blind: ['web.live.no_picture_title', 'web.live.no_picture_desc'] // it works with files or commands only
};
// Nothing to show yet: say why, and what to do about it.
function renderEmptyStage() {
  const own = S.running.size || S.log.some((e) => e.by_person); // the person needs no client for that
  const why = shownState === 'offline' ? 'lost' : (!S.clientSeen && !own ? 'alone' : (S.log.length || own ? 'blind' : 'fresh'));
  const [title, desc] = EMPTY_TEXT[why];
  setText($('emptyTitle'), t(title));
  setText($('emptyDesc'), t(desc));
  show($('emptyPrompt'), why === 'fresh');
  show($('emptyConnect'), why === 'alone');
}
// The picture steps back while the AI cannot act, and asks when it waits for an answer.
function renderStageState(state) {
  setAttr($('stage'), 'data-state', state);
  if (state !== 'ai' && state !== 'approval' && state !== 'ready') liveScene.clear();
  renderAsk();
  renderEmptyStage();
}
function renderAsk() {
  const first = S.approvals[0];
  show($('stageAsk'), shownState === 'approval' && !!first);
  if (!first) return;
  setText($('stageAskText'), requestText(first));
  // The question must not lie over what it is about.
  const mark = S.approvalMarks.get(String(first.ticket_id)), r = shownFrame && shownFrame.rect;
  setAttr($('stageAsk'), 'data-at', mark && mark.point && r && mark.point[1] > (r[1] + r[3]) / 2 ? 'top' : 'bottom');
}

// ---------------------------------------------------------------- the running timeline
// Steps of a batch belong together. Newest first; a batch stands where its newest step stands.
function groupLog(entries, running) {
  const items = [];
  const groups = new Map();
  const group = (id) => {
    let g = groups.get(id);
    if (!g) { g = { batch: id, steps: [], whole: null, run: null }; groups.set(id, g); items.push(g); }
    return g;
  };
  for (const run of Array.from(running.values()).reverse()) {
    if (run.action === 'batch') group(run.id).run = run;
    else if (run.batch) group(run.batch).steps.push(run);
    else items.push({ run: run });
  }
  for (const entry of entries) {
    if (actionName(entry) === 'batch' && entry.id) group(entry.id).whole = entry;
    else if (entry.batch) group(entry.batch).steps.push(entry);
    else items.push({ entry: entry });
  }
  return items;
}
const itemKey = (item) => item.batch ? 'b' + item.batch : (item.run ? 'a' + item.run.id : 'a' + item.entry.key);
const stepKey = (step) => 'a' + (step.key || step.id);
const stepStamp = (step) => step.status || 'run' + (step.seen || '');
// A page can name a button, and somebody a file, with characters that nobody sees, or that turn
// the text behind them around: "Report exe.pdf" is a program then. They are shown, the same ones
// and in the same way as in an approval (asking.rs).
const UNSEEN = /[\x00-\x08\x0b-\x1f\x7f-\x9f\xad\u061c\u180e\u200b\u200e\u200f\u2028-\u202e\u2060-\u206f\ufeff\ufff9-\ufffb\u{e0000}-\u{e007f}]/gu;
const visible = (text) => String(text).replace(/\r\n?/g, '\n').replace(UNSEEN, (c) => {
  const n = c.codePointAt(0);
  return n < 32 ? String.fromCharCode(0x2400 + n) : n === 127 ? '\u2421' : '<U+' + n.toString(16).toUpperCase().padStart(4, '0') + '>';
});
// The words after the name of an action: what it is about, and why it failed.
function aboutNodes(about) {
  const nodes = [];
  if (about.text) { const s = el('span', 'step-about' + (about.mono ? ' mono' : ''), visible(about.text)); s.title = visible(about.full); nodes.push(' ', s); }
  if (about.why) { const s = el('span', 'step-why', about.why); s.title = about.why; nodes.push(' ', s); }
  return nodes;
}
const BAR_MS = 600; // a bar of full length; longer ones fade out at the end

function phaseBar(entry, className) {
  const bar = el('span', className || 'phase-bar');
  bar.setAttribute('aria-hidden', 'true');
  const whole = Math.max(1, Number(entry.elapsed_ms) || 0);
  const fill = el('span', 'phase-fill');
  fill.style.width = Math.max(1.5, Math.min(100, whole / BAR_MS * 100)) + '%';
  for (const p of phasesOf(entry)) {
    const part = el('i');
    part.dataset.phase = p.id;
    part.style.flexGrow = String(Math.max(.01, p.ms / whole));
    fill.appendChild(part);
  }
  bar.appendChild(fill);
  if (whole > BAR_MS) bar.dataset.long = 'true';
  return bar;
}
function stepRow(step) {
  const running = !step.status;
  const li = el('li', 'step');
  li.dataset.status = running ? 'run' : (step.status === 'ok' ? 'ok' : 'error');
  const name = running ? step.action : actionName(step);
  const node = button('step-btn', '', () => { if (!running) go('activity', step.key); });
  const mark = el('span', 'kind-ico');
  mark.appendChild(running ? el('i', 'spin') : icon(actionInfo(name).icon));
  node.appendChild(mark);
  const text = el('span', 'step-text');
  text.appendChild(el('b', '', actionTitle(name)));
  text.append(...aboutNodes(!running ? subject(step) : (step.seen ? { text: step.seen, full: step.seen } : targetOf(step))));
  node.appendChild(text);
  const time = el('span', 'step-ms', running ? '' : msText(step.elapsed_ms));
  if (running) { time.dataset.since = String(step.at); }
  node.appendChild(time);
  if (!running) node.appendChild(phaseBar(step));
  if (!running && step.status !== 'ok') node.appendChild(el('span', 'sr-only', t('web.log.error')));
  if (running) node.disabled = true;
  li.appendChild(node);
  return li;
}
function batchSummary(g) {
  const failed = g.steps.filter((s) => s.status && isFailed(s)).length;
  // It can also end before its first step, for example when another AI app has the desktop.
  const why = !failed && batchFailed(g) ? errorText(g.whole) : '';
  const parts = why && !g.steps.length ? [] : [stepsText(g.steps.length)];
  if (failed) parts.push(t('web.act.failed_n', { n: numberText(failed) }));
  if (why) parts.push(why);
  return parts.join(' · ');
}
const batchFailed = (g) => !!g.whole && isFailed(g.whole);
function batchBlock(g, old) {
  const li = old || el('li', 'batch');
  if (!old) {
    li.appendChild(el('div', 'batch-head'));
    li.appendChild(el('ol', 'batch-steps'));
  }
  const running = !!g.run && !g.whole;
  li.dataset.status = running ? 'run' : (batchFailed(g) ? 'error' : 'ok');
  const time = el('span', 'step-ms', g.whole ? msText(g.whole.elapsed_ms) : '');
  if (running) time.dataset.since = String(g.run.at);
  const sum = el('span', 'batch-sum', batchSummary(g));
  sum.title = sum.textContent;
  li.firstChild.replaceChildren(icon('i-layers'), el('b', '', t('web.action.batch')), sum, time);
  syncList(li.lastChild, g.steps, stepKey, stepStamp, stepRow);
  return li;
}
const groupStamp = (item) => item.batch ? (item.whole ? 'w' : '') + (item.run ? 'r' : '') + item.steps.map((s) => (s.key || s.id) + stepStamp(s)).join() : stepStamp(item.run || item.entry);

function renderTimeline() {
  if (view !== 'live') return;
  if (!shownFrame) renderEmptyStage();
  const list = $('sideList');
  const items = groupLog(S.log.slice(0, 60), S.running);
  syncList(list, items, itemKey, groupStamp, (item, old) => item.batch ? batchBlock(item, old) : stepRow(item.run || item.entry));
  show($('sideEmpty'), !items.length);
  show(list, items.length > 0);
  setText($('sideMeta'), S.total ? t('web.live.total', { n: numberText(S.total) }) : '');
  tickRunning();
}
// The clocks of what runs now.
function tickRunning() {
  const now = Date.now();
  for (const node of $('sideList').querySelectorAll('.step-ms[data-since]')) setText(node, numberText((now - Number(node.dataset.since)) / 1000, 1) + ' s');
}
