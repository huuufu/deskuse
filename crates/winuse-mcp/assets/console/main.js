// ---------------------------------------------------------------- putting it together
function onState(state) {
  if (liveScene && state !== 'ready' && state !== 'busy') liveScene.clear();
  soon(renderNow);
}
function renderAll() {
  if (!S.status) return;
  renderNow();
  renderNotices();
  renderApprovalsView();
  renderTimeline();
  renderPicture();
  renderActivity();
  renderConnect();
  if (view === 'settings') renderSettingsStatic();
  if (view === 'diagnostics') renderDiagnostics();
  firstView();
  if (viewIsEmpty) { viewIsEmpty = false; onView(true); }
}
// The person comes back to the page. What they, or an agent, have done meanwhile makes no event
// here when it was done without this server.
function lookAgain() {
  if (document.hidden) return;
  if (view === 'recipes') loadRecipes();
  if (view === 'connect') loadClients();
}
// The page opens on Connect until a client has been here, and on Live after that. An address
// with a view in it, or a person who has gone somewhere, decides instead.
let firstViewDone = false;
function firstView() {
  if (firstViewDone) return;
  firstViewDone = true;
  if (chosenByPerson) return;
  if (!S.clientSeen) { landedOnConnect = true; location.replace('#/connect'); } else if (!readRoute()) location.replace('#/live');
}
// A view was opened, or its address got another ending.
function onView(changed) {
  if (changed) {
    renderNotices();
    if (view !== 'activity') { openEntry = null; show($('drawer'), false); app.classList.remove('has-drawer'); coverList(); }
    if (view !== 'live') { liveScene.clear(); pastId = ''; }
    if (view === 'live') { shownFrame = null; renderPicture(); renderStrip(); renderTimeline(); renderAsk(); }
    if (view === 'approvals') { renderApprovalsView(); refreshGrants(); }
    if (view === 'recipes') { renderRecipes(); loadRecipes(true); }
    if (view === 'connect') { renderConnect(); clientTrouble.clear(); loadClients(); }
    if (view === 'diagnostics') { renderDiagnostics(); loadDiagnostics(); }
    if (view === 'settings') { renderSettings(); renderSetNav(); }
    if (view === 'activity') renderActivity();
    if (view === 'settings') loadSettings().then(() => { if (viewDetail) showSetting(viewDetail); playDemo(); });
    loadPictures();
    beat();
  } else if (view === 'settings' && viewDetail) {
    showSetting(viewDetail);
  }
  if (view === 'activity' && viewDetail) {
    const entry = entryOf(viewDetail);
    if (entry && entry !== openEntry) { openAction(entry); $('drawerTitle').focus({ preventScroll: true }); }
  } else if (view === 'activity' && openEntry) {
    closeDrawer();
  }
}
function wire() {
  $('unlockForm').addEventListener('submit', unlock);
  $('btnPause').addEventListener('click', pauseAi);
  $('btnStop').addEventListener('click', stopAi);
  $('btnResume').addEventListener('click', () => control('/api/local/control/resume', {}, $('btnResume')));
  $('btnRetry').addEventListener('click', () => { link.retry = RETRY_FIRST_MS; connect(); });
  for (const btn of document.querySelectorAll('[data-dismiss]')) btn.addEventListener('click', () => { dismissed.add(btn.dataset.dismiss); renderNotices(); });

  $('btnBackLive').addEventListener('click', backToLive);
  $('copyPromptBtn').addEventListener('click', (e) => copyText($('samplePrompt').textContent, e.currentTarget));
  $('frameZoom').addEventListener('click', toggleWide);
  document.addEventListener('click', (e) => { const tip = document.querySelector('.info-tip[open]'); if (tip && !tip.contains(e.target)) tip.open = false; });

  $('actSearch').addEventListener('input', (e) => { search = e.target.value.trim(); rowsShown = PAGE_ROWS; renderActivity(); });
  $('actKind').addEventListener('change', (e) => { kindFilter = e.target.value; rowsShown = PAGE_ROWS; renderActivity(); });
  for (const chip of $('actFilter').children) chip.addEventListener('click', () => setFilter(chip.dataset.filter));
  $('statFailed').addEventListener('click', () => setFilter(filter === 'failed' ? 'all' : 'failed'));
  $('btnClearFilter').addEventListener('click', () => { search = ''; kindFilter = ''; $('actSearch').value = ''; $('actKind').value = ''; setFilter('all'); $('actSearch').focus(); });
  $('btnOlder').addEventListener('click', () => { rowsShown += PAGE_ROWS; if (S.log.length < rowsShown && S.more) loadOlder(); else renderActivity(); });
  $('chart').addEventListener('pointermove', (e) => chartTip(e.target.closest('.col')));
  $('chart').addEventListener('pointerleave', () => chartTip(null));
  $('chart').addEventListener('click', (e) => { const col = e.target.closest('.col'); const entry = col && entryOf(col.dataset.key); if (entry) openAction(entry); });
  $('drawerClose').addEventListener('click', closeDrawer);
  // The list does not react under the drawer; a click there goes to the view itself.
  document.querySelector('[data-view-id="activity"]').addEventListener('click', (e) => { if (e.target === e.currentTarget) closeDrawer(); });
  drawerCovers.addEventListener('change', coverList);
  $('drawerPrev').addEventListener('click', () => moveDrawer(-1));
  $('drawerNext').addEventListener('click', () => moveDrawer(1));
  $('drawerCopy').addEventListener('click', (e) => { if (openEntry) copyText(entryJson(openEntry), e.currentTarget); });
  for (const btn of $('drawerWhich').children) btn.addEventListener('click', () => { shotChoice = btn.dataset.which; renderDrawer(); });

  $('btnRevokeAll').addEventListener('click', (e) => revoke({ all: true }, e.currentTarget));

  $('copyRecipePrompt').addEventListener('click', (e) => copyText($('recipePrompt').textContent, e.currentTarget));

  $('copyUrlBtn').addEventListener('click', (e) => copyText(S.status ? String(S.status.mcp_url || '') : '', e.currentTarget));
  $('copyCodeBtn').addEventListener('click', (e) => copyText(S.status && S.status.pairing ? String(S.status.pairing.code || '') : '', e.currentTarget));
  $('copyStdioBtn').addEventListener('click', (e) => copyText($('stdioSnippet').textContent, e.currentTarget));
  $('rotateBtn').addEventListener('click', async (e) => { if (await post('/api/local/pairing/rotate', {}, e.currentTarget)) toast('web.toast.rotated'); });
  $('setupRetry').addEventListener('click', (e) => restartTunnel(e.currentTarget));
  wireTabs();

  $('setSearch').addEventListener('input', findSettings);
  document.querySelector('[data-view-id="settings"]').addEventListener('scroll', () => soon(spyGroups), { passive: true });
  $('keysSwitch').addEventListener('click', () => { remember(KEYS_KEY, singleKeys() ? 'off' : 'on'); renderSettingsStatic(); });
  $('demoPlay').addEventListener('click', playDemo);
  $('autostartBtn').addEventListener('click', (e) => post('/api/local/autostart', { enabled: !(S.status && S.status.autostart && S.status.autostart.enabled) }, e.currentTarget));
  $('reconnectBtn').addEventListener('click', (e) => restartTunnel(e.currentTarget));
  $('switchAccountBtn').addEventListener('click', () => confirmFirst(t('web.tunnel.switch_title'), t('web.tunnel.switch_confirm'), t('web.tunnel.switch_ok'), () => post('/api/local/tunnel/reset-tsnet', {}, $('switchAccountBtn'))));

  $('diagRefresh').addEventListener('click', (e) => { refreshStatus(); loadDiagnostics(e.currentTarget); });
  $('diagCopy').addEventListener('click', (e) => copyReport(e.currentTarget));

  $('btnPalette').addEventListener('click', openPalette);
  $('paletteInput').addEventListener('input', renderPalette);
  $('paletteInput').addEventListener('keydown', paletteKeys);
  document.addEventListener('keydown', onKey);
  for (const dlg of document.querySelectorAll('dialog')) {
    dlg.addEventListener('click', (e) => { if (e.target === dlg) dlg.close('cancel'); }); // click on the backdrop
    dlg.addEventListener('close', () => settle(press, press.at));
  }
  addEventListener('hashchange', () => { chosenByPerson = chosenByPerson || firstViewDone; applyRoute(); });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) { loadPictures(); soon(renderAll); beat(); lookAgain(); } });
  addEventListener('focus', lookAgain);
}
// Language switched in the browser: static texts were applied again by i18n.js already; redo
// everything these scripts wrote from catalog keys.
I18N.onChange(() => {
  $('lockErr').textContent = lockErrKey ? t(lockErrKey) : '';
  renderLegend();
  renderViewTitle();
  renderTitle();
  liveScene.words();
  if (demoScene) demoScene.words();
  shownState = '';
  announced = '';
  if (S.status) {
    renderAll();
    renderSettings(true);
    renderSetNav();
    renderGrants();
    renderRecipes();
    renderClients();
    if (openEntry) renderDrawer();
  } else {
    renderNow();
  }
});

liveScene = createScene($('scene'));
liveScene.onElsewhere = (away) => show($('stageElsewhere'), away);
wire();
renderLegend();
if (readRoute()) chosenByPerson = true;
applyRoute();
if (getToken()) { app.inert = false; connect(); } else { showLock(); }
