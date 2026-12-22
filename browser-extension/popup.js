// The popup of the DeskUse Browser Bridge: what DeskUse is doing in Chrome, Stop and Resume, and
// the tabs it may use. Everything a page or the server has a say in is set as text, never as HTML.
'use strict';

const REFRESH_MS = 1000;
const GUIDE = 'https://huuufu.github.io/deskuse/';
// The languages that the guide is translated into; the others get the English one.
const GUIDES = { 'zh-CN': 'zh-cn/', 'zh-TW': 'zh-cn/', ja: 'ja/' };

const byId = (id) => document.getElementById(id);
const text = (key, ...values) => chrome.i18n.getMessage(key, values);
const language = text('language');

// "3 minutes ago", in the language of the other texts.
function timeAgo(then) {
  const seconds = Math.max(0, Math.round((Date.now() - then) / 1000));
  const format = new Intl.RelativeTimeFormat(language, { numeric: 'auto' });
  if (seconds < 10) return format.format(0, 'second');
  if (seconds < 60) return format.format(-seconds, 'second');
  if (seconds < 3600) return format.format(-Math.floor(seconds / 60), 'minute');
  if (seconds < 86400) return format.format(-Math.floor(seconds / 3600), 'hour');
  return format.format(-Math.floor(seconds / 86400), 'day');
}

// What to say about the state, and the help that goes with it.
function describe({ paused, connected, last_error, tabs }) {
  const working = tabs.filter((tab) => tab.working).length;
  if (paused) return { state: 'stopped', title: text('stateStopped'), detail: text('stoppedDetail') };
  if (!connected) return { state: 'offline', title: text('stateOffline'), detail: text('offlineDetail'), error: last_error };
  if (!working) return { state: 'ready', title: text('stateReady'), detail: text('readyDetail') };
  const detail = working === 1 ? text('workingOne') : text('workingMany', String(working));
  return { state: 'working', title: text('stateWorking'), detail };
}

function setText(id, value) {
  const el = byId(id);
  // Only what is new: a screen reader reads out every change.
  if (el.textContent !== value) el.textContent = value;
  el.hidden = !value;
}

function hostOf(url) {
  try {
    return new URL(url).host || new URL(url).protocol;
  } catch (_) {
    return '';
  }
}

function add(parent, tag, className, content = '') {
  const el = document.createElement(tag);
  el.className = className;
  el.textContent = content;
  parent.append(el);
  return el;
}

let shownTabs = '';

function showTabs(tabs) {
  // The list stays as it is while nothing in it changes, with the keyboard focus on it.
  const now = JSON.stringify(tabs);
  if (now === shownTabs) return;
  shownTabs = now;
  setText('count', String(tabs.length || ''));
  setText('empty', tabs.length ? '' : text('tabsEmpty'));
  const focused = document.activeElement && document.activeElement.dataset.tab;
  byId('tabs').replaceChildren(...tabs.map(({ id, title, url, working }) => {
    const host = hostOf(url);
    const row = document.createElement('li');
    const button = add(row, 'button', '');
    button.type = 'button';
    button.dataset.tab = id;
    button.title = title;
    add(button, 'span', 'letter', [...(host.replace(/^www\./, '') || '?')][0].toUpperCase()).ariaHidden = 'true';
    const names = add(button, 'span', 'names');
    add(names, 'span', 'title', title || host);
    add(names, 'span', 'host', host);
    if (working) add(button, 'span', 'chip', text('tabInUse'));
    button.addEventListener('click', () => goTo(id));
    return row;
  }));
  if (focused) byId('tabs').querySelector(`[data-tab="${CSS.escape(focused)}"]`)?.focus();
}

async function goTo(tabId) {
  const tab = await chrome.tabs.update(tabId, { active: true });
  await chrome.windows.update(tab.windowId, { focused: true });
  window.close();
}

function show(status) {
  // No answer: the extension has just been updated or reloaded, and this popup is of the old one.
  if (!status) return;
  const { state, title, detail, error = '' } = describe(status);
  byId('state').dataset.state = state;
  setText('title', title);
  setText('detail', detail);
  setText('error', error);
  // Two buttons, and never one that changes its meaning: a second click on Stop must not resume.
  byId('stop').disabled = status.paused;
  byId('resume').disabled = !status.paused;
  showTabs(status.tabs);
  setText('last', status.last_action_at ? text('lastAction', timeAgo(status.last_action_at)) : text('lastActionNone'));
}

let asked = 0;

async function ask(type) {
  const turn = ++asked;
  const status = await chrome.runtime.sendMessage({ type }).catch(() => null);
  // An answer from before the last click says nothing any more.
  if (turn === asked) show(status);
}

document.documentElement.lang = language;
byId('stop').lastElementChild.textContent = text('btnStop');
byId('resume').lastElementChild.textContent = text('btnResume');
setText('tabs-title', text('tabsTitle'));
setText('hint', text('hint'));
setText('guide-text', text('guide'));
byId('guide').href = `${GUIDE}${GUIDES[language] || ''}guides/chrome-extension/`;
byId('stop').addEventListener('click', () => ask('stop'));
byId('resume').addEventListener('click', () => ask('resume'));
ask('reconnect');
setInterval(() => ask('status'), REFRESH_MS);
