// DeskUse Browser Bridge: service worker.
//
// The DeskUse MCP server (deskuse.exe) sends requests through its native messaging host;
// this worker carries them out in tabs of the "DeskUse" tab group, in the background:
//
// * Clicks, keys and wheel events go to the page through the debugger (chrome.debugger),
//   so the page sees real input while the system mouse and the keyboard focus stay with
//   the person. While the debugger is attached, Chrome shows its "started debugging this
//   browser" bar; the debugger is detached after IDLE_DETACH_MS without a request.
// * Reading the page and filling in form fields use chrome.scripting in the extension's
//   isolated world (dom.js) and need no debugger.
// * Only tabs in a tab group titled "DeskUse" are touched. New tabs are opened there,
//   inactive. The person can drag a tab into or out of the group.
// * Cancel on Chrome's debugging bar, or Stop in the popup or in the page, stops everything until
//   the person presses Resume in the popup.
// * While the tab is in front, the page shows what DeskUse does there (live.js).
// * DeskUse (the server) takes every decision. This worker only checks that a request is for
//   a tab of the group, that the person has not stopped it, and that the tab, the frames and
//   the element at the point or with the focus are still what DeskUse checked (expect_origin /
//   expect_url / expect_frames / expect_element), right before it acts.
'use strict';

const HOST_NAME = 'com.deskuse.chrome_bridge';
const GROUP_TITLE = 'DeskUse';
const GROUP_COLOR = 'cyan';
const CDP_VERSION = '1.3';
const IDLE_DETACH_MS = 20000;
const LOAD_TIMEOUT_MS = 20000;
const SCREENSHOT_TIMEOUT_MS = 10000;
const LOG_LIMIT = 500;
// Version of the requests and answers between DeskUse and this extension. DeskUse refuses to
// work with an extension that reports a lower one (it would lack checks DeskUse relies on).
const BRIDGE_PROTOCOL = 3;

class BridgeError extends Error {
  constructor(code, message, more = {}) {
    super(message);
    this.code = code;
    Object.assign(this, more);
  }
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function withTimeout(promise, ms, makeError) {
  let timer;
  return Promise.race([
    promise,
    new Promise((_, reject) => {
      timer = setTimeout(() => reject(makeError()), ms);
    }),
  ]).finally(() => clearTimeout(timer));
}

// ---------------------------------------------------------------------------------------
// Stop / resume
// ---------------------------------------------------------------------------------------

const running = new Set(); // the Calls under way

// One request under way. Whatever attaches the debugger, sends input or changes a page asks
// `ensureLive` right before it. So a stop also ends what was already running, a tab dragged out
// of the group is left alone at once, and nothing is left over after the answer (a dialog that
// interrupts the typing, for example, ends the steps after it).
class Call {
  constructor(tabId) {
    this.tabId = Number(tabId);
    this.over = null;
    this.until = Infinity; // DeskUse gives up waiting then
    this.stops = stopMark; // see there
    this.shown = false; // the person was shown something about it (show)
  }

  end(error) {
    this.over = this.over || error;
  }

  ensureLive() {
    if (this.over) throw this.over;
  }
}

function endCalls(error, tabId) {
  for (const call of running) if (tabId === undefined || call.tabId === tabId) call.end(error);
}

// Another value after every stop. DeskUse checks a page with one request and acts with the next: a
// stop in between finds no call to end. So an answer that DeskUse acts on names the mark (`stops`),
// the request that acts brings it back (`expect_stops`), and nothing is done when it has changed.
// A new worker has a new mark: what was checked before it started is checked again.
let stopMark = crypto.randomUUID();

function checkNotStopped(params) {
  if (typeof params.expect_stops === 'string' && params.expect_stops !== stopMark) {
    throw new BridgeError('STOPPED', 'DeskUse was stopped, or its Chrome extension was restarted, after this call had begun. Nothing was done.');
  }
}

// This storage says whether DeskUse is stopped. live.js and dom.js run inside of web pages and could
// write to it as well: keep it to the extension's own pages, or a page that has broken out of its
// world could resume.
chrome.storage.local.setAccessLevel({ accessLevel: 'TRUSTED_CONTEXTS' }).catch(() => {});

let pausedCache = null;

async function isPaused() {
  if (pausedCache === null) {
    const stored = await chrome.storage.local.get('paused');
    // The person may have pressed Stop or Resume while it was read: that counts.
    if (pausedCache === null) pausedCache = !!stored.paused;
  }
  return pausedCache;
}

async function setPaused(paused) {
  pausedCache = !!paused;
  if (pausedCache) {
    stopMark = crypto.randomUUID();
    endCalls(pausedError());
    takeLayers('stopped');
  }
  await chrome.storage.local.set({ paused: pausedCache });
  if (pausedCache) await detachAll();
  updateBadge();
}

function pausedError() {
  return new BridgeError(
    'PAUSED',
    'The person stopped DeskUse in Chrome (Stop in the DeskUse extension, or Cancel on ' +
      "Chrome's debugging bar). Nothing can be done in the browser until they press Resume " +
      'in the DeskUse extension. Do not retry; tell the person.',
  );
}

function timeoutError() {
  return new BridgeError('TIMEOUT', 'The page did not react in time. What this call had not done by then was not done.');
}

async function ensureNotPaused() {
  if (await isPaused()) throw pausedError();
}

// ---------------------------------------------------------------------------------------
// Native messaging port
// ---------------------------------------------------------------------------------------

let port = null;
let reconnectTimer = null;
let reconnectDelay = 1000;
let lastPortError = '';

function connect() {
  if (port) return;
  clearTimeout(reconnectTimer);
  reconnectTimer = null;
  let p;
  try {
    p = chrome.runtime.connectNative(HOST_NAME);
  } catch (e) {
    lastPortError = String((e && e.message) || e);
    scheduleReconnect();
    return;
  }
  port = p;
  p.onMessage.addListener((msg) => {
    reconnectDelay = 1000;
    lastPortError = '';
    handleHostMessage(p, msg);
  });
  p.onDisconnect.addListener(() => {
    lastPortError = (chrome.runtime.lastError && chrome.runtime.lastError.message) || 'disconnected';
    if (port === p) port = null;
    // Nobody waits for the answers any more, and nobody could tell what was done.
    endCalls(new BridgeError('DISCONNECTED', 'DeskUse went away while this call was running.'));
    updateBadge();
    scheduleReconnect();
  });
  updateBadge();
}

function scheduleReconnect() {
  if (reconnectTimer) return;
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    connect();
  }, reconnectDelay);
  reconnectDelay = Math.min(reconnectDelay * 2, 60000);
}

async function handleHostMessage(p, msg) {
  if (!msg || typeof msg !== 'object' || msg.id === undefined) return;
  const { id, method, params, timeout_ms: timeoutMs } = msg;
  let reply;
  try {
    const result = await handle(method, params || {}, timeoutMs);
    reply = { id, ok: true, result: result === undefined ? null : result };
  } catch (e) {
    const code = (e && e.code) || 'ERROR';
    const message = String((e && e.message) || e);
    reply = { id, ok: false, error: { code, message, element: e && e.element } };
  }
  try {
    p.postMessage(reply);
  } catch (_) {
    // The host went away; the request is lost with it.
  }
}

// Requests that only ask, on the way to something else: not what the popup calls the last action.
const LOOKUPS = new Set([
  'hello', 'tabs_list', 'tab_info', 'resolve', 'screen_size', 'hit_test', 'ref_point', 'focused_info',
  'dialog_info', 'stop_all', 'reload_extension',
]);
// When the last one was, for the popup. Kept in memory only (storage.session is that, too, and
// outlives this worker): what is on disk says nothing about what DeskUse did.
let lastActionAt = 0;

function noteAction() {
  lastActionAt = Date.now();
  chrome.storage.session.set({ lastActionAt }).catch(() => {});
}

// Carry out one request. `timeoutMs`: how long DeskUse waits for the answer. By then it has told the
// model that the call failed, so nothing may be done after that.
async function handle(method, params, timeoutMs) {
  const handler = HANDLERS[method];
  if (!handler) throw new BridgeError('UNKNOWN_METHOD', `Unknown method "${method}".`);
  checkNotStopped(params);
  const call = new Call(params.tab_id);
  running.add(call);
  let timer;
  if (timeoutMs > 0) {
    call.until = Date.now() + timeoutMs;
    timer = setTimeout(() => call.end(timeoutError()), timeoutMs);
  }
  try {
    const result = await handler(params, call);
    if (NAMES_OPENED_TABS.has(method)) {
      const tabs = await takeOpenedTabs(call.tabId);
      if (tabs.length) result.opened_tabs = tabs;
    }
    if (!LOOKUPS.has(method)) noteAction();
    return result;
  } finally {
    clearTimeout(timer);
    // A call that was ended leaves nothing to show: the layer is on its way out.
    if (call.shown && !call.over && !LOOKUPS.has(method)) tell(call.tabId, { do: 'done' });
    running.delete(call);
    call.end(new BridgeError('CALL_OVER', 'This request has been answered.'));
  }
}

// ---------------------------------------------------------------------------------------
// The DeskUse tab group
// ---------------------------------------------------------------------------------------

async function groupIds() {
  const groups = await chrome.tabGroups.query({});
  return new Set(groups.filter((g) => g.title === GROUP_TITLE).map((g) => g.id));
}

async function groupTabs() {
  const ids = await groupIds();
  if (!ids.size) return [];
  const tabs = await chrome.tabs.query({});
  return tabs.filter((t) => ids.has(t.groupId));
}

function originOf(url) {
  try {
    return new URL(url).origin;
  } catch (_) {
    return '';
  }
}

function summary(tab) {
  return {
    tab_id: tab.id,
    title: tab.title || '',
    url: tab.url || tab.pendingUrl || '',
    active: !!tab.active,
    window_id: tab.windowId,
    status: tab.status || '',
  };
}

async function ownTab(tabId) {
  const id = Number(tabId);
  if (!Number.isInteger(id)) throw new BridgeError('BAD_PARAMS', `"${tabId}" is not a tab id.`);
  let tab;
  try {
    tab = await chrome.tabs.get(id);
  } catch (_) {
    throw new BridgeError('NO_TAB', `There is no tab ${id} (it may have been closed).`);
  }
  if (!(await groupIds()).has(tab.groupId)) throw notInGroupError(id);
  return tab;
}

function notInGroupError(id) {
  return new BridgeError(
    'TAB_NOT_IN_GROUP',
    `Tab ${id} is not in the "${GROUP_TITLE}" tab group. DeskUse only works in tabs it opened ` +
      `with chrome_open, or that the person dragged into that group.`,
  );
}

// Dragging a tab out of the group takes it back: let go of it at once, not only at the next
// request or when the debugger's idle time is over. Renaming the group does the same to all of
// its tabs.
async function releaseIfOut(tabId) {
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  if (!tab || (await groupIds()).has(tab.groupId)) return;
  endCalls(notInGroupError(tabId), tabId);
  takeLayer(tabId, 'end');
  await detach(tabId);
}

chrome.tabs.onUpdated.addListener((tabId, change) => {
  if (change.groupId !== undefined) releaseIfOut(tabId);
});

chrome.tabGroups.onUpdated.addListener(() => {
  // A call that is still attaching has no session yet.
  const used = [...sessions.keys(), ...layers.keys(), ...[...running].map((call) => call.tabId)];
  for (const tabId of new Set(used)) if (Number.isInteger(tabId)) releaseIfOut(tabId);
});

// The Rust side checks a tab's site before it acts; this refuses to act if the tab has
// moved to another site since: another origin for an http(s) page (expect_origin), any other
// address for any other page (expect_url). A navigation still under way counts too: the page it
// goes to must pass as well.
function checkExpected(tab, params) {
  if (hasMoved(tab, params)) throw anotherPageError();
}

function anotherPageError() {
  return new BridgeError('TAB_CHANGED', 'The tab now shows another site than when DeskUse checked it. Check the tab again.');
}

function hasMoved(tab, params) {
  // A tab on its first navigation has no committed address yet: only the one it goes to.
  const urls = [tab.url || tab.pendingUrl || ''];
  if (tab.url && tab.pendingUrl && tab.pendingUrl !== tab.url) urls.push(tab.pendingUrl);
  return (
    (params.expect_origin !== undefined && urls.some((u) => originOf(u) !== params.expect_origin)) ||
    (params.expect_url !== undefined && urls.some((u) => u !== params.expect_url))
  );
}

// Does the tab show the page that DeskUse has judged? Only if the request names one.
function showsJudgedPage(tab, params) {
  const named = params.expect_origin !== undefined || params.expect_url !== undefined;
  return named && !hasMoved(tab, params) && (params.expect_title === undefined || (tab.title || '') === params.expect_title);
}

// The same with the tab as it is now, and whether it is still in the group: right before input is
// sent.
async function recheckTab(tabId, params) {
  checkExpected(await ownTab(tabId), params);
}

async function addToGroup(tab) {
  const existing = (await chrome.tabGroups.query({ windowId: tab.windowId })).filter((g) => g.title === GROUP_TITLE);
  if (existing.length) {
    await chrome.tabs.group({ groupId: existing[0].id, tabIds: [tab.id] });
  } else {
    const groupId = await chrome.tabs.group({ createProperties: { windowId: tab.windowId }, tabIds: [tab.id] });
    await chrome.tabGroups.update(groupId, { title: GROUP_TITLE, color: GROUP_COLOR });
  }
}

// ---------------------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------------------

// Chrome reports a page when it replaces the old one ('loading') and when it has loaded
// ('complete'). A download or an answer without content replaces nothing and is not reported:
// after this long without a word, the tab's own state counts.
const NO_PAGE_MS = 150;

// The id of the document a tab shows; with `parsed`, once it is parsed. Undefined for a page that
// extensions may not look at, and when another document takes its place in the meantime.
async function documentIn(tabId, { parsed = false } = {}) {
  try {
    const [frame] = await chrome.scripting.executeScript({
      target: { tabId },
      injectImmediately: true,
      func: (wait) => !wait || document.readyState !== 'loading' || new Promise((resolve) => {
        document.addEventListener('DOMContentLoaded', () => resolve(true), { once: true });
      }),
      args: [parsed],
    });
    return frame && frame.result ? frame.documentId : undefined;
  } catch (_) {
    return undefined;
  }
}

// Follow a tab's loading by Chrome's own events. Made before the navigation starts, so that none
// is missed. `wait`: 'complete' (the page and what it embeds have loaded) or 'interactive' (the
// page is parsed: it can be read and used, while pictures, frames and late scripts still load).
// `isNew`: the tab was opened for this page. `until` answers the state the page has reached:
// 'interactive', 'complete', or 'loading' when the time is up.
async function watchLoad(tabId, wait, { isNew = false } = {}) {
  const early = wait === 'interactive';
  // What the tab shows now. It stays there until the new page's first bytes arrive, and must not
  // be taken for the new page. (A page behind a dialog does not answer.) In a new tab there is
  // none, and whatever is found there by now is the new page.
  const session = sessions.get(tabId);
  const old = early && !isNew && !(session && session.dialog) ? await documentIn(tabId) : undefined;
  let reported = false;
  let parsed = false;
  let asking = false;
  let stopped = false;
  let wake = () => {};
  const onUpdated = (id, change) => {
    if (id !== tabId || change.status === undefined) return;
    reported = true;
    wake();
  };
  chrome.tabs.onUpdated.addListener(onUpdated);

  const askDocument = async () => {
    asking = true;
    const shown = await documentIn(tabId, { parsed: true });
    asking = false;
    parsed = shown !== undefined && shown !== old;
    if (parsed) wake();
  };

  return {
    async until(timeoutMs) {
      const started = Date.now();
      while (!stopped) {
        const tab = await chrome.tabs.get(tabId).catch(() => null);
        if (!tab) throw new BridgeError('NO_TAB', 'The tab was closed.');
        const passed = Date.now() - started;
        // An event may still be about the page before: only the tab's own state decides.
        if (tab.status === 'complete' && !tab.pendingUrl && (reported || passed >= NO_PAGE_MS)) return 'complete';
        if (parsed) return 'interactive';
        if (passed >= timeoutMs) return 'loading';
        const next = new Promise((resolve) => { wake = resolve; });
        if (early && !asking && !tab.pendingUrl) askDocument();
        await Promise.race([next, sleep(Math.min(NO_PAGE_MS, timeoutMs - passed))]);
      }
      return 'loading';
    },
    stop() {
      stopped = true;
      chrome.tabs.onUpdated.removeListener(onUpdated);
      wake();
    },
  };
}

// Which tab is in front in each window, and which was before it, so that a tab that a DeskUse
// tab opens in front of the person's tab can be sent back behind it.
const frontTabs = new Map(); // windowId -> { current, previous }

chrome.tabs.onActivated.addListener(({ tabId, windowId }) => {
  const entry = frontTabs.get(windowId);
  if (entry && entry.current === tabId) return;
  frontTabs.set(windowId, { current: tabId, previous: entry ? entry.current : undefined });
});

chrome.tabs.query({ active: true }).then((tabs) => {
  for (const t of tabs) if (!frontTabs.has(t.windowId)) frontTabs.set(t.windowId, { current: t.id, previous: undefined });
});

// Tabs that DeskUse is opening itself (tab_create): no page opened those, and when the person
// brings one to the front it stays there. Chrome reports such a tab before it answers the call
// that has made it, or after that.
let creating = 0;
const madeHere = new Set(); // tab ids

chrome.tabs.onCreated.addListener((tab) => {
  noteOpenedIn(tab.windowId);
  if (creating || madeHere.has(tab.id)) return;
  // The new tab's onActivated can arrive before or after this event: take the tab that was
  // in front before the new one either way. Read it now, before any await.
  const entry = frontTabs.get(tab.windowId);
  const previous = entry ? (entry.current === tab.id ? entry.previous : entry.current) : undefined;
  const joined = joinsGroup(tab.id);
  noteOpenedTab(tab.id, joined);
  sendBehind(tab.id, previous, joined);
});

chrome.tabs.onRemoved.addListener((tabId) => {
  openedTabs.delete(tabId);
  madeHere.delete(tabId);
});

const debugLog = [];
function note(text) {
  debugLog.push(`${new Date().toISOString().slice(11, 23)} ${text}`);
  if (debugLog.length > 40) debugLog.shift();
}

async function retryTabEdit(fn) {
  // Right after a tab is created Chrome refuses tab edits for a moment ("Tabs cannot be
  // edited right now"): retry.
  let last;
  for (const wait of [0, 100, 200, 400, 800]) {
    await sleep(wait);
    try {
      return await fn();
    } catch (e) {
      last = e;
    }
  }
  throw last;
}

// A page in a DeskUse tab opened a tab (a link with target=_blank, window.open). Chrome puts
// such a tab into the opener's tab group, usually before it reports the tab. (The opener it
// reports is the tab that was in front, so it is not used.)
async function joinsGroup(tabId) {
  const ids = await groupIds();
  if (!ids.size) return false;
  for (const wait of [0, 50, 150, 300]) {
    if (wait) await sleep(wait);
    const tab = await chrome.tabs.get(tabId).catch(() => null);
    if (!tab) return false;
    if (ids.has(tab.groupId)) return true;
  }
  return false;
}

// Chrome may put a tab that a DeskUse page opened in front of the person's tab: send it behind.
async function sendBehind(tabId, previous, joined) {
  try {
    if (!(await joined)) return;
    note(`DeskUse tab opened ${tabId}; previous front ${previous}`);
    if (previous === undefined || previous === tabId) return;
    const before = await chrome.tabs.get(previous).catch(() => undefined);
    // A DeskUse tab was in front (the person is watching it): leave the new one in front.
    if (!before || (await groupIds()).has(before.groupId)) return;
    for (const wait of [0, 100, 300, 600]) {
      await sleep(wait);
      const now = await chrome.tabs.get(tabId);
      if (!now.active) continue;
      await retryTabEdit(() => chrome.tabs.update(previous, { active: true }));
      note(`put ${previous} back in front`);
      return;
    }
  } catch (e) {
    note(`adopt ${tabId} failed: ${(e && e.message) || e}`);
  }
}

// ---------------------------------------------------------------------------------------
// Tabs that pages open
//
// A click can open a tab at once, or a moment later (a page that asks its server first). An
// answer does not wait for what may never come: it names the tabs that are there, and the next
// answer about the same tab names the ones that came later.
// ---------------------------------------------------------------------------------------

// How long after an input a page can still open a tab: about as long as Chrome lets it.
const MAY_OPEN_MS = 5000;
// The answers DeskUse passes on to the model with the tabs they name.
const NAMES_OPENED_TABS = new Set([
  'click', 'type', 'key', 'scroll', 'form_input', 'dialog', 'evaluate', 'upload', 'navigate',
  'screenshot', 'read_page', 'find', 'get_text', 'console_log', 'network_log',
]);

let lastInput = { tabId: undefined, at: 0 };
const openedTabs = new Map(); // tab id -> [{ tabId, joined }], the tabs its page opened, not named yet
const openWaiters = new Map(); // tab id -> functions to call when its page opens a tab

// A new tab in the group was opened by the page that got the latest input.
function noteOpenedTab(tabId, joined) {
  const from = lastInput.tabId;
  if (from === undefined || Date.now() - lastInput.at > MAY_OPEN_MS) return;
  openedTabs.set(from, [...(openedTabs.get(from) || []), { tabId, joined }]);
  for (const wake of openWaiters.get(from) || []) wake();
}

// Wait until the page of `tabId` has opened a tab, or `ms` have passed.
async function tabOpened(tabId, ms) {
  if (openedTabs.has(tabId)) return;
  let wake;
  const opened = new Promise((resolve) => { wake = resolve; });
  const waiters = openWaiters.get(tabId) || new Set();
  openWaiters.set(tabId, waiters.add(wake));
  await Promise.race([opened, sleep(ms)]);
  waiters.delete(wake);
  if (!waiters.size) openWaiters.delete(tabId);
}

async function takeOpenedTabs(tabId) {
  const list = openedTabs.get(tabId);
  if (!list) return [];
  openedTabs.delete(tabId);
  const tabs = await Promise.all(list.map(async (o) => ((await o.joined) ? chrome.tabs.get(o.tabId).catch(() => null) : null)));
  // The person may have taken one back since: what it shows now is no business of DeskUse's.
  const ids = await groupIds();
  return tabs.filter((tab) => tab && ids.has(tab.groupId)).map(summary);
}

// ---------------------------------------------------------------------------------------
// Keyboard focus
//
// A click on a link that opens a new tab or window counts, for Chrome, as the person's own
// click, and Chrome then brings its window to the front: away from the app the person is
// using. If Chrome was not in front when DeskUse acted, and a DeskUse tab opened a tab or a
// window just before Chrome came to the front, give the front back: windows.update with
// focused false brings the next window in z-order (the person's) to the front.
// ---------------------------------------------------------------------------------------

let guardUntil = 0;
// Windows in which a tab or a window was created while the guard was armed, with the time.
const openedIn = new Map();
// Each window is given back at most once per action: Chrome hands the front to the next
// window in z-order, which can be another Chrome window.
let givenBack = new Set();

// Called before an input action. Chrome is asked at that moment whether one of its windows has
// the focus. Only if not (the person is in another app) is the guard armed: a tab or window
// that appears in the next moments then comes from the page, not from the person.
async function armFocusGuard() {
  let focused = false;
  try {
    const w = await chrome.windows.getLastFocused();
    focused = !!(w && w.focused);
  } catch (_) {
    focused = false;
  }
  if (!focused) {
    guardUntil = Date.now() + 2500;
    givenBack = new Set();
  }
}

function noteOpenedIn(windowId) {
  if (Date.now() < guardUntil && windowId !== undefined) openedIn.set(windowId, Date.now());
}

chrome.windows.onCreated.addListener((win) => noteOpenedIn(win.id));

chrome.windows.onFocusChanged.addListener(async (windowId) => {
  if (windowId === chrome.windows.WINDOW_ID_NONE) return;
  // The creation event may arrive just after the focus event.
  await sleep(60);
  const at = openedIn.get(windowId);
  if (at === undefined || Date.now() - at > 1500 || givenBack.has(windowId)) return;
  givenBack.add(windowId);
  try {
    await chrome.windows.update(windowId, { focused: false });
    note(`gave the front back from window ${windowId}`);
  } catch (e) {
    note(`could not give the front back: ${(e && e.message) || e}`);
  }
});

// ---------------------------------------------------------------------------------------
// Debugger sessions
// ---------------------------------------------------------------------------------------

const sessions = new Map(); // tabId -> { idleTimer, console: [], network: [], netIndex, tracking, frameSessions, ... }

// Frames of the tab that run in another process get a debugger session of their own (see
// "Frames from other sites"); so do frames inside those.
const AUTO_ATTACH = { autoAttach: true, waitForDebuggerOnStart: false, flatten: true, filter: [{ type: 'iframe' }] };

function cdp(tabId, method, params = {}) {
  return chrome.debugger.sendCommand({ tabId }, method, params);
}

// A debugger command that acts on the page. (Letting go of a button or a key goes through `cdp`:
// it must not stay down when the call ends in between.)
async function act(call, method, params) {
  call.ensureLive();
  lastInput = { tabId: call.tabId, at: Date.now() };
  return cdp(call.tabId, method, params);
}

// The same for a script of dom.js that acts on the page. A page that is busy runs it when it gets to
// it: too late, if DeskUse has given up by then.
async function actInPage(call, op, args) {
  call.ensureLive();
  lastInput = { tabId: call.tabId, at: Date.now() };
  return inPage(call.tabId, op, args, call.until);
}

// Chrome lets no extension debug a tab while the page shows a frame of another extension (a
// password manager's "save this login?" bar, for example): it detaches the debugger when such
// a frame appears and refuses to attach until it is gone. Reloading does not help when that
// extension shows its frame again on the next page.
const OTHER_EXTENSION_FRAME = /chrome-extension:\/\/ URL of different extension/i;
const OTHER_EXTENSION_FRAME_HELP =
  'Chrome does not let DeskUse act in this tab right now: another extension is showing a frame of its own inside the ' +
  'page (for example a password manager\'s "save this login?" bar or its autofill menu), and while that frame is there ' +
  'Chrome refuses the debugger that screenshots, clicks, typing, keys, scrolling, the console and the network log need. ' +
  'chrome_read_page, chrome_find, chrome_get_text and chrome_navigate still work. Ask the person to close that bar or ' +
  'menu in the tab (reloading usually brings it back), or open the address in a new tab with chrome_open; then try again.';

// The same cause while a call runs: Chrome takes the debugger away in the middle of it (the
// call's CDP command fails, or the session is gone when the next one is sent).
const LOST_DEBUGGER = /Detached while handling command|Debugger is not attached|The debugger is not attached to the tab/i;
const LOST_DEBUGGER_HELP =
  'Chrome detached DeskUse\'s debugger from this tab while the call was running, so the call did not finish and may ' +
  'have been carried out only in part. This happens when another extension shows a frame of its own inside the page ' +
  '(a password manager\'s autofill menu or "save this login?" bar, for example). Look at the page again ' +
  '(chrome_screenshot or chrome_read_page) before you repeat the action.';
// How often, and how long apart, a call waits for such a frame to go away again (an autofill
// menu closes when the focus moves on).
const OTHER_FRAME_TRIES = 4;
const OTHER_FRAME_WAIT_MS = 300;

function lostDebugger(e) {
  return LOST_DEBUGGER.test(String((e && e.message) || e));
}

// Is the debugger attached to the tab, and by this extension? (chrome.debugger.getTargets says of a
// tab only that some debugger is.) Chrome itself answers this command, however busy the page is.
async function attachedByUs(tabId) {
  return cdp(tabId, 'Target.getTargetInfo').then(() => true, () => false);
}

// Chrome keeps the debugger attached when this worker ends (an update, a crash), and a new worker
// knows nothing of it: the bar would stay, and Stop would let go of nothing. Detaching what another
// program is attached to fails, and changes nothing there.
async function detachUnknown() {
  const targets = await chrome.debugger.getTargets().catch(() => []);
  const tabs = targets.filter((t) => t.attached && t.tabId !== undefined && !sessions.has(t.tabId));
  await Promise.all(tabs.map((t) => chrome.debugger.detach({ tabId: t.tabId }).catch(() => {})));
}

const leftoversGone = detachUnknown();
const attaching = new Map(); // tabId -> the attaching under way

async function attach(call, tabId) {
  await leftoversGone;
  await ensureNotPaused();
  call.ensureLive();
  if (attaching.has(tabId)) {
    await attaching.get(tabId).catch(() => {});
    return attach(call, tabId);
  }
  let session = sessions.get(tabId);
  if (!session) {
    const made = openSession(call, tabId);
    attaching.set(tabId, made);
    try {
      session = await made;
    } finally {
      attaching.delete(tabId);
    }
  }
  touch(tabId);
  return session;
}

async function openSession(call, tabId) {
  for (let attempt = 1; ; attempt++) {
    try {
      await chrome.debugger.attach({ tabId }, CDP_VERSION);
      if (!sessions.size) barSince = Date.now();
      break;
    } catch (e) {
      const why = String((e && e.message) || e);
      if (!OTHER_EXTENSION_FRAME.test(why)) throw new BridgeError('ATTACH_FAILED', `Could not attach to the tab: ${why}`);
      if (attempt >= OTHER_FRAME_TRIES) throw new BridgeError('PAGE_UNREACHABLE', OTHER_EXTENSION_FRAME_HELP);
      await sleep(OTHER_FRAME_WAIT_MS);
      await ensureNotPaused();
      call.ensureLive();
    }
  }
  // A stop that came while Chrome was attaching found no session to end.
  if (call.over) {
    await chrome.debugger.detach({ tabId }).catch(() => {});
    throw call.over;
  }
  const session = {
    idleTimer: null, console: [], network: [], netIndex: new Map(),
    tracking: { console: false, network: false }, dialog: null, dialogWaiters: [],
    // frame id (= target id) of a frame in another process -> its debugger session id
    frameSessions: new Map(),
    // frame id of a frame in another process -> the id of the frame it is in
    frameParents: new Map(),
    worlds: new Map(), // frame id -> the world of its page's scripts, see pageWorld
  };
  sessions.set(tabId, session);
  // Chrome reports the frames that already run in other processes before it answers.
  try {
    await cdp(tabId, 'Target.setAutoAttach', AUTO_ATTACH);
  } catch (_) {
    // Frames in other processes are then reported as not looked into.
  }
  // Page events tell when the page opens an alert, confirm, prompt or "leave page?" dialog,
  // which blocks the page until it is answered.
  try {
    await cdp(tabId, 'Page.enable');
  } catch (_) {
    // Without it, dialogs are not seen; actions then time out instead.
  }
  // Let a tab that is not in front behave as if it had the focus (focus events,
  // document.hasFocus(), caret).
  try {
    await cdp(tabId, 'Emulation.setFocusEmulationEnabled', { enabled: true });
  } catch (_) {
    // Not essential.
  }
  updateBadge();
  return session;
}

function touch(tabId) {
  const session = sessions.get(tabId);
  if (!session) return;
  clearTimeout(session.idleTimer);
  session.idleTimer = setTimeout(() => {
    // A dialog that waits for an answer (maybe for the person's approval) needs the debugger
    // to answer it: keep it attached until then.
    if (session.dialog) touch(tabId);
    else detach(tabId);
  }, IDLE_DETACH_MS);
}

async function detach(tabId) {
  const session = sessions.get(tabId);
  if (!session) return;
  clearTimeout(session.idleTimer);
  sessions.delete(tabId);
  takeLayer(tabId, 'end');
  try {
    await cdp(tabId, 'Emulation.setFocusEmulationEnabled', { enabled: false });
  } catch (_) {
    // The tab may be gone.
  }
  try {
    await chrome.debugger.detach({ tabId });
  } catch (_) {
    // Already detached.
  }
  updateBadge();
}

async function detachAll() {
  await Promise.all([...sessions.keys()].map((tabId) => detach(tabId)));
  await detachUnknown();
}

// Forget a tab's session that Chrome ended (onDetach does the same when it is told).
async function forgetIfDetached(tabId, session) {
  if (sessions.get(tabId) !== session) return;
  if (await attachedByUs(tabId)) return;
  clearTimeout(session.idleTimer);
  sessions.delete(tabId);
  updateBadge();
}

// Run `fn` with the debugger attached to the tab. `repeatable`: fn only looks (a screenshot,
// the element at a point, the logs), so when Chrome takes the debugger away in the middle, it
// is attached again and fn runs once more. An action is not repeated: part of it may have
// reached the page already, and the caller is told so.
async function withDebugger(call, tabId, fn, { repeatable = false } = {}) {
  for (let attempt = 1; ; attempt++) {
    const session = await attach(call, tabId);
    ensureNoDialog(session);
    try {
      return await fn();
    } catch (e) {
      if (!lostDebugger(e)) throw e;
      await sleep(50);
      await forgetIfDetached(tabId, session);
      // A stop, or Cancel on Chrome's debugging bar, ends it the same way: say that instead.
      await ensureNotPaused();
      call.ensureLive();
      if (!repeatable || attempt >= 3) throw new BridgeError('DETACHED', LOST_DEBUGGER_HELP);
      await sleep(OTHER_FRAME_WAIT_MS);
    } finally {
      touch(tabId);
    }
  }
}

function dialogError(dialog) {
  return new BridgeError(
    'DIALOG_OPEN',
    `The page shows a ${dialog.type} dialog: "${dialog.message.slice(0, 300)}". The page is blocked until ` +
      'it is answered: use chrome_dialog (accept true or false).',
  );
}

function ensureNoDialog(session) {
  if (session && session.dialog) throw dialogError(session.dialog);
}

// Run an action that may make the page open a dialog. Input and scripts wait while a dialog
// is open, so the action's own answer would never come: return when the dialog opens.
async function untilDialog(tabId, promise) {
  const session = sessions.get(tabId);
  if (!session) return { value: await promise };
  let wake;
  const opened = new Promise((resolve) => {
    wake = resolve;
    session.dialogWaiters.push(resolve);
  });
  try {
    return await Promise.race([promise.then((value) => ({ value })), opened.then((dialog) => ({ dialog }))]);
  } finally {
    const i = session.dialogWaiters.indexOf(wake);
    if (i >= 0) session.dialogWaiters.splice(i, 1);
    promise.catch(() => {});
  }
}

// Page reads through chrome.scripting also wait while a dialog is open.
function checkNoDialogFor(tabId) {
  ensureNoDialog(sessions.get(tabId));
}

chrome.debugger.onDetach.addListener((source, reason) => {
  if (source.tabId === undefined) return;
  // A frame's own session ended (not seen in Chromium 145, which reports it as an event): the
  // tab's session goes on.
  if (source.sessionId) {
    const tabSession = sessions.get(source.tabId);
    if (tabSession) {
      for (const [frameId, sessionId] of tabSession.frameSessions) {
        if (sessionId === source.sessionId) {
          tabSession.frameSessions.delete(frameId);
          tabSession.frameParents.delete(frameId);
        }
      }
    }
    return;
  }
  const session = sessions.get(source.tabId);
  if (session) {
    clearTimeout(session.idleTimer);
    sessions.delete(source.tabId);
  }
  // The person pressed Cancel on Chrome's debugging bar: that means stop.
  if (reason === 'canceled_by_user') setPaused(true);
  else takeLayer(source.tabId, 'end');
  updateBadge();
});

function remoteText(arg) {
  if (!arg) return '';
  if (arg.value !== undefined) return typeof arg.value === 'string' ? arg.value : JSON.stringify(arg.value);
  return arg.description || arg.unserializableValue || arg.type || '';
}

function pushCapped(list, item, onDrop) {
  list.push(item);
  while (list.length > LOG_LIMIT) {
    const dropped = list.shift();
    if (onDrop) onDrop(dropped);
  }
}

chrome.debugger.onEvent.addListener((source, method, params) => {
  const session = sessions.get(source.tabId);
  if (!session) return;
  const now = Date.now();
  if (method === 'Target.attachedToTarget') {
    const info = params.targetInfo || {};
    if (info.type === 'iframe' && params.sessionId) {
      session.frameSessions.set(info.targetId, params.sessionId);
      session.frameParents.set(info.targetId, info.parentFrameId || '');
      chrome.debugger
        .sendCommand({ tabId: source.tabId, sessionId: params.sessionId }, 'Target.setAutoAttach', AUTO_ATTACH)
        .catch(() => {});
    }
    return;
  }
  if (method === 'Target.detachedFromTarget') {
    for (const [frameId, sessionId] of session.frameSessions) {
      if (sessionId === params.sessionId) {
        session.frameSessions.delete(frameId);
        session.frameParents.delete(frameId);
      }
    }
    return;
  }
  // Everything below is about the tab's own page.
  if (source.sessionId) return;
  if (method === 'Page.javascriptDialogOpening') {
    session.dialog = { type: params.type, message: params.message || '', default_prompt: params.defaultPrompt || '', url: params.url || '' };
    for (const wake of session.dialogWaiters.splice(0)) wake(session.dialog);
    return;
  }
  if (method === 'Page.javascriptDialogClosed') {
    session.dialog = null;
    releaseHolds(source.tabId);
    return;
  }
  if (method === 'Page.frameNavigated') {
    session.worlds.delete(params.frame.id);
    return;
  }
  if (method === 'Runtime.executionContextCreated') {
    const { uniqueId, auxData } = params.context;
    if (auxData && auxData.isDefault) session.worlds.set(auxData.frameId, uniqueId);
    return;
  }
  if (session.tracking.console) {
    if (method === 'Runtime.consoleAPICalled') {
      const frame = params.stackTrace && params.stackTrace.callFrames && params.stackTrace.callFrames[0];
      pushCapped(session.console, {
        time: now,
        level: params.type,
        text: (params.args || []).map(remoteText).join(' '),
        source: frame ? `${frame.url}:${frame.lineNumber + 1}` : '',
      });
      return;
    }
    if (method === 'Runtime.exceptionThrown') {
      const d = params.exceptionDetails || {};
      pushCapped(session.console, {
        time: now,
        level: 'exception',
        text: (d.exception && d.exception.description) || d.text || '',
        source: d.url ? `${d.url}:${(d.lineNumber || 0) + 1}` : '',
      });
      return;
    }
    if (method === 'Log.entryAdded') {
      const e = params.entry || {};
      pushCapped(session.console, { time: now, level: e.level, text: e.text || '', source: e.url || e.source || '' });
      return;
    }
  }
  if (session.tracking.network) {
    if (method === 'Network.requestWillBeSent') {
      const record = {
        time: now,
        method: params.request.method,
        url: params.request.url,
        type: params.type || '',
        status: null,
      };
      session.netIndex.set(params.requestId, record);
      pushCapped(session.network, record, (dropped) => {
        for (const [key, value] of session.netIndex) {
          if (value === dropped) session.netIndex.delete(key);
        }
      });
    } else if (method === 'Network.responseReceived') {
      const record = session.netIndex.get(params.requestId);
      if (record) {
        record.status = params.response.status;
        record.mime_type = params.response.mimeType;
      }
    } else if (method === 'Network.loadingFailed') {
      const record = session.netIndex.get(params.requestId);
      if (record) record.failed = params.errorText || 'failed';
    }
  }
});

// ---------------------------------------------------------------------------------------
// Page helpers (dom.js in the isolated world)
// ---------------------------------------------------------------------------------------

// VERSION of the dom.js that belongs to this file. A page keeps the copy it was given for as long
// as it lives, also when the extension is reloaded with new files.
const DOM_VERSION = 5;

// Run dom.js's `op` in the extension's world of the main frame. The file is sent only to a page
// that does not have it yet. `until`: do nothing after that time.
async function inPage(tabId, op, args = {}, until = Infinity) {
  checkNoDialogFor(tabId);
  const run = async () => {
    const [frame] = await chrome.scripting.executeScript({
      target: { tabId },
      func: async (version, name, a, limit) => {
        const dom = globalThis.__deskuseDom;
        if (limit !== null && Date.now() >= limit) return { late: true };
        return dom && dom.version === version ? { result: await dom[name](a) } : { missing: true };
      },
      args: [DOM_VERSION, op, args, Number.isFinite(until) ? until : null],
    });
    return (frame && frame.result) || {};
  };
  try {
    let answer = await run();
    if (answer.missing) {
      await chrome.scripting.executeScript({ target: { tabId }, files: ['dom.js'] });
      answer = await run();
      if (answer.missing) throw new Error('dom.js did not load');
    }
    if (answer.late) throw timeoutError();
    const { result } = answer;
    if (result && result.error) throw new BridgeError(result.error, result.message || result.error);
    return result;
  } catch (e) {
    if (e instanceof BridgeError) throw e;
    throw new BridgeError('PAGE_UNREACHABLE', `Cannot read this page: ${(e && e.message) || e}`);
  }
}

// ---------------------------------------------------------------------------------------
// What the person sees in the page
//
// live.js draws in the page what DeskUse does there: see its head comment. This side tells it.
//
// * Only in a tab of the group that is in front, in a window that is not minimized. (Chrome is
//   asked. document.visibilityState does not tell: while the debugger is attached, it is
//   "visible" in every tab.) And only after the request has passed the checks of the page.
// * Nothing waits for it: `tell` puts a cue into the tab's list and returns. While a cue is on its
//   way, the ones that follow are collected and go together.
// * A screenshot never shows it: see withoutLayer.
// ---------------------------------------------------------------------------------------

// VERSION of the live.js that belongs to this file.
const LIVE_VERSION = 2;
// The cues that end it: DeskUse lets go of the tab, or the person has stopped it.
const BYE = new Set(['end', 'stopped']);
// How long a page counts as one that DeskUse works in after the last request: one that it only reads,
// and one that it is attached to (it lets go of that one itself, a little earlier).
const READING_MS = 12000;
const ATTACHED_MS = 25000;

// tabId -> { cues, sending, shown, captures, holds, at, acted, told }: the cues to send, the sending
// under way, whether the page has a layer, the screenshots under way, the holds of screenshots that
// are over, where the pointer is, whether DeskUse has acted there or only looked, and when the last
// cue about a request came.
const layers = new Map();

function layerOf(tabId) {
  let layer = layers.get(tabId);
  if (!layer) {
    layer = { cues: [], sending: null, shown: false, captures: 0, holds: new Set(), at: null, acted: false, told: 0 };
    layers.set(tabId, layer);
  }
  return layer;
}

function tell(tabId, cue) {
  const layer = layerOf(tabId);
  if (Number.isFinite(cue.x) && Number.isFinite(cue.y)) layer.at = { x: cue.x, y: cue.y };
  if (cue.do !== 'done' && cue.do !== 'look' && cue.do !== 'show') layer.acted = true;
  const now = Date.now();
  if (cue.do !== 'show') layer.told = now;
  layer.cues.push({ ...cue, sent: now });
  sendCues(tabId, layer);
}

// A cue about a request, once the request has passed the checks of its page.
function show(call, cue) {
  if (call.over) return;
  call.shown = true;
  tell(call.tabId, cue);
}

function sendCues(tabId, layer) {
  if (layer.sending || layer.captures || !layer.cues.length) return;
  layer.sending = deliverCues(tabId, layer).catch(() => {
    // The page cannot be reached, or the tab is gone. The next cue tries again.
    layer.cues.length = 0;
  }).then(() => {
    layer.sending = null;
    sendCues(tabId, layer);
  });
}

async function deliverCues(tabId, layer) {
  const allowed = !(await isPaused()) && (await isInFront(tabId));
  // A screenshot has begun in the meantime: the cues wait until it is done.
  if (layer.captures) return;
  const cues = layer.cues.splice(0);
  const last = cues[cues.length - 1];
  if (allowed && !BYE.has(last.do)) {
    layer.shown = await playCues(tabId, cues.map((cue) => ({ ...cue, attached: sessions.has(tabId) })), true);
  } else if (layer.shown) {
    layer.shown = false;
    await playCues(tabId, [BYE.has(last.do) ? last : { do: 'end' }], false);
  }
}

async function isInFront(tabId) {
  const tab = await chrome.tabs.get(tabId);
  if (!tab.active || !(await groupIds()).has(tab.groupId)) return false;
  return (await chrome.windows.get(tab.windowId)).state !== 'minimized';
}

async function playCues(tabId, cues, mayLoad) {
  const run = async () => {
    const [frame] = await chrome.scripting.executeScript({
      target: { tabId },
      injectImmediately: true,
      func: (version, list) => {
        const live = globalThis.__deskuseLive;
        if (!live || live.version !== version) return false;
        live.play(list);
        return true;
      },
      args: [LIVE_VERSION, cues],
    });
    return !!frame && frame.result === true;
  };
  if (await run()) return true;
  if (!mayLoad) return false;
  await chrome.scripting.executeScript({ target: { tabId }, files: ['live.js'], injectImmediately: true });
  return run();
}

// Take the layer away: 'end', or 'stopped' to say so first.
function takeLayer(tabId, how) {
  const layer = layers.get(tabId);
  if (!layer) return;
  layer.at = null;
  layer.acted = false;
  layer.told = 0;
  // What was still to be shown is over. Letting go of the tab is part of a stop, which the page
  // still has to say.
  const stopped = how === 'stopped' || layer.cues.some((cue) => cue.do === 'stopped');
  layer.cues = layer.shown || layer.sending ? [{ do: stopped ? 'stopped' : 'end' }] : [];
  sendCues(tabId, layer);
}

function takeLayers(how) {
  for (const tabId of layers.keys()) takeLayer(tabId, how);
}

// DeskUse works in this tab: attached, or it read the page a moment ago.
function worksIn(tabId) {
  const layer = layers.get(tabId);
  return sessions.has(tabId) || (!!layer && Date.now() - layer.told < READING_MS);
}

// The layer comes back for what is left of that time. A page that loads itself anew again and again,
// or a person who goes from page to page there, does not make it longer.
function showAgain(tabId) {
  if (!worksIn(tabId)) return;
  const { at, acted, told } = layerOf(tabId);
  const left = told + (sessions.has(tabId) ? ATTACHED_MS : READING_MS) - Date.now();
  tell(tabId, { do: 'show', at, acted, lease: Math.max(left, 1000) });
}

// Another page in the tab: the layer went with the old one, and so did its holds.
chrome.tabs.onUpdated.addListener((tabId, change) => {
  if (change.status === 'loading' && layers.has(tabId)) layers.get(tabId).holds.clear();
  if (change.status !== undefined) showAgain(tabId);
});

// The person looks at another tab.
chrome.tabs.onActivated.addListener(({ tabId }) => {
  for (const [id, layer] of layers) {
    if (id !== tabId && layer.shown) isInFront(id).then((front) => { if (!front) takeLayer(id, 'end'); }, () => {});
  }
  showAgain(tabId);
});

chrome.tabs.onRemoved.addListener((tabId) => layers.delete(tabId));

// Run `fn`, which takes a screenshot, while the page holds the layer back. No cue goes to the page
// until it is done, and one that is on its way arrives first. `fn` gets `hold`: the look at the page
// that it needs anyway (dom.js's screenInfo), which also holds the layer back, and says so. If it
// does not, there is no screenshot. `fn` calls it again after every step that can take long.
async function withoutLayer(tabId, fn) {
  const layer = layerOf(tabId);
  const token = crypto.randomUUID();
  let heldAt = 0;
  const hold = async () => {
    const started = performance.now();
    const info = await inPage(tabId, 'screenInfo', { hold: token });
    if (!info || info.held !== true) {
      throw new BridgeError('LAYER_SHOWS', 'DeskUse could not hide its own pointer in the page, so no screenshot was taken. Try again.');
    }
    heldAt = started;
    return info;
  };
  layer.captures++;
  try {
    checkNoDialogFor(tabId);
    if (layer.sending) await untilDialog(tabId, layer.sending);
    const result = await fn(hold);
    // The page ends a hold by itself after a while, should this worker be gone.
    if (performance.now() - heldAt > HOLD_LIMIT_MS) {
      throw new BridgeError('SCREENSHOT_TIMEOUT', 'The screenshot took too long. Try again.');
    }
    return result;
  } finally {
    layer.captures--;
    layer.holds.add(token);
    releaseHolds(tabId);
    sendCues(tabId, layer);
  }
}

// The layer comes back once the page has let go of every hold. A page cannot be reached while it
// shows a dialog, which may be what ended the screenshot: then it is told when the dialog closes.
function releaseHolds(tabId) {
  const layer = layers.get(tabId);
  if (!layer) return;
  for (const token of layer.holds) {
    inPage(tabId, 'releaseLayer', { token }).then(() => layer.holds.delete(token), () => {});
  }
}

// A little less than HOLD_MS in dom.js.
const HOLD_LIMIT_MS = 19000;

// The name of an element, for the pill: what the page itself shows on it.
function shortName(element) {
  if (!element || element.name_is_text || !element.name) return '';
  return element.name.length > 40 ? `${element.name.slice(0, 39).trimEnd()}\u2026` : element.name;
}

// ---------------------------------------------------------------------------------------
// Frames from other sites
//
// dom.js in the extension's world of the main frame sees the page and its frames of the same
// origin. A frame of another origin is closed to it, yet a click or a key can land in one (a
// payment form, a sign-in box). For the element at a point, the focused element and the
// password fields of a screenshot, DeskUse looks into such frames with the debugger:
//
// * Frames that run in another process get a debugger session of their own (AUTO_ATTACH);
//   the others are reached through their parent's session.
// * dom.js runs again in a private world that the debugger makes in each frame
//   (Page.createIsolatedWorld): the page's scripts, in any frame, cannot reach into it or
//   change what it reports. It hands the frame element it stopped at to the debugger as an
//   object (DOM.describeNode gives the frame's id): the page cannot point DeskUse at another
//   frame. No message passes between frames.
// * A closed shadow root hides nothing: the extension's world opens such roots itself
//   (chrome.dom), and the debugger's worlds are handed the ones they need (lookInWorld).
// * Each frame's address is the one that frame's own document reports (not its src, which
//   goes stale when the frame navigates), read in the same task as the element.
// * Where the frame is drawn comes from Chrome's layout (DOM.getBoxModel). It must be an
//   upright rectangle where dom.js put it and exactly the size of the frame's viewport, or the
//   point cannot be mapped into the frame (rotated, scaled, zoomed).
//
// Anything else (the frame does not answer in time, refuses the world, is still loading or
// is nested deeper than MAX_FRAME_DEPTH) makes the frame "unresolved": it is reported as the
// frame element with frame_unresolved, never guessed. DeskUse then refuses to type there and
// asks before a click; screenshots black such a frame out if it shows a web page.
//
// Description of an element inside such frames: dom.js's fields (without a ref, which would
// mean nothing to the model) plus `frames`, the addresses of the frames of other origins
// around it, outermost first. An unresolved frame: its element's description plus
// frame_unresolved, frame_src (its src, absolute) and frame_url (its own address, when it could
// be read).
// ---------------------------------------------------------------------------------------

const WORLD_NAME = 'deskuse';
const MAX_FRAME_DEPTH = 4;
// Longest wait for one debugger command while looking into frames, and for a whole lookup.
const FRAME_STEP_MS = 1500;
const FRAME_LOOKUP_MS = 4000;
// A frame that has just moved to another process gets its session a moment later.
const FRAME_ATTACH_WAIT_MS = 400;
// Frames a screenshot looks into, and how long it may take; frames beyond are blacked out.
const MAX_SCREEN_FRAMES = 32;
const SCREEN_FRAMES_MS = 4000;
// CSS pixels of difference between Chrome's layout and dom.js that count as the same place.
const GEOMETRY_SLACK = 1.5;

let domSource = null;

async function domScript() {
  if (domSource === null) domSource = await (await fetch(chrome.runtime.getURL('dom.js'))).text();
  return domSource;
}

let slotCount = 0;
const newSlot = () => `s${++slotCount}`;

function frameCommand(target, method, params, deadline) {
  const ms = Math.max(50, Math.min(FRAME_STEP_MS, deadline - Date.now()));
  return withTimeout(
    chrome.debugger.sendCommand(target, method, params || {}),
    ms,
    () => new BridgeError('FRAME_TIMEOUT', `${method} did not answer in time`),
  );
}

async function worldIn(target, frameId, deadline) {
  const world = await frameCommand(target, 'Page.createIsolatedWorld', { frameId, worldName: WORLD_NAME }, deadline);
  return world.executionContextId;
}

// Run dom.js's `op` in a frame's private world (op null: nothing but the frame's address).
async function runInWorld(target, contextId, op, args, deadline) {
  const call = op ? `api[${JSON.stringify(op)}](${JSON.stringify(args || {})})` : 'null';
  const look =
    `(() => { const api = globalThis.__deskuseDom; if (!api || api.version !== ${DOM_VERSION}) return { missing: true }; ` +
    `return { href: location.href, inner: [innerWidth, innerHeight], ` +
    `pdf: document.contentType === 'application/pdf', result: ${call} }; })()`;
  const evaluate = async (expression) => {
    const res = await frameCommand(target, 'Runtime.evaluate', { expression, contextId, returnByValue: true, silent: true }, deadline);
    const value = res && !res.exceptionDetails && res.result && res.result.value;
    if (!value || typeof value !== 'object') throw new BridgeError('FRAME_SCRIPT', 'dom.js failed in a frame');
    return value;
  };
  let value = await evaluate(look);
  // The first look into this frame: the world has no dom.js yet.
  if (value.missing) value = await evaluate(`${await domScript()}\n;${look}`);
  if (value.missing) throw new BridgeError('FRAME_SCRIPT', 'dom.js did not load in a frame');
  return value;
}

// The frame element that dom.js kept under `slot` (index: one of a list), as a debugger object.
async function slotObject(target, contextId, slot, index, deadline) {
  const expression = `globalThis.__deskuseDom.take(${JSON.stringify(slot)}, ${Number.isInteger(index) ? index : 'null'})`;
  const res = await frameCommand(target, 'Runtime.evaluate', { expression, contextId, silent: true }, deadline);
  const obj = res && res.result;
  if (!obj || !obj.objectId || obj.subtype !== 'node') throw new BridgeError('FRAME_GONE', 'the frame element is gone');
  return obj.objectId;
}

// dom.js in a debugger world cannot open a closed shadow root by itself (chrome.dom exists only
// in the extension's own world), and a page could hide a frame or a field in one. So:
// * hitTest and focused: the innermost element dom.js reached (kept under `<slot>i`) is asked
//   about with the debugger; a closed shadow root there is handed to the world and dom.js runs
//   again, up to MAX_CLOSED_ROOTS times.
// * screenInfo in the main frame: first the elements of the frames Chrome knows below it are
//   handed to the world, with the closed shadow roots around them, so that no frame is hidden
//   from it (its password fields come from the extension's world, which sees them all).
// * screenInfo in a frame of another origin: first every closed shadow root of its document is
//   handed to the world (frames and password fields alike), up to MAX_DOCUMENT_ROOTS.
// Over a limit, or out of time, the frame is not looked into.
const MAX_CLOSED_ROOTS = 16;
const MAX_FRAME_OWNERS = 200;
const MAX_DOCUMENT_ROOTS = 64;

// Hand the node `backendNodeId` to dom.js's `fn` in the world (dom.js must be loaded there);
// true if fn answers true. A node the world cannot have (gone, or in a document of another
// origin) is a plain debugger error; anything else is a BridgeError.
async function handOver(target, contextId, backendNodeId, fn, deadline) {
  const resolved = await frameCommand(target, 'DOM.resolveNode', { backendNodeId, executionContextId: contextId }, deadline);
  const objectId = resolved && resolved.object && resolved.object.objectId;
  if (!objectId) throw new Error('the node could not be resolved');
  try {
    const res = await frameCommand(target, 'Runtime.callFunctionOn', {
      objectId,
      functionDeclaration: `function () { return globalThis.__deskuseDom.${fn}(this); }`,
      returnByValue: true,
      silent: true,
    }, deadline);
    if (!res || res.exceptionDetails) throw new BridgeError('FRAME_SCRIPT', `dom.js ${fn} failed in a frame`);
    return !!(res.result && res.result.value === true);
  } finally {
    chrome.debugger.sendCommand(target, 'Runtime.releaseObject', { objectId }).catch(() => {});
  }
}

// The closed shadow root of the innermost element dom.js reached, handed to the world. True if
// the world did not know it yet: dom.js must then run again.
async function adoptRootAt(target, contextId, slot, deadline) {
  const res = await frameCommand(target, 'Runtime.evaluate', {
    expression: `globalThis.__deskuseDom.take(${JSON.stringify(slot)}, null)`, contextId, silent: true,
  }, deadline);
  const obj = res && res.result;
  if (!obj || !obj.objectId) return false;
  let node = null;
  try {
    if (obj.subtype !== 'node') return false;
    node = (await frameCommand(target, 'DOM.describeNode', { objectId: obj.objectId, depth: 0, pierce: true }, deadline)).node;
  } finally {
    chrome.debugger.sendCommand(target, 'Runtime.releaseObject', { objectId: obj.objectId }).catch(() => {});
  }
  const root = ((node && node.shadowRoots) || []).find((r) => r.shadowRootType === 'closed');
  return root ? handOver(target, contextId, root.backendNodeId, 'adoptRoot', deadline) : false;
}

// The elements of the frames Chrome knows below `frame` in its process, and of the frames in
// other processes whose parent is one of those (or `frame`), handed to the frame's world.
async function adoptFrameOwners(tabId, frame, contextId, deadline) {
  const session = sessions.get(tabId);
  const tree = await frameCommand(frame.target, 'Page.getFrameTree', {}, deadline);
  const below = new Set();
  const stack = [[tree.frameTree, false]];
  while (stack.length) {
    const [node, inside] = stack.pop();
    const id = node.frame && node.frame.id;
    if (inside) below.add(id);
    for (const child of node.childFrames || []) stack.push([child, inside || id === frame.frameId]);
  }
  const ids = [...below];
  for (const [id, parent] of session ? session.frameParents : []) {
    if (parent === frame.frameId || below.has(parent)) ids.push(id);
  }
  if (ids.length > MAX_FRAME_OWNERS) throw new BridgeError('FRAME_SCRIPT', 'too many frames');
  await Promise.all(ids.map(async (frameId) => {
    try {
      const owner = await frameCommand(frame.target, 'DOM.getFrameOwner', { frameId }, deadline);
      if (owner && owner.backendNodeId) await handOver(frame.target, contextId, owner.backendNodeId, 'adoptOwner', deadline);
    } catch (e) {
      // A frame that has just gone, or whose element is in a document of another origin (it is
      // handed over when that document is looked at): nothing to do. Running out of time or a
      // failure of dom.js is another matter: the frame is then not looked into.
      if (e instanceof BridgeError) throw e;
    }
  }));
}

// Every closed shadow root of a frame's document (and of the documents of its frames in the
// same process), handed to the frame's world.
async function adoptDocumentRoots(target, contextId, deadline) {
  const doc = await frameCommand(target, 'Runtime.evaluate', { expression: 'document', contextId, silent: true }, deadline);
  const objectId = doc && doc.result && doc.result.objectId;
  if (!objectId) throw new BridgeError('FRAME_SCRIPT', 'the frame has no document');
  let tree = null;
  try {
    tree = (await frameCommand(target, 'DOM.describeNode', { objectId, depth: -1, pierce: true }, deadline)).node;
  } finally {
    chrome.debugger.sendCommand(target, 'Runtime.releaseObject', { objectId }).catch(() => {});
  }
  const ids = [];
  const stack = [tree];
  while (stack.length) {
    const node = stack.pop();
    if (!node) continue;
    for (const root of node.shadowRoots || []) {
      if (root.shadowRootType === 'closed') ids.push(root.backendNodeId);
      stack.push(root);
    }
    for (const child of node.children || []) stack.push(child);
    if (node.contentDocument) stack.push(node.contentDocument);
  }
  if (ids.length > MAX_DOCUMENT_ROOTS) throw new BridgeError('FRAME_SCRIPT', 'too many closed shadow roots');
  await Promise.all(ids.map(async (backendNodeId) => {
    try {
      await handOver(target, contextId, backendNodeId, 'adoptRoot', deadline);
    } catch (e) {
      // A root in a document of another origin in the same process: handed over when that
      // document is looked at. Running out of time or a failure of dom.js: the frame is not
      // looked into.
      if (e instanceof BridgeError) throw e;
    }
  }));
}

// runInWorld for dom.js's `op` in a frame being looked at, with the closed shadow roots it needs.
async function lookInWorld(tabId, frame, contextId, op, args, deadline) {
  if (op === 'screenInfo') {
    // dom.js must be in the world to be handed anything.
    await runInWorld(frame.target, contextId, null, null, deadline);
    if (frame.depth > 0) await adoptDocumentRoots(frame.target, contextId, deadline);
    else await adoptFrameOwners(tabId, frame, contextId, deadline);
  }
  for (let pass = 1; ; pass++) {
    const out = await runInWorld(frame.target, contextId, op, args, deadline);
    if (op !== 'hitTest' && op !== 'focused') return out;
    if (!(await adoptRootAt(frame.target, contextId, `${frame.slot}i`, deadline))) return out;
    if (pass >= MAX_CLOSED_ROOTS) throw new BridgeError('FRAME_SCRIPT', 'too many closed shadow roots');
  }
}

async function waitForFrameSession(session, frameId, ms) {
  const until = Date.now() + ms;
  for (;;) {
    const id = session.frameSessions.get(frameId);
    if (id || Date.now() >= until) return id || null;
    await sleep(50);
  }
}

// Is Chrome's content quad of a frame element an upright rectangle at `box` (dom.js's content
// box, in the parent frame's viewport, which sits at rootOff in the session's coordinates)?
function uprightAt(quad, rootOff, box) {
  if (!Array.isArray(quad) || quad.length !== 8 || !Array.isArray(box)) return false;
  const [x1, y1, x2, y2, x3, y3, x4, y4] = quad;
  const near = (a, b, slack) => Math.abs(a - b) <= slack;
  const upright = near(y1, y2, 0.5) && near(x2, x3, 0.5) && near(y3, y4, 0.5) && near(x4, x1, 0.5) && x2 > x1 && y3 > y2;
  return upright &&
    near(x1, rootOff[0] + box[0], GEOMETRY_SLACK) && near(y1, rootOff[1] + box[1], GEOMETRY_SLACK) &&
    near(x2 - x1, box[2], GEOMETRY_SLACK) && near(y3 - y2, box[3], GEOMETRY_SLACK);
}

function stillLoading(href, src) {
  return href === 'about:blank' && !!src && !/^(about|javascript):/i.test(src);
}

// A frame's address as Chrome itself knows it, for a frame whose document could not be asked:
// from the frame's own session (the browser answers, however busy the page), else from the
// parent's frame tree. '' if neither answers within ADDRESS_MS.
const ADDRESS_MS = 500;

async function browserFrameAddress(tabId, session, parentTarget, frameId) {
  const until = Date.now() + ADDRESS_MS;
  const own = session.frameSessions.get(frameId);
  try {
    if (own) {
      const info = await frameCommand({ tabId, sessionId: own }, 'Target.getTargetInfo', {}, until);
      return (info && info.targetInfo && info.targetInfo.url) || '';
    }
    const tree = await frameCommand(parentTarget, 'Page.getFrameTree', {}, until);
    const find = (node) => {
      if (!node) return '';
      if (node.frame && node.frame.id === frameId) return node.frame.url || '';
      for (const child of node.childFrames || []) {
        const url = find(child);
        if (url) return url;
      }
      return '';
    };
    return find(tree.frameTree);
  } catch (_) {
    return '';
  }
}

// Step from `parent` (a frame being looked at: target, frameId, depth, topOff = its viewport's
// place in the tab's viewport, rootOff = its place in its session's coordinates) into the frame
// element dom.js kept there (pick). Runs `op` there with argsFor(child) (op null: only reads the
// frame's address). With `mapPoints`, the frame must pass the geometry checks.
// Returns { frame, contextId, out }, or { plain: true } for an object or embed that shows no
// document, or { unresolved: true, href } (href: the frame's own address, '' if unknown).
async function enterFrame(tabId, session, parent, parentContext, pick, hop, op, argsFor, mapPoints, deadline) {
  const objectId = await slotObject(parent.target, parentContext, pick.slot, pick.index, deadline);
  let node;
  let model = null;
  try {
    node = (await frameCommand(parent.target, 'DOM.describeNode', { objectId }, deadline)).node;
    if (mapPoints && node && node.frameId) {
      model = (await frameCommand(parent.target, 'DOM.getBoxModel', { objectId }, deadline)).model;
    }
  } finally {
    chrome.debugger.sendCommand(parent.target, 'Runtime.releaseObject', { objectId }).catch(() => {});
  }
  const frameId = node && node.frameId;
  if (!frameId) return hop.tag === 'OBJECT' || hop.tag === 'EMBED' ? { plain: true } : { unresolved: true, href: '' };
  try {
    return await enterKnownFrame(tabId, session, parent, frameId, model, hop, op, argsFor, mapPoints, deadline);
  } catch (_) {
    return { unresolved: true, href: await browserFrameAddress(tabId, session, parent.target, frameId) };
  }
}

async function enterKnownFrame(tabId, session, parent, frameId, model, hop, op, argsFor, mapPoints, deadline) {
  const quad = model && model.content;
  const placed = !mapPoints || uprightAt(quad, parent.rootOff, hop.box);
  const offset = placed && mapPoints ? [quad[0] - parent.rootOff[0], quad[1] - parent.rootOff[1]] : [0, 0];
  let target = parent.target;
  let rootOff = placed && mapPoints ? [quad[0], quad[1]] : [0, 0];
  let contextId;
  const own = session.frameSessions.get(frameId);
  if (own) {
    target = { tabId, sessionId: own };
    rootOff = [0, 0];
    contextId = await worldIn(target, frameId, deadline);
  } else {
    try {
      contextId = await worldIn(target, frameId, deadline);
    } catch (e) {
      const later = await waitForFrameSession(session, frameId, Math.min(FRAME_ATTACH_WAIT_MS, deadline - Date.now()));
      if (!later) throw e;
      target = { tabId, sessionId: later };
      rootOff = [0, 0];
      contextId = await worldIn(target, frameId, deadline);
    }
  }
  const frame = {
    target, frameId, rootOff, depth: parent.depth + 1, slot: newSlot(),
    topOff: [parent.topOff[0] + offset[0], parent.topOff[1] + offset[1]],
  };
  const look = placed ? op : null;
  const out = look
    ? await lookInWorld(tabId, frame, contextId, look, argsFor(frame), deadline)
    : await runInWorld(target, contextId, null, null, deadline);
  if (!look) return { unresolved: true, href: out.href };
  // The frame's viewport must be the size of its box in the parent: otherwise it is scaled.
  if (mapPoints && (Math.abs(out.inner[0] - (quad[2] - quad[0])) > GEOMETRY_SLACK || Math.abs(out.inner[1] - (quad[5] - quad[3])) > GEOMETRY_SLACK)) {
    return { unresolved: true, href: out.href };
  }
  if (stillLoading(out.href, hop.src)) return { unresolved: true, href: out.href };
  return { frame, contextId, out };
}

function withoutRef(desc) {
  if (!desc) return desc;
  const { ref, ...rest } = desc;
  return rest;
}

// The main frame, ready to be looked at, and `op` run in it.
async function mainFrameRun(tabId, op, argsFor, deadline) {
  try {
    const tree = await frameCommand({ tabId }, 'Page.getFrameTree', {}, deadline);
    const frame = { target: { tabId }, frameId: tree.frameTree.frame.id, rootOff: [0, 0], topOff: [0, 0], depth: 0, slot: newSlot() };
    const contextId = await worldIn(frame.target, frame.frameId, deadline);
    const out = await lookInWorld(tabId, frame, contextId, op, argsFor(frame), deadline);
    return { frame, contextId, out };
  } catch (e) {
    throw new BridgeError('PAGE_UNREACHABLE', `Cannot read this page: ${(e && e.message) || e}`);
  }
}

// dom.js's hitTest (point: {x, y} in the tab's viewport) or focused, followed into frames of
// other origins. The debugger must be attached. Descriptions come without a ref, also for the
// page itself: refs handed out in the debugger's worlds would name other elements in the
// extension's world, where the model's refs live.
async function lookThroughFrames(tabId, op, point) {
  return (await followFrames(tabId, op, point)).answer;
}

// The same, with the innermost frame it could look into (`frame`, `contextId`; none if the frame
// at the point is unresolved).
async function followFrames(tabId, op, point) {
  const session = sessions.get(tabId);
  if (!session) throw new BridgeError('PAGE_UNREACHABLE', 'The debugger is not attached to the tab.');
  const deadline = Date.now() + FRAME_LOOKUP_MS;
  const mapPoints = op === 'hitTest';
  const argsFor = (f) => (mapPoints
    ? { x: point.x - f.topOff[0], y: point.y - f.topOff[1], slot: f.slot, inFrame: f.depth > 0 }
    : { slot: f.slot, inFrame: f.depth > 0 });
  let { frame, contextId, out } = await mainFrameRun(tabId, op, argsFor, deadline);
  const urls = [];
  for (;;) {
    const res = out.result || {};
    const element = res.element ? withoutRef(res.element) : null;
    const around = urls.length ? { frames: [...urls] } : {};
    if (!res.hop) {
      const mouse = res.mouse_at === undefined ? {} : { mouse_at: res.mouse_at };
      return { answer: { element: element ? { ...element, ...around } : null, ...mouse }, frame, contextId };
    }
    const unresolved = (href) => ({
      answer: {
        element: {
          ...element, ...around, frame_unresolved: true, frame_src: res.hop.src || '',
          ...(href ? { frame_url: href } : {}),
        },
      },
    });
    if (mapPoints && !res.hop.box) return unresolved();
    let next;
    try {
      next = await enterFrame(
        tabId, session, frame, contextId, { slot: frame.slot }, res.hop,
        frame.depth + 1 > MAX_FRAME_DEPTH ? null : op, argsFor, mapPoints, deadline,
      );
    } catch (_) {
      return unresolved();
    }
    if (next.plain) {
      const { cross_origin_frame: _closed, ...plain } = element;
      return { answer: { element: { ...plain, ...around } } };
    }
    if (next.unresolved) return unresolved(next.href);
    urls.push(next.out.href);
    ({ frame, contextId, out } = next);
  }
}

function shiftRect(rect, off) {
  return [rect[0] + off[0], rect[1] + off[1], rect[2], rect[3]];
}

function clipRect(rect, clip) {
  const x1 = Math.max(rect[0], clip[0]);
  const y1 = Math.max(rect[1], clip[1]);
  const x2 = Math.min(rect[0] + rect[2], clip[0] + clip[2]);
  const y2 = Math.min(rect[1] + rect[3], clip[1] + clip[3]);
  return x2 > x1 && y2 > y1 ? [x1, y1, x2 - x1, y2 - y1] : null;
}

// screenInfo with the password fields inside frames of other origins (in the tab's viewport,
// cut to their frame) and `frames`: each such frame in view, as
// { rect, url?, src?, pdf?, unresolved?, skipped? } (skipped: beyond MAX_SCREEN_FRAMES or
// SCREEN_FRAMES_MS, not looked at). `quick`: screenInfo from the extension's world, whose
// password fields are kept too (that world opens every closed shadow root of the page itself).
// The debugger must be attached.
async function screenThroughFrames(tabId, quick) {
  const session = sessions.get(tabId);
  if (!session) throw new BridgeError('PAGE_UNREACHABLE', 'The debugger is not attached to the tab.');
  const deadline = Date.now() + SCREEN_FRAMES_MS;
  const argsFor = (f) => ({ slot: f.slot });
  const { frame, contextId, out } = await mainFrameRun(tabId, 'screenInfo', argsFor, deadline);
  const info = out.result || {};
  const rects = [...((quick && quick.password_rects) || []), ...(info.password_rects || [])];
  const frames = [];
  const budget = { left: MAX_SCREEN_FRAMES };
  const visit = async (parent, parentContext, list) => {
    for (let i = 0; i < list.length; i++) {
      const f = list[i];
      const entry = { rect: shiftRect(f.rect, parent.topOff) };
      if (f.src) entry.src = f.src;
      if (f.pdf) entry.pdf = true;
      frames.push(entry);
      if (budget.left <= 0 || Date.now() >= deadline) {
        entry.unresolved = true;
        entry.skipped = true;
        continue;
      }
      budget.left--;
      let next;
      try {
        next = await enterFrame(
          tabId, session, parent, parentContext, { slot: parent.slot, index: i }, f,
          parent.depth + 1 > MAX_FRAME_DEPTH ? null : 'screenInfo', argsFor, true, deadline,
        );
      } catch (_) {
        entry.unresolved = true;
        continue;
      }
      if (next.plain) {
        frames.pop();
        continue;
      }
      if (next.unresolved) {
        entry.unresolved = true;
        if (next.href) entry.url = next.href;
        continue;
      }
      entry.url = next.out.href;
      if (next.out.pdf) entry.pdf = true;
      const inner = next.out.result || {};
      const clip = shiftRect(f.box, parent.topOff);
      for (const r of inner.password_rects || []) {
        const cut = clipRect(shiftRect(r, next.frame.topOff), clip);
        if (cut) rects.push(cut);
      }
      await visit(next.frame, next.contextId, inner.frames || []);
    }
  };
  await visit(frame, contextId, info.frames || []);
  // The page's own fields come from both worlds: count each once (DeskUse reports how many).
  const seen = new Set();
  const unique = rects.filter((r) => {
    const key = JSON.stringify(r);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  return { width: info.width, height: info.height, dpr: info.dpr, password_rects: unique, frames };
}

// Where a click goes, and what is there: at an element (`at.ref`, which is scrolled into view), a
// point (`at.x`, `at.y`) or the middle of the page. dom.js's `aim`, followed into frames of other
// origins when there is one at the point (the debugger is then attached).
async function aimAt(call, tabId, at) {
  const { hop, ...aim } = await inPage(tabId, 'aim', at);
  if (!hop) return aim;
  const through = await withDebugger(call, tabId, () => lookThroughFrames(tabId, 'hitTest', aim), { repeatable: true });
  return { ...aim, ...through };
}

// The element at a point of the tab's viewport.
async function hitAt(call, tabId, x, y) {
  const { element } = await aimAt(call, tabId, { x, y });
  return { element: element || null };
}

// The element with the keyboard focus, likewise.
async function focusNow(call, tabId) {
  const quick = await inPage(tabId, 'focused');
  if (!quick || !quick.hop) return { element: (quick && quick.element) || null };
  return withDebugger(call, tabId, () => lookThroughFrames(tabId, 'focused', null), { repeatable: true });
}

// What DeskUse compares to tell "the same frames": the origin of an http(s) address (a frame
// may move within its site, as a tab may), any other address as written.
function siteKey(url) {
  const text = String(url || '');
  try {
    const parsed = new URL(text);
    if (parsed.protocol === 'http:' || parsed.protocol === 'https:') return parsed.origin;
  } catch (_) {
    // Compared as written.
  }
  return text;
}

function frameKey(frames, unresolved, url, src) {
  return JSON.stringify([
    (Array.isArray(frames) ? frames : []).map(siteKey),
    !!unresolved,
    url ? siteKey(url) : '',
    src ? siteKey(src) : '',
  ]);
}

// Refuse if `desc` (an element now) is in other frames than DeskUse checked (`expect`, as
// DeskUse sends expect_frames; none means the page itself).
function checkFrames(desc, expect, what) {
  const d = desc || {};
  const e = expect || {};
  if (frameKey(d.frames, d.frame_unresolved, d.frame_url, d.frame_src) !== frameKey(e.frames, e.unresolved, e.url, e.src)) {
    throw new BridgeError(
      'FRAME_CHANGED',
      `${what} is now in other embedded frames than when DeskUse checked it (a frame moved, or ` +
        'loaded another page). Look again (chrome_screenshot) and retry.',
    );
  }
}

// Refuse if `desc` (the element at the point, or with the focus, now) is another one than DeskUse
// rated: `expect`, as it sends expect_element, has the tag, role, name and input type (null means
// nothing was there; a name of null is not compared, see name_is_text in dom.js). A page can swap
// the element or give it another text at any time, also while the person is asked about it.
//
// * The very same element (`ref`) with more text than before is described in the error
//   (ELEMENT_RENAMED), so that DeskUse can rate it once more and ask again. Many buttons show a
//   tooltip inside themselves when the mouse arrives, "Save" becomes "Save Ctrl+S".
// * `edited`: this call has already changed what is in the field. Many pages count the characters
//   in the label, so the name of a field may then be another one, if it is still the same field. (In
//   a frame of another site elements have no `ref`: there it has to be a field of the same kind.)
//
// DeskUse 2.1 sends no expect_element.
function checkElement(desc, expect, message, { edited = false } = {}) {
  if (expect === undefined) return;
  const same = (key) => String(desc[key] || '') === String(expect[key] || '');
  const kind = desc && expect ? ['tag', 'role', 'type'].every(same) : !desc && !expect;
  if (kind && (!desc || expect.name === null || same('name'))) return;
  const itself = kind && !!desc.ref && desc.ref === expect.ref;
  if (kind && edited && desc.editable && (itself || !expect.ref)) return;
  const again = 'Look again (chrome_read_page or chrome_screenshot) and retry.';
  if (itself && expect.name && String(desc.name || '').includes(expect.name)) {
    throw new BridgeError('ELEMENT_RENAMED', `${message} ${again}`, { element: desc });
  }
  throw new BridgeError('ELEMENT_CHANGED', `${message} ${again}`);
}

// Keys that only move the focus away or close something: allowed where typing is not.
function isMoveAwayKeys(keys) {
  const k = keys.map((s) => String(s).trim().toLowerCase()).filter(Boolean);
  if (k.length === 1) return k[0] === 'tab' || k[0] === 'escape' || k[0] === 'esc';
  return k.length === 2 && k[0] === 'shift' && k[1] === 'tab';
}

// Enter or Space, with or without modifiers: they press a button, a link or a box like a click.
function isPressKeys(keys) {
  const main = keys.map((s) => String(s).trim().toLowerCase()).filter((k) => k && !(k in MODIFIER_BITS));
  return main.length === 1 && ['enter', 'return', 'space'].includes(main[0]);
}

// Right before text or a key goes to the focused element: refuse a password field and a frame
// that cannot be looked into (unless the key only moves away), and focus that is now in other
// frames (`expect.frames`) or on another element (`expect.element`, `expect.edited`: see
// checkElement) than DeskUse checked. `done`: what was already done, for the message.
async function checkFocus(call, tabId, expect, moveAway, done) {
  const { element } = await focusNow(call, tabId);
  const el = element || {};
  const already = done ? ` (${done} already)` : '';
  if (!moveAway && el.is_password) {
    throw new BridgeError(
      'PASSWORD_FIELD',
      `A password field has the keyboard focus${already}. DeskUse never types or presses keys in ` +
        'password fields (only Tab, Shift+Tab and Escape, which move away). Ask the person to enter passwords themselves.',
    );
  }
  if (!moveAway && el.frame_unresolved) {
    throw new BridgeError(
      'FRAME_UNRESOLVED',
      `The keyboard focus is in an embedded frame DeskUse cannot look into${already}, so it cannot tell ` +
        'whether a password field has it; only Tab, Shift+Tab and Escape are pressed there. Click the field ' +
        'first (chrome_click), or ask the person.',
    );
  }
  checkFrames(el, expect.frames, `The keyboard focus${already}`);
  checkElement(element, expect.element, `The keyboard focus is now on another element than the one DeskUse checked, or the page changed that element${already}.`, expect);
}

// ---------------------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------------------

const MODIFIER_BITS = { alt: 1, ctrl: 2, control: 2, meta: 4, win: 4, cmd: 4, command: 4, shift: 8 };

const NAMED_KEYS = {
  enter: { key: 'Enter', code: 'Enter', vk: 13, text: '\r' },
  return: { key: 'Enter', code: 'Enter', vk: 13, text: '\r' },
  tab: { key: 'Tab', code: 'Tab', vk: 9 },
  backspace: { key: 'Backspace', code: 'Backspace', vk: 8 },
  delete: { key: 'Delete', code: 'Delete', vk: 46 },
  del: { key: 'Delete', code: 'Delete', vk: 46 },
  escape: { key: 'Escape', code: 'Escape', vk: 27 },
  esc: { key: 'Escape', code: 'Escape', vk: 27 },
  space: { key: ' ', code: 'Space', vk: 32, text: ' ' },
  up: { key: 'ArrowUp', code: 'ArrowUp', vk: 38 },
  arrowup: { key: 'ArrowUp', code: 'ArrowUp', vk: 38 },
  down: { key: 'ArrowDown', code: 'ArrowDown', vk: 40 },
  arrowdown: { key: 'ArrowDown', code: 'ArrowDown', vk: 40 },
  left: { key: 'ArrowLeft', code: 'ArrowLeft', vk: 37 },
  arrowleft: { key: 'ArrowLeft', code: 'ArrowLeft', vk: 37 },
  right: { key: 'ArrowRight', code: 'ArrowRight', vk: 39 },
  arrowright: { key: 'ArrowRight', code: 'ArrowRight', vk: 39 },
  home: { key: 'Home', code: 'Home', vk: 36 },
  end: { key: 'End', code: 'End', vk: 35 },
  pageup: { key: 'PageUp', code: 'PageUp', vk: 33 },
  pagedown: { key: 'PageDown', code: 'PageDown', vk: 34 },
  insert: { key: 'Insert', code: 'Insert', vk: 45 },
};
for (let i = 1; i <= 12; i++) NAMED_KEYS['f' + i] = { key: 'F' + i, code: 'F' + i, vk: 111 + i };

const PUNCTUATION = {
  ';': ['Semicolon', 186], '=': ['Equal', 187], ',': ['Comma', 188], '-': ['Minus', 189],
  '.': ['Period', 190], '/': ['Slash', 191], '`': ['Backquote', 192], '[': ['BracketLeft', 219],
  '\\': ['Backslash', 220], ']': ['BracketRight', 221], "'": ['Quote', 222],
};

function keyInfo(name, modifiers) {
  const lower = name.toLowerCase();
  if (NAMED_KEYS[lower]) return { ...NAMED_KEYS[lower] };
  if (name.length === 1) {
    const ch = name;
    if (/[a-z]/i.test(ch)) {
      const upper = ch.toUpperCase();
      const shifted = (modifiers & 8) !== 0;
      const key = shifted ? upper : ch.toLowerCase();
      return { key, code: 'Key' + upper, vk: upper.charCodeAt(0), text: key };
    }
    if (/[0-9]/.test(ch)) return { key: ch, code: 'Digit' + ch, vk: ch.charCodeAt(0), text: ch };
    if (PUNCTUATION[ch]) return { key: ch, code: PUNCTUATION[ch][0], vk: PUNCTUATION[ch][1], text: ch };
    return { key: ch, code: '', vk: 0, text: ch };
  }
  throw new BridgeError('BAD_PARAMS', `Unknown key "${name}".`);
}

// keys: ["ctrl", "a"] or ["Enter"]: modifiers first, then one key. beforeKey, if given, runs
// after the modifiers are down and right before the key (pressing a modifier can already make
// the page move the focus); if it throws, the modifiers are let go and nothing else is pressed.
async function pressKeys(call, tabId, keys, beforeKey) {
  const names = keys.map((k) => String(k).trim()).filter(Boolean);
  if (!names.length) throw new BridgeError('BAD_PARAMS', 'keys is empty');
  let modifiers = 0;
  const mods = [];
  let main = null;
  for (const n of names) {
    const bit = MODIFIER_BITS[n.toLowerCase()];
    if (bit !== undefined && main === null) {
      modifiers |= bit;
      mods.push(n.toLowerCase());
    } else if (main === null) {
      main = n;
    } else {
      throw new BridgeError('BAD_PARAMS', 'Give modifiers and one key, e.g. ["ctrl", "a"].');
    }
  }
  const modKeys = {
    alt: { key: 'Alt', code: 'AltLeft', vk: 18 }, ctrl: { key: 'Control', code: 'ControlLeft', vk: 17 },
    control: { key: 'Control', code: 'ControlLeft', vk: 17 }, shift: { key: 'Shift', code: 'ShiftLeft', vk: 16 },
    meta: { key: 'Meta', code: 'MetaLeft', vk: 91 }, win: { key: 'Meta', code: 'MetaLeft', vk: 91 },
    cmd: { key: 'Meta', code: 'MetaLeft', vk: 91 }, command: { key: 'Meta', code: 'MetaLeft', vk: 91 },
  };
  // Checked before anything is pressed: an unknown key must not leave modifiers down.
  const info = main !== null ? keyInfo(main, modifiers) : null;
  let held = 0;
  const pressed = [];
  try {
    for (const m of mods) {
      const k = modKeys[m];
      held |= MODIFIER_BITS[m];
      pressed.push(m);
      await act(call, 'Input.dispatchKeyEvent', { type: 'rawKeyDown', key: k.key, code: k.code, windowsVirtualKeyCode: k.vk, modifiers: held });
    }
    if (beforeKey) await beforeKey();
    if (info) {
      // Text is typed only without ctrl/alt/meta: ctrl+a selects, it does not type "a".
      const typesText = info.text !== undefined && (modifiers & (1 | 2 | 4)) === 0;
      const down = {
        type: typesText ? 'keyDown' : 'rawKeyDown',
        key: info.key,
        code: info.code,
        windowsVirtualKeyCode: info.vk,
        nativeVirtualKeyCode: info.vk,
        modifiers,
      };
      if (typesText) {
        down.text = info.text;
        down.unmodifiedText = info.text;
      }
      await act(call, 'Input.dispatchKeyEvent', down);
      await cdp(tabId, 'Input.dispatchKeyEvent', { type: 'keyUp', key: info.key, code: info.code, windowsVirtualKeyCode: info.vk, nativeVirtualKeyCode: info.vk, modifiers });
    }
  } finally {
    for (const m of pressed.reverse()) {
      const k = modKeys[m];
      held &= ~MODIFIER_BITS[m];
      try {
        await cdp(tabId, 'Input.dispatchKeyEvent', { type: 'keyUp', key: k.key, code: k.code, windowsVirtualKeyCode: k.vk, modifiers: held });
      } catch (_) {
        // The tab or the debugger is gone; nothing is held down any more then.
      }
    }
  }
}

const BUTTON_MASK = { left: 1, right: 2, middle: 4 };

// Chrome sends a click into a frame of another process by where it last drew that frame. In a
// tab it does not draw (behind another tab), after a scroll or a screenshot, a press sent right
// after the move went elsewhere (Chromium 145: lost in 4 of 8 tries after a scroll, 8 of 8 after
// a screenshot); a pause after the move fixed it (8 of 8 in each case). Pages without frames
// that the extension's world cannot read are not slowed down.
const SETTLE_BEFORE_PRESS_MS = 150;

// Does the page show frames the extension's world cannot read (of another origin, or cut off by
// a sandbox)? Chrome's own list of frames mostly says so without a walk through the page. It
// gives no origin for about:blank and srcdoc: only then the page is asked.
async function hasClosedFrames(tabId) {
  const session = sessions.get(tabId);
  if (session && session.frameSessions.size) return true;
  const { frameTree } = await cdp(tabId, 'Page.getFrameTree');
  const own = frameTree.frame.securityOrigin;
  let unknown = false;
  const other = (node) => (node.childFrames || []).some((child) => {
    if (/^about:/i.test(child.frame.url)) unknown = true;
    else if (child.frame.securityOrigin !== own) return true;
    return other(child);
  });
  return other(frameTree) || (unknown && (await inPage(tabId, 'closedFrameCount')) > 0);
}

// A tab behind another one draws only about once a second, a few seconds after its first input
// (Chromium 151). A screencast that starts, and ends at once, has it draw at full speed again for
// a while; the page does not notice.
async function wakeTab(tabId) {
  try {
    await cdp(tabId, 'Page.startScreencast', { format: 'jpeg', quality: 1, maxWidth: 16, maxHeight: 16 });
    await cdp(tabId, 'Page.stopScreencast');
  } catch (_) {
    // It then takes until the tab's next frame.
  }
}

// Send a mouse move or a turn of the wheel, and return when the page has seen it.
//
// Chrome hands both to the page with the next frame it draws: up to 32 ms later in a tab in
// front, up to a second later in one behind. Any other input makes it hand over what waits. The
// character of the Escape key is such an input that no page ever gets: Chrome drops it between
// the key's down and up events, which are not sent here.
async function sendNow(call, event) {
  const seen = act(call, 'Input.dispatchMouseEvent', event);
  seen.catch(() => {});
  await act(call, 'Input.dispatchKeyEvent', { type: 'char', windowsVirtualKeyCode: 27 });
  await seen;
}

// What the page does when the mouse arrives (a menu that opens, a label that changes) must have
// happened before the last look at the point.
function moveTo(call, x, y, modifiers) {
  return sendNow(call, { type: 'mouseMoved', x, y, modifiers, button: 'none', buttons: 0 });
}

// While the debugger is attached, Chrome shows a bar at the top of its windows, and the page gets
// that much lower. What a page keeps at the bottom or in the middle then moves up, and its picture
// has another size than was measured before. Wait, not long, until the bar has slid in: Chrome
// takes 120 ms for that.
const BAR_MS = 150;
const BAR_STEP_MS = 50;
const BAR_LIMIT_MS = 500;
let barSince = 0; // when the debugger was attached to a first tab, and the bar has begun to come

async function viewportAtRest(tabId) {
  let height = 0;
  for (;;) {
    const passed = Date.now() - barSince;
    if (passed >= BAR_LIMIT_MS) return;
    const { viewport } = await inPage(tabId, 'viewport');
    if (viewport.height === height && passed >= BAR_MS) return;
    height = viewport.height;
    await sleep(BAR_STEP_MS);
  }
}

// How long an answer waits, after the input, for a dialog the page opens or a tab: a frame or two.
const SETTLE_MS = 40;
// A link that asks for a new tab gets one: how long to wait for it.
const NEW_TAB_MS = 300;

// Have Chrome draw the tab with all of its frames: a capture does, and its picture is thrown away.
const DRAW_MS = 1500;

async function drawTab(tabId) {
  try {
    await captureScreenshot(tabId, { format: 'jpeg', quality: 1 }, { alone: true, behind: true, timeoutMs: DRAW_MS });
  } catch (_) {
    // A minimized window is not drawn at all.
  }
}

// How far an element may be from where the mouse has gone, in CSS pixels, and how long the mouse
// follows one that moves (a menu that slides in, a page that jumps when a picture has loaded).
const AIM_SLACK = 1;
const AIM_STEP_MS = 30;
const AIM_LIMIT_MS = 2500;

// Move the mouse to `point`, let Chrome settle if `settle`, and look again: `look` answers the
// point as it is now, or throws. The mouse follows until the point stays where it is, and until
// a frame of another process at the point has seen it. (Chrome sends the mouse to such a frame
// by where it last drew it. As long as it has not drawn the frame, in a tab behind, the page gets
// the mouse instead, and a press would be lost.) Returns the last look, right after which the
// button may be pressed.
async function aimMouse(call, point, modifiers, settle, look) {
  const started = Date.now();
  let from = point;
  for (;;) {
    const sent = Date.now();
    await moveTo(call, from.x, from.y, modifiers);
    if (settle) await sleep(SETTLE_BEFORE_PRESS_MS);
    const now = await look();
    const still = Math.abs(now.x - from.x) <= AIM_SLACK && Math.abs(now.y - from.y) <= AIM_SLACK;
    const arrived = now.mouse_at === undefined || now.mouse_at >= sent;
    if ((still && arrived) || Date.now() - started >= AIM_LIMIT_MS) return now;
    if (!arrived) await drawTab(call.tabId);
    await sleep(AIM_STEP_MS);
    from = now;
  }
}

async function press(call, tabId, x, y, button, clickCount, mods) {
  const b = BUTTON_MASK[button] ? button : 'left';
  const n = Math.max(1, Math.min(3, Number(clickCount) || 1));
  for (let i = 1; i <= n; i++) {
    await act(call, 'Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: b, buttons: BUTTON_MASK[b], clickCount: i, modifiers: mods });
    await cdp(tabId, 'Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: b, buttons: 0, clickCount: i, modifiers: mods });
  }
}

// The world in which the scripts of the tab's own document run, by the id that no other world ever
// has: not even that of the next page in this tab. Chrome tells the worlds that there are, and
// every new one, once it has been asked to (Runtime.enable).
const WORLD_WAIT_MS = 1000;

async function pageWorld(tabId) {
  const session = sessions.get(tabId);
  const { frameTree } = await cdp(tabId, 'Page.getFrameTree');
  await cdp(tabId, 'Runtime.enable');
  // The console log keeps it on. Otherwise it goes off again: the log starts with what the page has
  // said before, which Chrome tells only when it is turned on.
  if (!session.tracking.console) cdp(tabId, 'Runtime.disable').catch(() => {});
  for (const started = Date.now(); Date.now() - started < WORLD_WAIT_MS; await sleep(10)) {
    const world = session.worlds.get(frameTree.frame.id);
    if (world) return world;
  }
  throw anotherPageError();
}

// How long Chrome glides after one turn of the wheel, in a frame that cannot be watched.
const FRAME_GLIDE_MS = 250;
// A page that has got the wheel begins to move at once. When it took longer than this to get it, the
// look at whether it moves can have ended too early.
const WHEEL_IS_LATE_MS = 100;

// A tab that Chrome does not draw (behind the tab in front, or under another window) produces a
// new frame only now and then, and Page.captureScreenshot waits for one. Two things make Chrome
// draw:
//
// * Waking the tab (see wakeTab), again and again while the capture waits. A tab behind that has
//   dropped to one frame a second is captured in 0.15-0.5 s this way, and took 1-3 s before
//   (Chromium 151). A tab in front needs none of it, and is left alone for the first quarter of
//   a second.
// * Asking for another capture, should that not help within a second: without it, about half of
//   the captures of hidden tabs timed out (Chromium 145). It has to be the very same capture:
//   Chrome can answer the waiting request with the image of another one under way, and a 1x1
//   capture then came back as the screenshot.
//
// `alone`: the picture itself is not needed, only that Chrome draws the tab with all of its
// frames. The answer comes when nothing of the above is under way any more, so that the next
// capture cannot be answered with the image of one of these. This is the first capture of a tab
// with frames of other sites, and about one in twenty of those got stuck when the tab had just
// been opened behind (Chromium 151): nothing was drawn for ten seconds, and neither waking the
// tab nor the same capture again helped. A capture of another size did, every time. One row less
// is enough, and it leaves everything at its place. With another scale, the page was once still
// smaller in the capture after it, and what DeskUse blacks out would not have covered the frame.
//
// A `clip` is in pixels of the page at a zoom of 100%, unlike all the page's own numbers.
const WAKE_AFTER_MS = 250;
const WAKE_STEP_MS = 60;
const CAPTURE_AGAIN_AFTER_MS = 1000;
const OTHER_SIZE_AFTER_MS = 600;

function clipOf({ x, y, width, height }, zoom, scale = 1) {
  return { x: x * zoom, y: y * zoom, width: width * zoom, height: height * zoom, scale };
}

async function oneRowLess(tabId, params) {
  const { cssLayoutViewport: view } = await cdp(tabId, 'Page.getLayoutMetrics');
  const box = { x: view.pageX, y: view.pageY, width: view.clientWidth, height: view.clientHeight - 1 };
  return { ...params, clip: clipOf(box, await chrome.tabs.getZoom(tabId)) };
}

async function captureScreenshot(tabId, params, { alone = false, behind = false, timeoutMs = SCREENSHOT_TIMEOUT_MS } = {}) {
  let done = false;
  const main = cdp(tabId, 'Page.captureScreenshot', params).finally(() => {
    done = true;
  });
  const nudging = (async () => {
    const started = Date.now();
    if (!behind) await sleep(WAKE_AFTER_MS);
    while (!done) {
      if (Date.now() - started < (alone ? OTHER_SIZE_AFTER_MS : CAPTURE_AGAIN_AFTER_MS)) {
        await wakeTab(tabId);
      } else {
        try {
          const again = alone ? await oneRowLess(tabId, params) : params;
          await withTimeout(cdp(tabId, 'Page.captureScreenshot', again), 1500, () => new Error('nudge timeout'));
        } catch (_) {
          // Keep trying until the real capture answers or times out.
        }
      }
      if (!done) await sleep(WAKE_STEP_MS);
    }
  })();
  try {
    const shot = await withTimeout(main, timeoutMs, () => new BridgeError('SCREENSHOT_TIMEOUT', 'Chrome did not draw the tab in time.'));
    if (alone) await nudging;
    return shot;
  } finally {
    done = true;
  }
}

// The part of the page that a capture is to show, if it is not simply what the person sees, and how
// large.
//
// Where the person has zoomed in with two fingers, Chrome would capture only the part they see. The
// password fields and the points of a click are places in the whole viewport, so that is captured.
//
// Otherwise Chrome is to scale the picture to the size DeskUse returns: one pixel per CSS pixel, and
// at most `maxWidth` wide. A screen with a scale of 200% sends four times the pixels without that,
// which DeskUse then has to scale.
//
// Only for a tab that nobody sees: for a scaled capture Chrome really draws the page at that size
// for a moment, and in a tab in front it would shrink into a corner before the person's eyes. And
// only for a page without frames of other processes, which are drawn on their own. Nor for a page
// that is zoomed: what Chrome draws then is neither the page as it was nor the size asked for, and
// the password fields would not be where DeskUse blacks them out.
async function partToCapture(tab, info, maxWidth) {
  const zoom = await chrome.tabs.getZoom(tab.id);
  const { width, height, scroll: [x, y] } = info;
  if (info.pinch !== 1) return { clip: clipOf({ x, y, width, height }, zoom) };
  const wanted = Math.min(width, Number(maxWidth) || Infinity) / (width * info.dpr);
  if (!maxWidth || tab.active || info.frames.length || x !== 0 || zoom !== 1 || wanted > 0.99) return {};
  return { clip: { x, y, width, height, scale: wanted } };
}

// For an answer that comes with a picture (`picture_follows`): let the page show what the input
// did. If it loads another page, until that one is parsed; otherwise until its document stops
// changing. Never long: a page may not come to rest at all.
const NEXT_PAGE_MS = 3000;
const REST_MS = 400;
const REST_STEP_MS = 50;

async function pageAtRest(tabId, load) {
  if ((await chrome.tabs.get(tabId)).status === 'loading') await load.until(NEXT_PAGE_MS);
  const deadline = Date.now() + REST_MS;
  try {
    let seen = await inPage(tabId, 'changes');
    for (let quiet = 0; quiet < 2 && Date.now() < deadline;) {
      await sleep(REST_STEP_MS);
      const now = await inPage(tabId, 'changes');
      quiet = now === seen ? quiet + 1 : 0;
      seen = now;
    }
    await inPage(tabId, 'changes', { stop: true });
  } catch (_) {
    // A page that cannot be read, or a dialog that has opened since: the picture shows it.
  }
}

// What the requests that act on a page have in common: the checks before, and the answer with
// the tab as it is afterwards. `action` gets the tab. `cue`: what the person is shown.
async function actOnTab(params, call, cue, action) {
  await ensureNotPaused();
  await armFocusGuard();
  const tab = await ownTab(params.tab_id);
  checkExpected(tab, params);
  if (cue) show(call, cue);
  // Watched from before the input on. Not when the page was still loading then: its end is not
  // what the input did.
  const load = params.picture_follows && tab.status !== 'loading' ? await watchLoad(tab.id, 'interactive') : null;
  try {
    const result = await action(tab);
    if (load && !result.dialog) await pageAtRest(tab.id, load);
    const now = await chrome.tabs.get(tab.id).catch(() => null);
    if (!now) throw new BridgeError('NO_TAB', 'The input was sent, and the tab is closed now.');
    return { ...summary(now), stops: call.stops, ...result };
  } finally {
    if (load) load.stop();
  }
}

// A read's result with the tab's address and title as Chrome reports them now (url and title
// stay those of the page that was read, if it reported them). DeskUse checks both: the tab
// may have moved on while it was read.
async function withTabNow(tabId, res) {
  let tab;
  try {
    tab = await chrome.tabs.get(tabId);
  } catch (_) {
    throw new BridgeError('NO_TAB', 'The tab was closed.');
  }
  const url = tab.url || tab.pendingUrl || '';
  const title = tab.title || '';
  return { url, title, ...res, tab_url: url, tab_title: title };
}

// ---------------------------------------------------------------------------------------
// Requests from DeskUse
// ---------------------------------------------------------------------------------------

const HANDLERS = {
  async hello(_params, call) {
    return {
      version: chrome.runtime.getManifest().version,
      bridge_protocol: BRIDGE_PROTOCOL,
      paused: await isPaused(),
      stops: call.stops,
      user_agent: navigator.userAgent,
      attached_tabs: [...sessions.keys()],
      recent_events: debugLog.slice(-20),
      group_tabs: (await groupTabs()).length,
    };
  },

  async tabs_list() {
    await ensureNotPaused();
    return { group: GROUP_TITLE, bridge_protocol: BRIDGE_PROTOCOL, tabs: (await groupTabs()).map(summary) };
  },

  async tab_info(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    const win = await chrome.windows.get(tab.windowId);
    return { ...summary(tab), window_state: win.state, window_focused: win.focused, bridge_protocol: BRIDGE_PROTOCOL, stops: call.stops };
  },

  async tab_create(params, call) {
    await ensureNotPaused();
    const url = params.url || 'about:blank';
    let tab;
    let windowId;
    if (!params.new_window) {
      try {
        windowId = (await chrome.windows.getLastFocused({ windowTypes: ['normal'] })).id;
      } catch (_) {
        windowId = undefined;
      }
    }
    call.ensureLive();
    creating++;
    try {
      if (windowId === undefined) {
        const win = await chrome.windows.create({ url, focused: false, type: 'normal' });
        tab = win.tabs[0];
      } else {
        tab = await chrome.tabs.create({ windowId, url, active: false });
      }
      madeHere.add(tab.id);
    } finally {
      creating--;
    }
    const load = await watchLoad(tab.id, params.wait, { isNew: true });
    try {
      await addToGroup(tab);
      const state = params.url ? await load.until(LOAD_TIMEOUT_MS) : 'complete';
      return { ...summary(await chrome.tabs.get(tab.id)), loaded: state === 'complete', load_state: state, bridge_protocol: BRIDGE_PROTOCOL };
    } finally {
      load.stop();
    }
  },

  async tab_close(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    call.ensureLive();
    await detach(tab.id);
    await chrome.tabs.remove(tab.id);
    return { closed: tab.id };
  },

  async navigate(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    show(call, { do: 'look', state: 'liveOpening' });
    const load = await watchLoad(tab.id, params.wait);
    try {
      call.ensureLive();
      // The old page may ask "leave page?" first, even before Chrome has answered; a new one may
      // open a dialog while it loads.
      const { value: state, dialog } = await untilDialog(tab.id, (async () => {
        try {
          if (params.url) await chrome.tabs.update(tab.id, { url: params.url });
          else if (params.history === 'back') await chrome.tabs.goBack(tab.id);
          else if (params.history === 'forward') await chrome.tabs.goForward(tab.id);
          else if (params.history === 'reload') await chrome.tabs.reload(tab.id);
          else throw new BridgeError('BAD_PARAMS', 'Give url, or history: back, forward or reload.');
        } catch (e) {
          if (e instanceof BridgeError) throw e;
          throw new BridgeError('NAVIGATION_FAILED', String((e && e.message) || e));
        }
        return load.until(LOAD_TIMEOUT_MS);
      })());
      return {
        ...summary(await chrome.tabs.get(tab.id)),
        loaded: state === 'complete',
        load_state: state || 'loading',
        dialog: dialog || null,
      };
    } finally {
      load.stop();
    }
  },

  async screenshot(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    const win = await chrome.windows.get(tab.windowId);
    if (win.state === 'minimized') {
      throw new BridgeError(
        'WINDOW_MINIMIZED',
        'The Chrome window of this tab is minimized, and Chrome does not draw a minimized window, ' +
          'so no screenshot can be taken. chrome_read_page and chrome_get_text still work. Ask the ' +
          'person to restore the window if a screenshot is needed.',
      );
    }
    const quality = Math.max(30, Math.min(95, Number(params.quality) || 80));
    const capture = { format: 'jpeg', quality, fromSurface: true, captureBeyondViewport: false };
    const inFront = !!(tab.active && win.focused);
    const behind = !tab.active;
    const shoot = (hold) => withDebugger(call, tab.id, async () => {
      if (!behind) await viewportAtRest(tab.id);
      let quick = await hold();
      // A tab that is not in front draws about once a second. For a capture Chrome draws the
      // page itself again, but not the frames that run in other processes: their part of the
      // picture then showed what they had drawn last, without the text typed since (Chrome
      // 158). A capture makes them draw, so take one, throw it away, and only then look where
      // the password fields are and take the picture that is returned.
      if (!inFront && quick.frames && quick.frames.length) {
        await captureScreenshot(tab.id, capture, { alone: true, behind });
        quick = await hold();
      }
      // Frames of other origins in view: look into them for password fields, and tell DeskUse
      // where they are and what they show (it blacks out the ones it must not show).
      const info = quick.frames && quick.frames.length ? await screenThroughFrames(tab.id, quick) : quick;
      const t0 = Date.now();
      const shot = await captureScreenshot(tab.id, { ...capture, ...await partToCapture(tab, quick, params.max_width) }, { behind });
      const captureMs = Date.now() - t0;
      const fresh = await chrome.tabs.get(tab.id);
      return {
        ...summary(fresh),
        data: shot.data,
        mime_type: 'image/jpeg',
        css_width: info.width,
        css_height: info.height,
        device_pixel_ratio: info.dpr,
        password_rects: info.password_rects,
        frames: info.frames || [],
        in_front: !!(fresh.active && win.focused),
        capture_ms: captureMs,
      };
    }, { repeatable: true });
    const shot = await withoutLayer(tab.id, shoot);
    show(call, { do: 'look', state: 'liveLooking' });
    return shot;
  },

  // What DeskUse has to know to rate a click, text or a key, in one answer: the tab, the point,
  // the element there or the one with the keyboard focus, and the frames around it.
  //
  // This only looks. And it looks only at a page that DeskUse has judged: when the request names
  // that page (expect_origin or expect_url, and expect_title) and the tab still shows it. If not,
  // the answer is the tab's address and title, for DeskUse to judge, and `looked` is false: no
  // page is scrolled, read or debugged before DeskUse has allowed it.
  //
  // `use`: 'click' (at `ref`, or at x/y in pixels of a screenshot at most max_width wide),
  // 'scroll' (likewise; without either, the middle of the page), 'field' (the element `ref`
  // itself, for text) or 'focus' (the element with the keyboard focus). `keys`: the keys that are to
  // be pressed there, for what the person is shown.
  async resolve(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    const facts = (now) => ({ ...summary(now), bridge_protocol: BRIDGE_PROTOCOL, stops: call.stops });
    if (!showsJudgedPage(tab, params)) return { ...facts(tab), looked: false };
    const { use, ref } = params;
    let seen;
    if (use === 'field') {
      seen = await inPage(tab.id, 'elementOf', { ref });
    } else if (use === 'focus') {
      seen = await focusNow(call, tab.id);
    } else {
      const at = { ref, x: params.x, y: params.y, max_width: params.max_width };
      if (use === 'click') {
        // The debugger first: its bar moves the page.
        seen = await withDebugger(call, tab.id, async () => {
          // Attaching takes a while, and the tab can be at a page by then that nobody has judged.
          if (!showsJudgedPage(await ownTab(tab.id), params)) return null;
          // An element is found again right before the click, a point is not.
          if (tab.active && !ref) await viewportAtRest(tab.id);
          return aimAt(call, tab.id, at);
        }, { repeatable: true });
      } else {
        seen = await aimAt(call, tab.id, at);
      }
    }
    // The same while the page was looked at: what was seen may then be of another page.
    const now = await ownTab(tab.id);
    if (!seen || hasMoved(now, params)) return { ...facts(now), looked: false };
    delete seen.mouse_at;
    const { element } = seen;
    // A scroll is shown once the wheel has turned: see there.
    if (use !== 'scroll') {
      const keys = Array.isArray(params.keys) ? params.keys.map(String) : undefined;
      show(call, { do: 'aim', use, x: seen.x, y: seen.y, ref: element && element.ref, name: shortName(element), keys });
    }
    return { ...facts(now), ...seen, looked: true };
  },

  // DeskUse 2.1 asks for the parts of `resolve` one by one: screen_size, hit_test, ref_point and
  // focused_info. The copy of this extension in the Chrome Web Store can be newer than the
  // deskuse.exe it works with.
  async screen_size(params) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    const info = await inPage(tab.id, 'screenInfo');
    return { width: info.width, height: info.height, dpr: info.dpr };
  },

  async hit_test(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    return { ...(await hitAt(call, tab.id, Number(params.x), Number(params.y))), url: tab.url };
  },

  async ref_point(params) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    return { ...(await inPage(tab.id, 'pointOf', { ref: params.ref })), url: tab.url };
  },

  async focused_info(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    return { ...(await focusNow(call, tab.id)), url: tab.url };
  },

  async click(params, call) {
    return actOnTab(params, call, null, (tab) => withDebugger(call, tab.id, async () => {
      const point = { x: Number(params.x), y: Number(params.y) };
      const button = params.button || 'left';
      const modifiers = Number(params.modifiers) || 0;
      const settle = await hasClosedFrames(tab.id);
      if (!tab.active) await wakeTab(tab.id);
      // After the move (the page sees the pointer arrive and may react) and right before the
      // press: where is the element now, and is what lies there still what DeskUse rated, in the
      // same frames?
      const look = async () => {
        await recheckTab(tab.id, params);
        const now = await aimAt(call, tab.id, params.ref ? { ref: params.ref } : point);
        checkFrames(now.element, params.expect_frames, 'The point to click');
        checkElement(now.element, params.expect_element, 'The page has changed: another element is at the point to click than the one DeskUse checked. Nothing was clicked.');
        return now;
      };
      let opensTab = false;
      const r = await untilDialog(tab.id, (async () => {
        const { x, y, element } = await aimMouse(call, point, modifiers, settle, look);
        const link = element && element.tag === 'a' && element.href && !/^javascript:/i.test(element.href);
        // A plain click on a link that opens a new tab makes Chrome bring its window to the
        // front. Ctrl+click opens the same link in a tab behind, without touching the window.
        const plain = !modifiers && button === 'left' && (Number(params.click_count) || 1) === 1;
        const pressWith = plain && link && element.target ? 2 : modifiers;
        // Shift opens a window, not a tab.
        opensTab = !!link && !(pressWith & 8) && (button === 'middle' || (button === 'left' && (pressWith & (2 | 4)) !== 0));
        show(call, { do: 'press', x, y, button, clicks: Number(params.click_count) || 1, name: shortName(element) });
        await press(call, tab.id, x, y, button, params.click_count, pressWith);
        await sleep(SETTLE_MS);
      })());
      if (opensTab && !r.dialog) await tabOpened(tab.id, NEW_TAB_MS);
      return { dialog: r.dialog || null };
    }));
  },

  async type(params, call) {
    const { expect_element: field } = params;
    const cue = { do: 'type', ref: params.ref || (field && field.ref), name: shortName(field) };
    return actOnTab(params, call, cue, (tab) => withDebugger(call, tab.id, async () => {
      // Every step checks, right before it, where the focus is now (see checkFocus). When a
      // dialog interrupts the typing, the call is answered and the steps left are dropped.
      const expect = { frames: params.expect_frames, element: params.expect_element, edited: false };
      let done = '';
      const guard = async () => {
        await recheckTab(tab.id, params);
        await checkFocus(call, tab.id, expect, false, done);
      };
      // Focus after attaching: focus emulation makes a tab that is not in front take it.
      if (params.ref) await actInPage(call, 'focusRef', { ref: params.ref });
      if (params.clear_first) {
        await guard();
        const selected = await actInPage(call, 'selectAllIn', { ref: params.ref || '' });
        if (!selected || !selected.ok) {
          // A field in a frame of another origin: select its text with the keyboard instead.
          const { element } = await focusNow(call, tab.id);
          if (element && element.editable && element.frames && element.frames.length) {
            await pressKeys(call, tab.id, ['ctrl', 'a'], guard);
          }
        }
        await pressKeys(call, tab.id, ['Delete'], guard);
        done = 'the old text was deleted';
        expect.edited = true;
      }
      const text = String(params.text || '');
      const r = await untilDialog(tab.id, (async () => {
        if (text) {
          await guard();
          await act(call, 'Input.insertText', { text });
          done = 'the text was typed';
          expect.edited = true;
        }
        if (params.press_enter) await pressKeys(call, tab.id, ['Enter'], guard);
        await sleep(SETTLE_MS);
      })());
      return { dialog: r.dialog || null };
    }));
  },

  async key(params, call) {
    const keys = Array.isArray(params.keys) ? params.keys : String(params.keys || '').split('+');
    const repeat = Math.max(1, Math.min(50, Number(params.repeat) || 1));
    // Tab, Shift+Tab and Escape are pressed anywhere; when repeated, the focus they move is
    // checked only before the first press.
    const moveAway = isMoveAwayKeys(keys);
    // Enter and Space press what has the focus. When the page moves the focus on, or makes another
    // button of the one that has it, the next press would do something that nobody has rated.
    const presses = isPressKeys(keys);
    const focus = params.expect_element || {};
    return actOnTab(params, call, { do: 'keys', keys: keys.map(String), ref: focus.ref }, (tab) => withDebugger(call, tab.id, async () => {
      let done = 0;
      const check = async () => {
        if (moveAway && done) return;
        await recheckTab(tab.id, params);
        // Another key may move the focus on (arrow keys in a list): only the first one goes to the
        // element DeskUse rated.
        const element = !done || presses ? params.expect_element : undefined;
        await checkFocus(call, tab.id, { frames: params.expect_frames, element, edited: done > 0 }, moveAway, done ? `${done} of ${repeat} presses were done` : '');
      };
      const r = await untilDialog(tab.id, (async () => {
        while (done < repeat) {
          try {
            await pressKeys(call, tab.id, keys, async () => {
              await check();
              done++;
            });
          } catch (e) {
            if (presses && done && /^(ELEMENT_CHANGED|ELEMENT_RENAMED|FRAME_CHANGED)$/.test(e.code)) break;
            throw e;
          }
        }
        await sleep(SETTLE_MS);
      })());
      return { dialog: r.dialog || null, pressed: done };
    }));
  },

  async scroll(params, call) {
    const dx = Number(params.delta_x) || 0;
    const dy = Number(params.delta_y) || 0;
    const at = { x: Number(params.x), y: Number(params.y), vertical: dy !== 0 };
    // Shown when the wheel has turned: a page in which something moves gets the wheel a frame later.
    const turned = () => show(call, { do: 'scroll', x: at.x, y: at.y, dx, dy });
    return actOnTab(params, call, null, async (tab) => {
      const before = await inPage(tab.id, 'scrollState', at);
      const moved = (now) => now.left !== before.left || now.top !== before.top;
      const byScript = async () => moved(await actInPage(call, 'scrollByScript', { ...at, dx, dy }));
      const wheel = { type: 'mouseWheel', x: at.x, y: at.y, deltaX: dx, deltaY: dy, modifiers: 0 };
      if (before.in_closed_frame) {
        return withDebugger(call, tab.id, async () => {
          if (!tab.active) {
            const { frame, contextId } = await followFrames(tab.id, 'hitTest', at);
            if (frame) {
              const inside = { x: at.x - frame.topOff[0], y: at.y - frame.topOff[1], vertical: at.vertical, dx, dy };
              const run = (op) => runInWorld(frame.target, contextId, op, inside, Date.now() + FRAME_STEP_MS).then((out) => out.result);
              const from = await run('scrollState');
              call.ensureLive();
              const to = await run('scrollByScript');
              return { method: 'script', moved: from.left !== to.left || from.top !== to.top, dialog: null };
            }
          }
          // The wheel scrolls the frame; the page around it cannot see whether and how far. While
          // Chrome has not drawn the frame, the page would scroll instead.
          const r = await untilDialog(tab.id, (async () => {
            await aimMouse(call, at, 0, false, () => aimAt(call, tab.id, { x: at.x, y: at.y }));
            await sendNow(call, wheel);
            turned();
            await sleep(FRAME_GLIDE_MS);
          })());
          return { method: 'wheel', dialog: r.dialog || null };
        });
      }
      // The wheel scrolls with the frames Chrome draws, and a tab nobody sees has few: that one is
      // scrolled by script. (document.visibilityState does not tell which: while the debugger is
      // attached, it is "visible" in every tab.)
      const { state } = await chrome.windows.get(tab.windowId);
      if (!tab.active || state === 'minimized') {
        if (await byScript()) return { method: 'script', moved: true, dialog: null };
        // There is nothing to scroll. The page may answer the wheel itself (a map, a slide show).
        return withDebugger(call, tab.id, async () => {
          const r = await untilDialog(tab.id, sendNow(call, wheel));
          return { method: 'wheel', moved: false, dialog: r.dialog || null };
        });
      }
      return withDebugger(call, tab.id, async () => {
        const look = () => inPage(tab.id, 'scrollRest', { ...at, before });
        const atRest = look();
        atRest.catch(() => {});
        const sent = performance.now();
        const r = await untilDialog(tab.id, sendNow(call, wheel).then(async () => {
          const isLate = performance.now() - sent > WHEEL_IS_LATE_MS;
          turned();
          const now = await atRest;
          // Else the script would scroll it a second time.
          return isLate && !moved(now) ? look() : now;
        }));
        if (r.dialog) return { method: 'wheel', moved: false, dialog: r.dialog };
        if (moved(r.value)) return { method: 'wheel', moved: true, dialog: null };
        return { method: 'script', moved: await byScript(), dialog: null };
      });
    });
  },

  async read_page(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    show(call, { do: 'look', state: 'liveReading' });
    const res = await inPage(tab.id, 'readPage', { scope: params.scope, root_ref: params.ref || '', max_chars: Number(params.max_chars) || 20000 });
    return withTabNow(tab.id, res);
  },

  async find(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    show(call, { do: 'look', state: 'liveReading' });
    const res = await inPage(tab.id, 'find', { query: params.query, limit: Number(params.limit) || 20 });
    return withTabNow(tab.id, res);
  },

  async form_input(params, call) {
    const cue = { do: 'type', state: 'liveFilling', ref: params.ref };
    return actOnTab(params, call, cue, (tab) => withDebugger(call, tab.id, async () => {
      const { element } = await inPage(tab.id, 'elementOf', { ref: params.ref });
      checkElement(element, params.expect_element, 'The page has changed this field since DeskUse checked it. Nothing was entered.');
      const r = await untilDialog(tab.id, actInPage(call, 'formInput', { ref: params.ref, value: params.value }));
      return r.dialog ? { element: null, dialog: r.dialog } : { ...r.value, dialog: null };
    }));
  },

  async get_text(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    show(call, { do: 'look', state: 'liveReading' });
    const res = await inPage(tab.id, 'pageText', { max_chars: Number(params.max_chars) || 20000 });
    return withTabNow(tab.id, res);
  },

  async evaluate(params, call) {
    return actOnTab(params, call, { do: 'look', state: 'liveScript' }, (tab) => withDebugger(call, tab.id, async () => {
      // The person was asked about this site: the script runs in the document that shows it now, or
      // not at all.
      const uniqueContextId = await pageWorld(tab.id);
      await recheckTab(tab.id, params);
      let run;
      try {
        run = await untilDialog(tab.id, act(call, 'Runtime.evaluate', {
          expression: String(params.code || ''),
          uniqueContextId,
          awaitPromise: true,
          returnByValue: true,
          userGesture: true,
          replMode: true,
        }));
      } catch (e) {
        if (/uniqueContextId not found/i.test(e.message)) throw anotherPageError();
        throw e;
      }
      if (run.dialog) return { type: 'dialog', value: null, dialog: run.dialog };
      const res = run.value;
      if (res.exceptionDetails) {
        const d = res.exceptionDetails;
        throw new BridgeError('JS_EXCEPTION', (d.exception && d.exception.description) || d.text || 'exception');
      }
      const r = res.result || {};
      let value;
      if (r.value !== undefined) value = r.value;
      else if (r.unserializableValue !== undefined) value = r.unserializableValue;
      else value = r.description || r.type;
      return { type: r.type, value };
    }));
  },

  async console_log(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    show(call, { do: 'look', state: 'liveReading' });
    return withDebugger(call, tab.id, async () => {
      const session = sessions.get(tab.id);
      let startedNow = false;
      if (!session.tracking.console) {
        session.tracking.console = true;
        startedNow = true;
        await cdp(tab.id, 'Runtime.enable');
        await cdp(tab.id, 'Log.enable');
      }
      // DeskUse filters by pattern itself (a regular expression from the AI is never run here,
      // where a slow one would hang this worker and with it the person's Stop).
      let list = session.console;
      if (params.only_errors) list = list.filter((m) => m.level === 'error' || m.level === 'exception' || m.level === 'assert');
      const limit = Math.max(1, Math.min(LOG_LIMIT, Number(params.limit) || 100));
      const result = await withTabNow(tab.id, { started_now: startedNow, total: list.length, messages: list.slice(-limit) });
      if (params.clear) session.console = [];
      return result;
    }, { repeatable: true });
  },

  async network_log(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    show(call, { do: 'look', state: 'liveReading' });
    return withDebugger(call, tab.id, async () => {
      const session = sessions.get(tab.id);
      let startedNow = false;
      if (!session.tracking.network) {
        session.tracking.network = true;
        startedNow = true;
        await cdp(tab.id, 'Network.enable', { maxPostDataSize: 0 });
      }
      let list = session.network;
      if (params.pattern) {
        const needle = String(params.pattern).toLowerCase();
        list = list.filter((r) => r.url.toLowerCase().includes(needle));
      }
      const limit = Math.max(1, Math.min(LOG_LIMIT, Number(params.limit) || 100));
      const result = await withTabNow(tab.id, { started_now: startedNow, total: list.length, requests: list.slice(-limit) });
      if (params.clear) {
        session.network = [];
        session.netIndex = new Map();
      }
      return result;
    }, { repeatable: true });
  },

  async upload(params, call) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    checkExpected(tab, params);
    const files = Array.isArray(params.paths) ? params.paths.map(String) : [];
    if (!files.length) throw new BridgeError('BAD_PARAMS', 'paths is empty');
    const mark = 'u' + Math.random().toString(36).slice(2);
    const marked = await inPage(tab.id, 'markFileInput', { ref: params.ref, mark });
    show(call, { do: 'type', state: 'liveUploading', ref: params.ref });
    if (files.length > 1 && !marked.multiple) {
      await inPage(tab.id, 'unmarkFileInput', { mark });
      throw new BridgeError('BAD_PARAMS', 'This file input takes one file.');
    }
    try {
      return await withDebugger(call, tab.id, async () => {
        const doc = await cdp(tab.id, 'DOM.getDocument', { depth: 0 });
        const found = await cdp(tab.id, 'DOM.querySelector', { nodeId: doc.root.nodeId, selector: `[data-deskuse-upload="${mark}"]` });
        if (!found || !found.nodeId) throw new BridgeError('STALE_REF', 'The file input is gone from the page.');
        try {
          await act(call, 'DOM.setFileInputFiles', { files, nodeId: found.nodeId });
        } catch (e) {
          if (e instanceof BridgeError) throw e;
          throw new BridgeError(
            'UPLOAD_FAILED',
            `Chrome refused to set the files: ${(e && e.message) || e}. If the message is about ` +
              'file access, the person needs to turn on "Allow access to file URLs" for the DeskUse ' +
              'extension in chrome://extensions.',
          );
        }
        return { element: marked.element, files: files.length };
      });
    } finally {
      try {
        await inPage(tab.id, 'unmarkFileInput', { mark });
      } catch (_) {
        // The page may have navigated.
      }
    }
  },

  // `deskuse chrome-install` wrote new files: load them (an unpacked extension reloads from disk).
  async reload_extension() {
    takeLayers('end');
    await detachAll();
    setTimeout(() => chrome.runtime.reload(), 200);
    return { reloading: true, version: chrome.runtime.getManifest().version };
  },

  async dialog_info(params) {
    await ensureNotPaused();
    const tab = await ownTab(params.tab_id);
    const session = sessions.get(tab.id);
    return { url: tab.url, title: tab.title, dialog: (session && session.dialog) || null };
  },

  async dialog(params, call) {
    // The page draws nothing while its dialog is open.
    return actOnTab(params, call, null, async (tab) => {
      const session = await attach(call, tab.id);
      const answered = session.dialog;
      if (!answered) throw new BridgeError('NO_DIALOG', 'The page shows no dialog.');
      // OK is rated by what the dialog says. The person can have answered that one, and the page
      // can show the next.
      const rated = params.expect_dialog;
      if (rated && ['type', 'message', 'url'].some((key) => answered[key] !== rated[key])) {
        throw new BridgeError('ELEMENT_CHANGED', 'The page now shows another dialog than the one DeskUse checked. It was not answered. Read it and call chrome_dialog again.');
      }
      const args = { accept: !!params.accept };
      if (params.prompt_text !== undefined && params.prompt_text !== null) args.promptText = String(params.prompt_text);
      await act(call, 'Page.handleJavaScriptDialog', args);
      // The page goes on, and may already have opened its next one.
      if (session.dialog === answered) session.dialog = null;
      touch(tab.id);
      const next = session.dialog || (await untilDialog(tab.id, sleep(SETTLE_MS))).dialog;
      return { answered, accepted: args.accept, dialog: next || null };
    });
  },

  // DeskUse's emergency stop, or the person took over there.
  async stop_all() {
    const count = sessions.size;
    stopMark = crypto.randomUUID();
    endCalls(new BridgeError('STOPPED', 'DeskUse was stopped while this call was running. What it had not done yet was not done.'));
    takeLayers('end');
    await detachAll();
    return { detached: count };
  },
};

// ---------------------------------------------------------------------------------------
// Badge, popup, start-up
// ---------------------------------------------------------------------------------------

// Amber means that the AI is in control, here as everywhere in DeskUse.
function updateBadge() {
  let [text, color, textColor] = ['', '#475569', '#ffffff'];
  if (pausedCache === true) [text, color] = ['■', '#dc2626'];
  else if (sessions.size) [text, color, textColor] = ['AI', '#f59e0b', '#0b1220'];
  else if (!port) text = '!';
  chrome.action.setBadgeText({ text }).catch(() => {});
  chrome.action.setBadgeBackgroundColor({ color }).catch(() => {});
  chrome.action.setBadgeTextColor({ color: textColor }).catch(() => {});
}

// What the popup shows.
async function status() {
  const tabs = (await groupTabs()).map((tab) => ({
    id: tab.id,
    title: tab.title || '',
    url: tab.url || '',
    active: tab.active,
    working: worksIn(tab.id),
  }));
  if (!lastActionAt) ({ lastActionAt = 0 } = await chrome.storage.session.get('lastActionAt'));
  return { connected: !!port, last_error: lastPortError, paused: await isPaused(), last_action_at: lastActionAt, tabs };
}

// The messages of the extension's own pages. live.js runs inside of web pages, so what comes from
// a tab is trusted with one thing only: to stop. It gets no answer, and it can neither resume nor
// ask anything. The rest belongs to the popup, which no page can open or reach.
chrome.runtime.onMessage.addListener((message, sender, answer) => {
  if (sender.id !== chrome.runtime.id || !message) return false;
  if (message.type === 'stop') setPaused(true);
  if (sender.tab || sender.url !== chrome.runtime.getURL('popup.html')) return false;
  (async () => {
    if (message.type === 'resume') await setPaused(false);
    if (message.type === 'reconnect') {
      reconnectDelay = 1000;
      connect();
    }
    return status();
  })().then(answer, () => answer(null));
  return true;
});

chrome.alarms.create('deskuse-keepalive', { periodInMinutes: 1 });
chrome.alarms.onAlarm.addListener(() => connect());
chrome.runtime.onStartup.addListener(() => connect());
chrome.runtime.onInstalled.addListener(() => connect());

isPaused().then(() => {
  updateBadge();
  connect();
});
