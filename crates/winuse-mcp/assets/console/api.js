// ---------------------------------------------------------------- the server
const TOKEN_KEY = 'winuse_console_token';
const POLL_MS = 1500;
const RETRY_FIRST_MS = 500;
const RETRY_LAST_MS = 10000;
const RECONNECT_GRACE_MS = 1200; // a stream that is back by then was never missed
const HIDDEN_AFTER_MS = 5000;
const HIDDEN_POLL_MS = 5000;
const STREAMS = 3; // of all tabs together, see takePlace()
const ANSWER_MS = 8000;
const TAKES_LONG = /\/(tunnel|clients)\//; // it starts other programs, which take their time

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
// The key is no longer valid: usually the server was started again.
function lockedOut() {
  setToken('');
  showLock('web.lock.err_session_expired');
}
// GET a JSON document. null when it is not there (an older server); throws when the server
// cannot be reached.
async function getJson(path) {
  if (!getToken()) return null; // nobody has signed in yet
  const r = await fetch(path, { headers: authHeaders(), signal: AbortSignal.timeout(ANSWER_MS) });
  if (r.status === 403) { lockedOut(); return null; }
  if (!r.ok) return null;
  return r.json();
}
// Why the server did not do what the person has asked for. ERROR_TEXT says it of an action of
// the AI that is over.
const REFUSED_TEXT = {
  own_input: 'web.toast.own_input', RECIPE_CHANGED: 'web.recipes.changed',
  USER_CONTROL: 'web.recipes.paused', HUMAN_TAKEOVER: 'web.recipes.paused', EMERGENCY_STOPPED: 'web.recipes.paused'
};
// POST to a local control endpoint. Returns the answer, or null when it did not work; the
// person has been told then. An answer that says what was wrong with each part of the request
// ("errors") is for the caller to show where it belongs. A button that waits for its answer
// sends no second request; that is null as well, and there is nothing to tell. `refused` gets
// the code of a refusal.
async function post(path, body, busyBtn, refused) {
  if (!getToken()) { showLock(); return null; }
  const own = press;
  if (busyBtn) {
    if (busyBtn.getAttribute('aria-busy') === 'true' && !busyBtn.matches(HOLDS_BACK)) return null;
    busyBtn.setAttribute('aria-busy', 'true');
    settle(own);
  }
  let answer = null;
  let failure = 'web.toast.failed';
  try {
    const r = await fetch(path, { method: 'POST', headers: authHeaders({ 'Content-Type': 'application/json' }), body: JSON.stringify(body), signal: TAKES_LONG.test(path) ? null : AbortSignal.timeout(ANSWER_MS) });
    if (r.status === 403) { setToken(''); showLock('web.lock.err_session_invalid'); failure = ''; }
    if (r.ok) {
      answer = {};
      try { answer = await r.json(); } catch (_) {}
      // Endpoints answer 200 with { ok: false } when they could not do it (no tunnel, say).
      if (answer && answer.ok === false && !answer.errors) {
        failure = REFUSED_TEXT[answer.refused] || ERROR_TEXT[answer.refused] || ERROR_KIND[answer.refused] || failure;
        if (refused) refused(answer.refused);
        answer = null;
      }
    }
  } catch (e) {
    failure = e.name === 'TimeoutError' ? 'web.toast.no_answer' : 'web.lock.err_unreachable';
  }
  if (!answer && failure) toast(failure, 'error');
  if (failure) await refreshStatus();
  // Not before the page shows what the answer means: until then a second click means the same.
  if (busyBtn) { busyBtn.removeAttribute('aria-busy'); settle(own); }
  return answer;
}

// How the page hears from the server: 'live' over the event stream, 'polling' when there is no
// stream for it, 'lost' when it does not answer. EventSource cannot send the console key in a
// header, so the stream is read with fetch().
const link = { kind: 'connecting', heard: 0, stop: null, open: false, retry: RETRY_FIRST_MS, failures: 0, noStream: false, crowded: false };
let retryTimer = 0;
let graceTimer = 0;
let pollTimer = 0;

function setLink(kind) {
  if (link.kind === kind) return;
  link.kind = kind;
  soon(renderLink);
}
function disconnect() {
  clearTimeout(retryTimer);
  clearTimeout(pollTimer);
  link.open = false;
  if (link.stop) { link.stop.abort(); link.stop = null; }
}
// Windows takes two seconds to say that nobody listens on a port. What the page says about the
// server does not wait for that.
function missStream() {
  if (graceTimer) return;
  graceTimer = setTimeout(() => { graceTimer = 0; if (!link.open && link.kind === 'live') setLink('lost'); }, RECONNECT_GRACE_MS);
}
// A browser opens at most six connections to one server, for all its tabs together, and a
// stream holds one for good. With six tabs a click on Stop would wait for ever. So only some
// tabs have a stream at a time: a tab needs one of the places, which are locks of the browser,
// and has it until its stream is over. The others read the status and try again.
function takePlace(signal) {
  if (!navigator.locks) return Promise.resolve(true);
  return new Promise((resolve) => {
    const next = (n) => {
      if (n > STREAMS || signal.aborted) { resolve(false); return; }
      navigator.locks.request('deskuse-stream-' + n, { ifAvailable: true }, (lock) => {
        if (!lock) { next(n + 1); return null; }
        resolve(true);
        return new Promise((over) => { signal.addEventListener('abort', over, { once: true }); });
      }).catch(() => resolve(true));
    };
    next(1);
  });
}
async function connect() {
  disconnect();
  if (link.kind === 'live') missStream();
  if (!getToken()) { showLock(); return; }
  if (link.noStream || document.hidden) { poll(); return; }
  const stop = new AbortController();
  link.stop = stop;
  const place = await takePlace(stop.signal);
  if (stop.signal.aborted) return;
  link.crowded = !place;
  if (!place) { link.stop = null; poll(); return; }
  let opened = false;
  try {
    const r = await fetch('/api/local/events', { headers: authHeaders({ Accept: 'text/event-stream' }), signal: stop.signal });
    if (r.status === 403) { lockedOut(); return; }
    if (!r.ok || !r.body || !String(r.headers.get('content-type')).startsWith('text/event-stream')) {
      link.noStream = true;
      disconnect();
      poll();
      return;
    }
    opened = true;
    hideLock();
    await readStream(r.body, stop.signal);
  } catch (_) {
    if (stop.signal.aborted) return;
  }
  if (stop.signal.aborted) return;
  disconnect();
  missStream();
  // The stream ended. That happens when the server stops, and for a moment on a restart.
  link.failures = opened ? 1 : link.failures + 1;
  if (opened) link.retry = RETRY_FIRST_MS;
  if (link.failures >= 2) setLink('lost');
  retryTimer = setTimeout(connect, link.retry);
  link.retry = Math.min(RETRY_LAST_MS, link.retry * 2);
}
async function readStream(body, signal) {
  const reader = body.getReader();
  signal.addEventListener('abort', () => { reader.cancel().catch(() => {}); }, { once: true });
  const decoder = new TextDecoder();
  let rest = '';
  for (;;) {
    const part = await reader.read();
    if (part.done) return;
    link.heard = Date.now();
    rest += decoder.decode(part.value, { stream: true });
    // Messages end with an empty line; a line that begins with a colon keeps the line open.
    let end;
    while ((end = rest.search(/\r?\n\r?\n/)) >= 0) {
      const block = rest.slice(0, end);
      rest = rest.slice(end).replace(/^\r?\n\r?\n/, '');
      readMessage(block);
    }
  }
}
function readMessage(block) {
  let name = 'message';
  const data = [];
  for (const line of block.split(/\r?\n/)) {
    if (line.startsWith('event:')) name = line.slice(6).trim();
    else if (line.startsWith('data:')) data.push(line.slice(5).replace(/^ /, ''));
  }
  if (!data.length) return;
  let value;
  try { value = JSON.parse(data.join('\n')); } catch (_) { return; }
  link.failures = 0;
  link.retry = RETRY_FIRST_MS;
  if (name === 'snapshot') { link.open = true; setLink('live'); }
  receive(name, value || {});
}

// Without a stream the status is read again and again and is all the page knows. With one it
// brings only the facts that make no event. The answer may have been on its way while an event
// arrived, and an approval that is asked for in that moment must not be lost again.
async function refreshStatus() {
  try {
    const d = await getJson('/api/local/status');
    if (!d) { if (getToken()) throw new Error('no status'); return; }
    link.heard = Date.now();
    link.failures = 0;
    hideLock();
    if (link.noStream || link.crowded) setLink('polling');
    else if (!link.stop) setLink('connecting');
    receive(link.open ? 'facts' : 'snapshot', { status: d });
  } catch (_) {
    link.failures++;
    if (!link.stop && link.failures >= 2) setLink('lost'); // one lost poll is not worth an alarm
  }
}
async function poll() {
  await refreshStatus();
  clearTimeout(pollTimer);
  if (getToken()) pollTimer = setTimeout(link.crowded && !document.hidden ? connect : poll, document.hidden ? HIDDEN_POLL_MS : (link.kind === 'lost' ? POLL_MS * 2 : POLL_MS));
}
// A tab that nobody looks at gives its stream back after a while and reads the status now and
// then instead, so that its title keeps counting the waiting approvals.
let hiddenTimer = 0;
document.addEventListener('visibilitychange', () => {
  clearTimeout(hiddenTimer);
  if (document.hidden) hiddenTimer = setTimeout(connect, HIDDEN_AFTER_MS);
  else if (!link.stop) connect();
});
