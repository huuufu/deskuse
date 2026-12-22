// ---------------------------------------------------------------- connect a client
const TAB_KEY = 'winuse_guide_tab';
const PROVIDER_KEY = {
  none: 'web.provider.none',
  tsnet_embedded: 'web.provider.tsnet',
  tailscale_funnel: 'web.provider.tailscale',
  cloudflare_quick: 'web.provider.cloudflare_quick',
  cloudflare_named: 'web.provider.cloudflare_named'
};
const PHASE_KEY = {
  idle: 'web.phase.idle',
  starting: 'web.phase.starting',
  needs_login: 'web.phase.needs_login',
  needs_funnel_enable: 'web.phase.needs_funnel',
  issuing_cert: 'web.phase.issuing_cert',
  ready: 'web.phase.ready',
  error: 'web.phase.error'
};
const REACH_VIEW = {
  local: { title: 'web.reach.local.title', icon: 'i-pc', note: 'web.connect.note_local' },
  own: { title: 'web.reach.own.title', icon: 'i-globe', note: 'web.connect.note_own' },
  starting: { title: 'web.reach.starting.title', icon: 'i-clock', note: 'web.connect.note_local' },
  setup: { title: 'web.reach.setup.title', icon: 'i-clock', note: 'web.connect.note_local' },
  public: { title: 'web.reach.public.title', icon: 'i-globe', note: 'web.connect.note_public' },
  temporary: { title: 'web.reach.temporary.title', icon: 'i-globe', note: 'web.connect.note_temporary' },
  error: { title: 'web.reach.error.title', icon: 'i-alert', note: 'web.connect.note_local' }
};
const SETUP_STEP = { needs_login: 1, needs_funnel_enable: 2, issuing_cert: 3 };
const ARRIVED_MS = 1800; // "your client is here" stays this long before the page moves on

function reachKind(provider, phase, tun) {
  if (phase === 'ready') return provider === 'none' ? 'own' : (tun.permanent ? 'public' : 'temporary');
  if (phase === 'error') return 'error';
  if (SETUP_STEP[phase]) return 'setup';
  if (phase === 'idle' || provider === 'none') return 'local';
  return 'starting';
}
function tunnelNow(d) {
  const tun = (d.runtime && d.runtime.tunnel) || {};
  const provider = String(tun.provider || (d.runtime && d.runtime.tunnel_provider) || 'none');
  const phase = String(tun.phase || 'idle');
  return { tun: tun, provider: provider, phase: phase, kind: reachKind(provider, phase, tun), text: (PROVIDER_KEY[provider] ? t(PROVIDER_KEY[provider]) : provider) + ' · ' + (PHASE_KEY[phase] ? t(PHASE_KEY[phase]) : phase) };
}
function renderConnect() {
  const d = S.status;
  if (view !== 'connect' || !d) return;
  const { tun, provider, phase, kind } = tunnelNow(d);
  const at = REACH_VIEW[kind];
  const step = SETUP_STEP[phase] || 0;
  // Server status text: every compiled locale is in message_i18n; diagnostics only have a plain message.
  const serverMsg = I18N.pick(tun.message_i18n, tun.message ? String(tun.message) : '');

  // auth.require_auth / auth.require_pairing_code can be switched off in config.json. Then the
  // usual "a client needs the pairing code" would be false, so the page says what is true.
  // (A server that does not send the two fields is treated as the default: both on.)
  const authOn = d.require_auth !== false;
  const pairOn = d.require_pairing_code !== false;
  const open = kind === 'public' && !(authOn && pairOn);
  show($('authOff'), !authOn);
  show($('pairOff'), authOn && !pairOn);
  show($('pairBox'), authOn && pairOn);
  // The steps follow the same two settings: no "type the pairing code" when pairing codes are
  // off, and no consent page when the server asks for no sign-in at all.
  setRich($('guideRemote2'), authOn ? 'web.guide.remote.step2' : 'web.guide.no_auth');
  setRich($('guideRemote3'), pairOn ? 'web.guide.remote.step3' : 'web.guide.remote.step3_no_code');
  show($('guideRemote3'), authOn);
  setRich($('guideGemini3'), !authOn ? 'web.guide.no_auth' : (pairOn ? 'web.guide.gemini.step3' : 'web.guide.gemini.step3_no_code'));

  setAttr($('tileReach'), 'data-tone', open || kind === 'error' ? 'error' : (kind === 'public' || kind === 'temporary' || kind === 'own' ? 'ok' : 'neutral'));
  setAttr($('reachIcon'), 'href', '#' + at.icon);
  setText($('reachTitle'), kind === 'setup' ? t('web.reach.setup.title', { n: step }) : t(at.title));
  setText($('mcpNote'), open ? t('web.connect.note_public_open') : t(at.note));
  show($('needPublic'), kind === 'local');
  const url = String(d.mcp_url || '');
  setText($('mcpUrl'), url);
  $('copyUrlBtn').disabled = !url;
  renderPairCode(d.pairing && d.pairing.code ? String(d.pairing.code) : '');
  renderPairTtl();
  renderSetup(tun, provider, phase, kind, step, serverMsg);
  renderWaiting();
}
// Guided setup: only while a tunnel is on its way. The four steps are the Tailscale flow.
function renderSetup(tun, provider, phase, kind, step, serverMsg) {
  const inSetup = kind === 'setup' || kind === 'starting' || kind === 'error';
  show($('setup'), inSetup);
  if (!inSetup) return;
  const tailscale = provider === 'tsnet_embedded' || provider === 'tailscale_funnel';
  setAttr($('setup'), 'data-tone', kind === 'error' ? 'error' : 'info');
  // The steps describe the first-time Tailscale flow; a failed tunnel only needs the message.
  setText($('setupTitle'), t(kind === 'error' ? 'web.reach.error.title' : 'web.setup.title'));
  show($('setupSteps'), tailscale && kind !== 'error');
  show($('setupIntro'), tailscale && kind !== 'error');
  Array.from($('setupSteps').children).forEach((item, i) => {
    const n = i + 1;
    const status = step === 0 ? 'todo' : (n < step ? 'done' : (n === step ? 'current' : 'todo'));
    setAttr(item, 'data-status', status);
    if (status === 'current') item.setAttribute('aria-current', 'step'); else item.removeAttribute('aria-current');
  });
  // One sentence per state. While starting and while the certificate is requested, the
  // server's own status line says it best (it names the helper and the domain); the catalog
  // text is the fallback. Sign-in and Funnel get the instruction and a button instead.
  let desc = serverMsg || t('web.setup.starting');
  let msg = '';
  let linkKey = '';
  if (phase === 'needs_login') { desc = t('web.setup.login'); linkKey = 'web.setup.login_btn'; }
  else if (phase === 'needs_funnel_enable') { desc = t('web.setup.funnel'); linkKey = 'web.setup.funnel_btn'; }
  else if (phase === 'issuing_cert') { desc = serverMsg || t('web.setup.cert'); }
  else if (kind === 'error') { desc = serverMsg || t('web.setup.error_fallback'); }
  const url = linkKey ? safeHttpUrl(tun.action_url) : '';
  if (linkKey && !url) msg = t('web.setup.no_link');
  setText($('setupDesc'), desc);
  setText($('setupMsg'), msg);
  show($('setupMsg'), !!msg);
  const link = $('setupLink');
  if (url) { setAttr(link, 'href', url); setText($('setupLinkText'), t(linkKey)); } else { link.removeAttribute('href'); }
  show(link, !!url);
  show($('setupRetry'), kind === 'error');
}
function renderPairCode(code) {
  const box = $('pairCode');
  const clean = /^\d{6}$/.test(code) ? code : '';
  setText(box.children[0], clean ? clean.slice(0, 3) : '–––');
  setText(box.children[1], clean ? clean.slice(3) : '–––');
  if (clean) setAttr(box, 'aria-label', clean.split('').join(' ')); else box.removeAttribute('aria-label');
  $('copyCodeBtn').disabled = !clean;
}
function renderPairTtl() {
  const tag = $('pairTtl');
  const exp = S.status && S.status.pairing ? Date.parse(S.status.pairing.expires_at) : NaN;
  const left = isNaN(exp) ? -1 : (exp - Date.now()) / 1000;
  show(tag, left > 0 && link.kind !== 'lost');
  if (left > 0) setText(tag, t('web.connect.pair_ttl', { time: mmss(left) }));
}

const lastRequest = () => S.askedAt ? t('web.client.last_request', { ago: agoText((Date.now() - S.askedAt) / 1000) }) : '';
// The line that waits for the client. An agent on this PC runs a server of its own, so the
// line does not promise to see it.
let landedOnConnect = false;
let arrivedTimer = 0;
let lastAsked = 0;
function renderWaiting() {
  if (view !== 'connect' || !S.status) return;
  const local = $('tabLocal').getAttribute('aria-selected') === 'true';
  let state = S.clientSeen ? 'here' : (local ? 'local' : 'waiting');
  if (link.kind === 'lost') state = 'lost';
  setAttr($('waiting'), 'data-state', state);
  const words = {
    waiting: ['web.wait.title', 'web.wait.desc'],
    local: ['web.wait.local', 'web.wait.local_desc'],
    here: ['web.wait.here', ''],
    lost: ['web.state.offline', 'web.offline.desc']
  }[state];
  setText($('waitTitle'), t(words[0]));
  setText($('waitDesc'), state === 'here' ? (arrivedTimer ? t('web.wait.moving_on') : lastRequest()) : t(words[1]));
  show($('waitLive'), state === 'here' && !arrivedTimer);
  if (state === 'here') {
    if (landedOnConnect) {
      landedOnConnect = false;
      arrivedTimer = setTimeout(() => {
        arrivedTimer = 0;
        // Not under the hands of a person who is doing something here.
        if (view === 'connect' && !$('connect').contains(document.activeElement)) { go('live'); chosenByPerson = false; }
        else renderWaiting();
      }, ARRIVED_MS);
      renderWaiting();
    }
  } else if (link.kind === 'live' && Date.now() - lastAsked > 1500) {
    // A client that only signs in and lists the tools makes no event.
    lastAsked = Date.now();
    refreshStatus();
  }
}

// The clients on this PC. DeskUse can write its entry into their files.
let clients = [];
let temporary = false; // this program runs from a folder that Windows empties: no client may start it
const clientTrouble = new Map(); // id -> why a change was not made, and the state it was left in
const clientsNew = new Set(); // added on this page: they have to be started again
const PROBLEM = { by_hand: 'web.clients.err_by_hand', client_refused: 'web.clients.err_refused', busy: 'web.clients.err_busy' };
const PROBLEM_SAYS_ALL = ['by_hand', 'busy'];
async function loadClients() {
  try { takeClients(await getJson('/api/local/clients')); } catch (_) {}
}
function takeClients(d) {
  if (!d) return;
  clients = d.clients || [];
  temporary = !!d.temporary;
  if (d.command) setText($('stdioSnippet'), JSON.stringify({ mcpServers: { deskuse: { command: d.command, args: d.args } } }, null, 2));
  // What went wrong is of no use any more when somebody has repaired it.
  for (const c of clients) if (clientTrouble.has(c.id) && clientTrouble.get(c.id).state !== c.state) clientTrouble.delete(c.id);
  renderClients();
}
function renderClients() {
  show($('localClients'), clients.length > 0);
  show($('temporaryNote'), temporary);
  show($('byHand'), !temporary);
  show($('byHandTitle'), clients.length > 0);
  syncList($('clientList'), clients, (c) => c.id, (c) => JSON.stringify([c.state, c.command, c.other_settings, clientTrouble.get(c.id), clientsNew.has(c.id), temporary]), clientRow);
}
function clientRow(c) {
  const li = el('li');
  li.dataset.state = c.state;
  const mark = el('span', 'kind-ico');
  mark.appendChild(icon(c.state === 'added' ? 'i-check' : 'i-terminal'));
  const text = el('span', 'grant-text');
  text.tabIndex = -1;
  text.dataset.focus = '';
  const command = { command: visible(c.command || '') };
  const state = { not_added: t('web.clients.none'), added: t(c.other_settings ? 'web.clients.other_settings' : clientsNew.has(c.id) ? 'web.clients.restart' : 'web.clients.added'), moved: t('web.clients.moved', command), other: t('web.clients.other', command), unreadable: t('web.clients.unreadable') }[c.state] || '';
  const trouble = clientTrouble.get(c.id);
  const about = el('span', 'small muted', trouble ? t(PROBLEM[trouble.problem] || 'web.clients.err_failed') : state);
  about.title = [c.file, trouble ? trouble.detail : c.why].filter(Boolean).join('\n');
  text.append(el('b', '', c.name), about);
  // The words of a program, which the text above is not enough for.
  if (trouble && trouble.detail && !PROBLEM_SAYS_ALL.includes(trouble.problem)) { const why = el('span', 'small muted mono', visible(trouble.detail)); why.lang = 'en'; text.appendChild(why); }
  li.append(mark, text);
  const act = (label, remove, primary) => { const b = button('btn btn--sm' + (primary ? ' btn--primary' : ''), label, () => connectClient(c, remove, b)); b.setAttribute('aria-label', label + ' · ' + c.name); li.appendChild(b); };
  if (c.state === 'added') act(t('web.clients.remove'), true, false);
  if (temporary) return li;
  if (c.state === 'not_added') act(t('web.clients.add'), false, true);
  if (c.state === 'moved' || c.other_settings) act(t('web.clients.use_this'), false, true);
  if (c.state === 'other') act(t('web.clients.replace'), false, false);
  return li;
}
async function connectClient(c, remove, btn) {
  const d = await post('/api/local/clients/connect', { id: c.id, remove: remove }, btn);
  if (!d) { loadClients(); return; } // it may have been done all the same
  clientTrouble.delete(c.id);
  const now = (d.clients || []).find((k) => k.id === c.id);
  // The page says of a temporary folder what there is to say.
  if (d.problem && d.problem !== 'temporary' && now) clientTrouble.set(c.id, { problem: d.problem, detail: String(d.detail || ''), state: now.state });
  if (remove || d.problem) clientsNew.delete(c.id); else clientsNew.add(c.id);
  takeClients(d);
}

function selectTab(tab, focus) {
  for (const item of document.querySelectorAll('.tabs [role="tab"]')) {
    const on = item === tab;
    item.setAttribute('aria-selected', on ? 'true' : 'false');
    item.tabIndex = on ? 0 : -1;
    $(item.getAttribute('aria-controls')).hidden = !on;
  }
  if (focus) tab.focus();
  // An agent on this PC needs neither the address nor the code.
  show($('connectSide'), tab.id !== 'tabLocal');
  remember(TAB_KEY, tab.id);
  renderWaiting();
}
function wireTabs() {
  const tabs = Array.from(document.querySelectorAll('.tabs [role="tab"]'));
  tabs.forEach((tab, i) => {
    tab.addEventListener('click', () => selectTab(tab, false));
    tab.addEventListener('keydown', (e) => {
      let next = -1;
      if (e.key === 'ArrowRight') next = (i + 1) % tabs.length;
      else if (e.key === 'ArrowLeft') next = (i + tabs.length - 1) % tabs.length;
      else if (e.key === 'Home') next = 0;
      else if (e.key === 'End') next = tabs.length - 1;
      if (next >= 0) { e.preventDefault(); selectTab(tabs[next], true); }
    });
  });
  const stored = document.getElementById(recall(TAB_KEY));
  if (stored && tabs.includes(stored)) selectTab(stored, false);
}
async function restartTunnel(btn) {
  if (await post('/api/local/tunnel/restart', {}, btn)) toast('web.toast.reconnect');
}
