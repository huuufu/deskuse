// Shared runtime i18n for the DeskUse web pages (console, sign-in bridge, OAuth pages).
// Inlined at the end of the page body by crates/winuse-mcp/src/web.rs, after the JSON data
// block with id "winuse-i18n" (type application/json) that carries the texts of the page: in
// every language on the small pages, in the language of the page on the console. A language
// that is not there is fetched from the same page in that language ("?lang=<tag>").
//
// Markup contract (see locales/README.md):
//   data-i18n="key"              element text            (textContent)
//   data-i18n-html="key"         text with <strong>/<code> only (everything else is escaped)
//   data-i18n-placeholder|alt|title|aria-label="key"     attribute value (setAttribute)
//   data-i18n-texts='{"en":..}'  a server message rendered in every locale
//   <select data-lang-switch>    language switcher (filled and wired here)
//   <html data-title-key="key">  document.title
//   <a data-doc="path/">         link into the docs site; the href follows the language
//                                (<html data-docs-base="https://.../" data-docs-locales="zh-cn ja">)
// The server pre-renders everything in its own locale, so pages work without this script;
// it only re-applies texts when the visitor picked another language (kept in localStorage).
//
// Security: catalog text is untrusted input. It is only ever written with textContent /
// setAttribute, or through rich(), which HTML-escapes first.
window.WinUseI18n = (function () {
  'use strict';

  var STORE_KEY = 'winuse_lang';
  var ATTRS = ['placeholder', 'alt', 'title', 'aria-label'];
  var data = { fallback: 'en', locales: [], catalogs: {} };
  try {
    data = JSON.parse(document.getElementById('winuse-i18n').textContent);
  } catch (_) {}

  var root = document.documentElement;
  var listeners = [];
  var docsBase = root.getAttribute('data-docs-base') || '';
  var docsLocales = (root.getAttribute('data-docs-locales') || '').split(' ');

  function own(obj, key) {
    return obj != null && Object.prototype.hasOwnProperty.call(obj, key);
  }
  function supported(tag) {
    return data.locales.some(function (loc) {
      return loc.tag === tag;
    });
  }
  // Calls done(true) when the texts of `tag` are there.
  function load(tag, done) {
    if (own(data.catalogs, tag)) {
      done(true);
      return;
    }
    fetch(location.pathname + '?lang=' + encodeURIComponent(tag))
      .then(function (r) {
        return r.text();
      })
      .then(function (html) {
        var page = new DOMParser().parseFromString(html, 'text/html');
        var got = JSON.parse(page.getElementById('winuse-i18n').textContent);
        if (own(got.catalogs, tag)) data.catalogs[tag] = got.catalogs[tag];
      })
      .catch(function () {})
      .then(function () {
        done(own(data.catalogs, tag));
      });
  }
  function stored() {
    try {
      return localStorage.getItem(STORE_KEY) || '';
    } catch (_) {
      return '';
    }
  }

  var serverLang = root.getAttribute('lang') || data.fallback;
  var lang = own(data.catalogs, serverLang) ? serverLang : data.fallback;

  // Catalog text for `key` in the current language, then the fallback language, then the key.
  // `params` fills {name} placeholders in a single pass (values are never re-scanned).
  function t(key, params) {
    var text = own(data.catalogs[lang], key)
      ? data.catalogs[lang][key]
      : own(data.catalogs[data.fallback], key)
        ? data.catalogs[data.fallback][key]
        : key;
    if (params) {
      text = text.replace(/\{([a-z_][a-z0-9_]*)\}/g, function (match, name) {
        return own(params, name) ? String(params[name]) : match;
      });
    }
    return text;
  }

  function esc(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  // Escape everything, then re-enable only bare <strong> and <code> tags.
  function rich(text) {
    return esc(text).replace(/&lt;(\/?)(strong|code)&gt;/g, '<$1$2>');
  }

  // Pick the current language from a {tag: text} map sent by the server.
  function pick(map, fallbackText) {
    if (own(map, lang)) return String(map[lang]);
    if (own(map, data.fallback)) return String(map[data.fallback]);
    return fallbackText == null ? '' : String(fallbackText);
  }

  // Address of a docs page in the current language. The site keeps English at its root and one
  // folder per translated language; a language the site does not have falls back to English.
  function docsUrl(path) {
    var folder = lang.toLowerCase();
    return docsBase + (docsLocales.indexOf(folder) >= 0 ? folder + '/' : '') + String(path || '');
  }

  function each(scope, selector, fn) {
    var list = scope.querySelectorAll(selector);
    for (var i = 0; i < list.length; i++) fn(list[i]);
  }

  function syncSwitchers() {
    each(document, 'select[data-lang-switch]', function (sel) {
      sel.value = lang;
    });
  }

  function apply(scope) {
    scope = scope || document;
    root.setAttribute('lang', lang);
    var titleKey = root.getAttribute('data-title-key');
    if (titleKey) document.title = t(titleKey);
    each(scope, '[data-i18n]', function (el) {
      el.textContent = t(el.getAttribute('data-i18n'));
    });
    each(scope, '[data-i18n-html]', function (el) {
      el.innerHTML = rich(t(el.getAttribute('data-i18n-html')));
    });
    ATTRS.forEach(function (attr) {
      each(scope, '[data-i18n-' + attr + ']', function (el) {
        el.setAttribute(attr, t(el.getAttribute('data-i18n-' + attr)));
      });
    });
    each(scope, '[data-i18n-texts]', function (el) {
      try {
        el.textContent = pick(JSON.parse(el.getAttribute('data-i18n-texts')), el.textContent);
      } catch (_) {}
    });
    if (docsBase) {
      each(scope, 'a[data-doc]', function (el) {
        el.setAttribute('href', docsUrl(el.getAttribute('data-doc')));
      });
    }
    syncSwitchers();
  }

  // Show the page in `tag`. When its texts cannot be had, everything stays as it is.
  function change(tag, then) {
    load(tag, function (ok) {
      if (ok) {
        lang = tag;
        apply();
        listeners.forEach(function (fn) {
          try {
            fn(lang);
          } catch (_) {}
        });
      }
      syncSwitchers();
      if (then) then();
    });
  }
  function setLang(tag) {
    if (!supported(tag) || tag === lang) {
      syncSwitchers();
      return;
    }
    try {
      localStorage.setItem(STORE_KEY, tag);
    } catch (_) {}
    change(tag);
  }

  each(document, 'select[data-lang-switch]', function (sel) {
    sel.textContent = '';
    data.locales.forEach(function (loc) {
      var opt = document.createElement('option');
      opt.value = loc.tag;
      opt.textContent = loc.name;
      sel.appendChild(opt);
    });
    if (data.locales.length < 2) sel.style.display = 'none';
    sel.addEventListener('change', function () {
      setLang(sel.value);
    });
  });

  // theme.js hides the text while a stored language is about to replace the server's.
  function reveal() {
    root.classList.remove('i18n-pending');
  }
  syncSwitchers();
  if (supported(stored()) && stored() !== lang) change(stored(), reveal);
  else reveal();

  return {
    t: t,
    esc: esc,
    rich: rich,
    pick: pick,
    apply: apply,
    docsUrl: docsUrl,
    setLang: setLang,
    lang: function () {
      return lang;
    },
    locales: function () {
      return data.locales.slice();
    },
    onChange: function (fn) {
      listeners.push(fn);
    }
  };
})();
