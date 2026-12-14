'use strict';
const t = (key, sub) => chrome.i18n.getMessage(key, sub);

function render(s) {
  const state = document.getElementById('state');
  state.className = 'state';
  if (!s || s.error) {
    state.textContent = (s && s.error) || '?';
    state.classList.add('off');
    return;
  }
  if (s.paused) {
    state.textContent = t('statusPaused');
    state.classList.add('paused');
  } else if (!s.connected) {
    state.textContent = t('statusDisconnected');
    state.classList.add('off');
  } else if (s.working_tabs) {
    state.textContent = t('statusConnected') + ' ' + t('statusWorking', [String(s.working_tabs)]);
  } else {
    state.textContent = t('statusConnected') + ' ' + t('statusIdle');
  }
  document.getElementById('tabs').textContent = t('groupTabs', [String(s.group_tabs)]);
  document.getElementById('stop').disabled = !!s.paused;
  document.getElementById('resume').disabled = !s.paused;
  document.getElementById('err').textContent = !s.connected && s.last_error ? s.last_error : '';
}

function send(type) {
  chrome.runtime.sendMessage({ type }, render);
}

document.getElementById('title').textContent = t('popupTitle');
document.getElementById('stop').textContent = t('btnStop');
document.getElementById('resume').textContent = t('btnResume');
document.getElementById('hint').textContent = t('hint');
document.getElementById('stop').addEventListener('click', () => send('stop'));
document.getElementById('resume').addEventListener('click', () => send('resume'));
send('reconnect');
