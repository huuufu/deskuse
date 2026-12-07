// Theme bootstrap for every DeskUse page. Inlined in <head>, before the first paint, so a
// stored choice never flashes the other theme.
//   no data-theme attribute  = follow the OS (the brand tokens handle prefers-color-scheme)
//   data-theme="light|dark"  = the visitor's choice, kept in localStorage ("winuse_theme")
// Buttons: <button data-theme-set="system|light|dark"> get aria-pressed and are wired here.
// Also marks the document as script-enabled (class "js") and hides the text for a moment when
// i18n.js is about to switch it to the language the visitor chose earlier.
(function () {
  'use strict';
  var KEY = 'winuse_theme';
  var root = document.documentElement;
  function stored() {
    try {
      var v = localStorage.getItem(KEY);
      return v === 'light' || v === 'dark' ? v : '';
    } catch (_) {
      return '';
    }
  }
  function apply(v) {
    if (v) root.setAttribute('data-theme', v);
    else root.removeAttribute('data-theme');
  }
  function sync() {
    var cur = stored() || 'system';
    var list = document.querySelectorAll('[data-theme-set]');
    for (var i = 0; i < list.length; i++) {
      list[i].setAttribute('aria-pressed', list[i].getAttribute('data-theme-set') === cur ? 'true' : 'false');
    }
  }
  function set(v) {
    var choice = v === 'light' || v === 'dark' ? v : '';
    try {
      if (choice) localStorage.setItem(KEY, choice);
      else localStorage.removeItem(KEY);
    } catch (_) {}
    apply(choice);
    sync();
  }
  apply(stored());
  root.classList.add('js');
  try {
    var lang = localStorage.getItem('winuse_lang');
    if (lang && lang !== root.getAttribute('lang')) root.classList.add('i18n-pending');
  } catch (_) {}
  document.addEventListener('DOMContentLoaded', function () {
    var list = document.querySelectorAll('[data-theme-set]');
    for (var i = 0; i < list.length; i++) {
      list[i].addEventListener('click', function () {
        set(this.getAttribute('data-theme-set'));
      });
    }
    sync();
  });
  window.WinUseTheme = {
    set: set,
    get: function () {
      return stored() || 'system';
    }
  };
})();
