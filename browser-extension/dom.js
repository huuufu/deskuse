// DeskUse Browser Bridge: page helpers.
//
// Injected with chrome.scripting into the extension's isolated world of a tab's main frame
// (never into the page's own JavaScript world). It reads the page and hands out short element
// references ("e12") that later calls use to point at the same element again. Nothing here
// sends input events: clicks and keys go through the debugger in background.js, so that the
// page receives them as real input.
//
// background.js also runs this file in frames from other sites, in a private world that the
// debugger creates in the frame (see "Frames from other sites" there). Refs handed out in such
// a world mean nothing to the model and are dropped there.
(() => {
  'use strict';
  // Raise this, and DOM_VERSION in background.js with it, when this file changes: a page that is
  // open keeps the copy it has otherwise.
  const VERSION = 5;
  if (globalThis.__deskuseDom && globalThis.__deskuseDom.version === VERSION) return;

  const refs = new Map(); // "e12" -> WeakRef(element)
  const refOf = new WeakMap(); // element -> "e12"
  let nextRef = 1;

  function refFor(el) {
    let ref = refOf.get(el);
    if (!ref) {
      ref = 'e' + nextRef++;
      refOf.set(el, ref);
      refs.set(ref, new WeakRef(el));
    }
    return ref;
  }

  function byRef(ref) {
    const weak = refs.get(String(ref || '').trim());
    const el = weak && weak.deref();
    return el && el.isConnected ? el : null;
  }

  function clean(text, max) {
    const s = String(text == null ? '' : text).replace(/\s+/g, ' ').trim();
    return s.length > max ? s.slice(0, max - 1) + '…' : s;
  }

  const INPUT_ROLES = {
    button: 'button', submit: 'button', reset: 'button', image: 'button',
    checkbox: 'checkbox', radio: 'radio', range: 'slider', search: 'searchbox',
    file: 'button', color: 'button',
  };
  const TAG_ROLES = {
    BUTTON: 'button', SELECT: 'combobox', TEXTAREA: 'textbox', IMG: 'img', NAV: 'navigation',
    MAIN: 'main', HEADER: 'banner', FOOTER: 'contentinfo', ASIDE: 'complementary', FORM: 'form',
    UL: 'list', OL: 'list', LI: 'listitem', TABLE: 'table', TR: 'row', TH: 'columnheader',
    TD: 'cell', DIALOG: 'dialog', SUMMARY: 'button', OPTION: 'option', LABEL: 'label',
    IFRAME: 'iframe', H1: 'heading', H2: 'heading', H3: 'heading', H4: 'heading',
    H5: 'heading', H6: 'heading', P: 'paragraph', SECTION: 'region', ARTICLE: 'article',
    VIDEO: 'video', AUDIO: 'audio', CANVAS: 'canvas',
  };

  function roleOf(el) {
    const explicit = (el.getAttribute('role') || '').trim().split(/\s+/)[0];
    if (explicit) return explicit;
    if (el.tagName === 'A') return el.hasAttribute('href') ? 'link' : 'generic';
    if (el.tagName === 'INPUT') return INPUT_ROLES[(el.type || 'text').toLowerCase()] || 'textbox';
    if (el.isContentEditable && (!el.parentElement || !el.parentElement.isContentEditable)) return 'textbox';
    return TAG_ROLES[el.tagName] || 'generic';
  }

  function textOfIds(el, attr) {
    const ids = (el.getAttribute(attr) || '').trim().split(/\s+/).filter(Boolean);
    const doc = el.ownerDocument;
    return ids.map((id) => {
      const target = doc.getElementById(id);
      return target ? target.innerText || target.textContent || '' : '';
    }).join(' ');
  }

  function nameOf(el) {
    const aria = el.getAttribute('aria-label');
    if (aria && aria.trim()) return clean(aria, 120);
    const labelled = textOfIds(el, 'aria-labelledby');
    if (labelled.trim()) return clean(labelled, 120);
    const tag = el.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') {
      const type = (el.type || '').toLowerCase();
      if ((type === 'button' || type === 'submit' || type === 'reset') && el.value) return clean(el.value, 120);
      if (el.labels && el.labels.length) return clean(el.labels[0].innerText || el.labels[0].textContent, 120);
      if (el.getAttribute('placeholder')) return clean(el.getAttribute('placeholder'), 120);
      if (el.title) return clean(el.title, 120);
      return '';
    }
    if (tag === 'IMG') return clean(el.getAttribute('alt') || el.title || '', 120);
    const text = el.innerText || el.textContent || '';
    if (text.trim()) return clean(text, 120);
    if (el.title) return clean(el.title, 120);
    const img = el.querySelector && el.querySelector('img[alt]');
    if (img) return clean(img.getAttribute('alt'), 120);
    return '';
  }

  const INTERACTIVE_ROLES = new Set([
    'button', 'link', 'checkbox', 'radio', 'tab', 'menuitem', 'menuitemcheckbox',
    'menuitemradio', 'option', 'switch', 'textbox', 'combobox', 'searchbox', 'slider',
    'spinbutton', 'listbox', 'treeitem', 'gridcell',
  ]);

  function isInteractive(el) {
    if (el.disabled) return false;
    const tag = el.tagName;
    if (tag === 'A' && el.hasAttribute('href')) return true;
    if (tag === 'BUTTON' || tag === 'SELECT' || tag === 'TEXTAREA' || tag === 'SUMMARY') return true;
    if (tag === 'INPUT') return (el.type || '').toLowerCase() !== 'hidden';
    if (el.isContentEditable && (!el.parentElement || !el.parentElement.isContentEditable)) return true;
    if (INTERACTIVE_ROLES.has(roleOf(el))) return true;
    if (el.hasAttribute('onclick')) return true;
    const tabindex = el.getAttribute('tabindex');
    return tabindex !== null && Number(tabindex) >= 0;
  }

  function isVisible(el) {
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 && rect.height <= 0) return false;
    const style = el.ownerDocument.defaultView.getComputedStyle(el);
    if (style.visibility === 'hidden' || style.display === 'none') return false;
    if (Number(style.opacity) === 0) return false;
    return true;
  }

  function isPassword(el) {
    return el.tagName === 'INPUT' && (el.type || '').toLowerCase() === 'password';
  }

  // A shadow root, also a closed one. The extension's world reads closed roots through
  // chrome.dom; the debugger's worlds (no chrome API there) are handed them by background.js
  // (adoptRoot, adoptOwner), so that a page cannot hide a frame or a field from DeskUse by
  // putting it in a closed shadow root.
  const closedRoots = new WeakMap(); // host -> its closed ShadowRoot
  const openOrClosed = globalThis.chrome && chrome.dom && chrome.dom.openOrClosedShadowRoot
    ? (el) => chrome.dom.openOrClosedShadowRoot(el)
    : null;

  function shadowOf(el) {
    if (el.shadowRoot) return el.shadowRoot;
    const known = closedRoots.get(el);
    if (known) return known;
    if (openOrClosed) {
      try {
        return openOrClosed(el) || null;
      } catch (_) {
        return null;
      }
    }
    return null;
  }

  // A closed shadow root that the debugger found. True if this world did not know it yet.
  function adoptRoot(root) {
    if (!root || !root.host || closedRoots.get(root.host) === root) return false;
    closedRoots.set(root.host, root);
    return true;
  }

  // An element that the debugger found (the element of a frame): learn every closed shadow
  // root it sits in.
  function adoptOwner(el) {
    let node = el;
    for (let i = 0; node && i < 64; i++) {
      const root = node.getRootNode();
      if (!root || root === node || !root.host) break;
      if (root.host.shadowRoot !== root) closedRoots.set(root.host, root);
      node = root.host;
    }
  }

  // DeskUse's own picture in the page (live.js, in this same world). To everything in here it is
  // not part of the page.
  const isLayer = (el) => !!globalThis.__deskuseLive && globalThis.__deskuseLive.isLayer(el);

  // A layer that a copy of the extension has left behind when it was unloaded. It takes itself away
  // within a second, which can be too late for a picture.
  function removeStrayLayers() {
    for (const el of [...document.documentElement.children]) {
      if (el.popover !== 'manual' || isLayer(el)) continue;
      const root = shadowOf(el);
      if (root && root.querySelector('.layer[data-deskuse]')) el.remove();
    }
  }

  // While DeskUse takes a screenshot, its own layer must not show. Each capture holds the layer
  // back under a token of its own, so that one that ends does not bring it back into the picture of
  // another. The list is kept here and not in live.js, which may only just be on its way into the
  // page. Should the release never come (Chrome can end background.js at any time), the hold ends
  // after HOLD_MS; background.js throws a picture away that took longer.
  const HOLD_MS = 20000;

  function holdLayer(token) {
    globalThis.__deskuseHolds = globalThis.__deskuseHolds || new Map(); // token -> timeout
    const holds = globalThis.__deskuseHolds;
    clearTimeout(holds.get(token));
    holds.set(token, setTimeout(() => releaseLayer({ token }), HOLD_MS));
    removeStrayLayers();
    const live = globalThis.__deskuseLive;
    if (!live) return true;
    live.applyHolds();
    return !live.isVisible();
  }

  function releaseLayer({ token }) {
    const holds = globalThis.__deskuseHolds;
    if (!holds) return;
    clearTimeout(holds.get(token));
    holds.delete(token);
    if (globalThis.__deskuseLive) globalThis.__deskuseLive.applyHolds();
  }

  // Elements that show a document of their own.
  const FRAME_TAGS = new Set(['IFRAME', 'FRAME', 'OBJECT', 'EMBED', 'FENCEDFRAME']);

  function isFrameEl(el) {
    return !!el && FRAME_TAGS.has(el.tagName);
  }

  // The address a frame element was given (src, or data of an object), made absolute.
  function frameSrc(el) {
    const raw = ((el.tagName === 'OBJECT' ? el.getAttribute('data') : el.getAttribute('src')) || '').trim();
    if (!raw) return '';
    try {
      return new URL(raw, el.ownerDocument.baseURI).href;
    } catch (_) {
      return raw.slice(0, 2000);
    }
  }

  // The document a frame element shows, if this world may read it. A frame of another origin
  // is closed to it. So is a frame whose page is still loading: it shows the empty document it
  // started with, which is readable but about to be replaced, and must not be reported as what
  // the frame shows.
  function openDoc(el) {
    let doc = null;
    try {
      doc = el.tagName === 'EMBED' ? (el.getSVGDocument ? el.getSVGDocument() : null) : el.contentDocument;
    } catch (_) {
      doc = null;
    }
    if (!doc) return null;
    if (doc.URL === 'about:blank') {
      const src = frameSrc(el);
      if (src && !/^(about|javascript):/i.test(src)) return null;
    }
    return doc;
  }

  function isClosedFrame(el) {
    return isFrameEl(el) && !openDoc(el);
  }

  function isPdfEl(el) {
    return (el.tagName === 'EMBED' || el.tagName === 'OBJECT') &&
      (el.getAttribute('type') || '').trim().toLowerCase() === 'application/pdf';
  }

  // The box inside an element's border and padding (where a frame draws its document), in the
  // viewport of the element's own document.
  function contentBox(el) {
    const r = el.getBoundingClientRect();
    const style = el.ownerDocument.defaultView.getComputedStyle(el);
    const pl = parseFloat(style.paddingLeft) || 0;
    const pt = parseFloat(style.paddingTop) || 0;
    const pr = parseFloat(style.paddingRight) || 0;
    const pb = parseFloat(style.paddingBottom) || 0;
    return {
      left: r.left + el.clientLeft + pl,
      top: r.top + el.clientTop + pt,
      width: Math.max(0, el.clientWidth - pl - pr),
      height: Math.max(0, el.clientHeight - pt - pb),
    };
  }

  // Offset of an element's own document inside this world's viewport (same-origin frames).
  function frameOffset(el) {
    let x = 0;
    let y = 0;
    let win = el.ownerDocument.defaultView;
    while (win && win !== window && win.frameElement) {
      const box = contentBox(win.frameElement);
      x += box.left;
      y += box.top;
      win = win.parent;
    }
    return { x, y };
  }

  // A frame element's content box in this world's viewport: [left, top, width, height].
  function frameBox(el) {
    const b = contentBox(el);
    const off = frameOffset(el);
    return [b.left + off.x, b.top + off.y, b.width, b.height];
  }

  // Elements that background.js asks the debugger about (frames this world cannot read), by
  // the name it gave with the request. Only the latest few are kept.
  const slots = new Map();

  function keep(slot, value) {
    if (!slot) return;
    slots.delete(slot);
    slots.set(slot, value);
    while (slots.size > 16) slots.delete(slots.keys().next().value);
  }

  function take(slot, index) {
    const value = slots.get(slot);
    return index === null || index === undefined ? value : value && value[index];
  }

  // What a document that is a PDF (Chrome's viewer) reports instead of its insides.
  const PDF_DOCUMENT = { role: 'document', tag: 'embed', name: 'PDF document', pdf: true };

  function viewportRect(el) {
    const r = el.getBoundingClientRect();
    const off = frameOffset(el);
    return { x: r.left + off.x, y: r.top + off.y, width: r.width, height: r.height };
  }

  // The place of an element for live.js to put a frame around it, with the rounding of its corners.
  function boxOf({ ref }) {
    const el = byRef(ref);
    if (!el) return null;
    const { borderTopLeftRadius } = el.ownerDocument.defaultView.getComputedStyle(el);
    const box = viewportRect(el);
    const radius = parseFloat(borderTopLeftRadius) || 0;
    return { ...box, radius: borderTopLeftRadius.endsWith('%') ? box.height * radius / 100 : radius };
  }

  function inViewport(rect) {
    return rect.x + rect.width > 0 && rect.y + rect.height > 0 &&
      rect.x < window.innerWidth && rect.y < window.innerHeight;
  }

  function describe(el) {
    const d = { ref: refFor(el), role: roleOf(el), name: nameOf(el), tag: el.tagName.toLowerCase() };
    if (el.tagName === 'INPUT') d.type = (el.type || 'text').toLowerCase();
    if (isPassword(el)) d.is_password = true;
    const editable = (el.tagName === 'INPUT' && !['button', 'submit', 'reset', 'checkbox', 'radio', 'file', 'image', 'range', 'color'].includes(d.type)) ||
      el.tagName === 'TEXTAREA' || el.isContentEditable;
    if (editable) d.editable = true;
    // A text area made of page content has its own text for a name, and typing changes it.
    if (el.isContentEditable && !el.getAttribute('aria-label') && !el.getAttribute('aria-labelledby')) d.name_is_text = true;
    if ((el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') && !isPassword(el)) {
      const v = el.tagName === 'SELECT' ? (el.selectedOptions[0] ? el.selectedOptions[0].text : '') : el.value;
      if (v) d.value = clean(v, 200);
    }
    if (el.tagName === 'INPUT' && (d.type === 'checkbox' || d.type === 'radio')) d.checked = !!el.checked;
    const ariaChecked = el.getAttribute('aria-checked');
    if (ariaChecked !== null) d.checked = ariaChecked === 'true';
    const expanded = el.getAttribute('aria-expanded');
    if (expanded !== null) d.expanded = expanded === 'true';
    if (el.disabled || el.getAttribute('aria-disabled') === 'true') d.disabled = true;
    if (el.tagName === 'A' && el.getAttribute('href')) {
      d.href = clean(el.getAttribute('href'), 200);
      const target = el.getAttribute('target');
      if (target && target !== '_self' && target !== '_top' && target !== '_parent') d.target = target;
    }
    const placeholder = el.getAttribute && el.getAttribute('placeholder');
    if (placeholder && d.name !== clean(placeholder, 120)) d.placeholder = clean(placeholder, 120);
    if (/^H[1-6]$/.test(el.tagName)) d.level = Number(el.tagName[1]);
    // A frame whose document this world cannot read (DeskUse cannot type "into" it by ref).
    if (isClosedFrame(el)) d.cross_origin_frame = true;
    return d;
  }

  function formatLine(d, depth, offscreen) {
    let line = '  '.repeat(depth);
    if (d.ref) line += `[${d.ref}] `;
    line += d.role;
    if (d.level) line += ` (h${d.level})`;
    if (d.name) line += ` "${d.name}"`;
    if (d.type && d.type !== 'text') line += ` type=${d.type}`;
    if (d.value !== undefined) line += ` value="${d.value}"`;
    if (d.placeholder) line += ` placeholder="${d.placeholder}"`;
    if (d.checked !== undefined) line += d.checked ? ' checked' : ' unchecked';
    if (d.expanded !== undefined) line += d.expanded ? ' expanded' : ' collapsed';
    if (d.disabled) line += ' disabled';
    if (d.href) line += ` href=${d.href}`;
    if (offscreen) line += ' (offscreen)';
    return line;
  }

  // Children of an element, including an open shadow root and a same-origin iframe document.
  function childrenOf(el) {
    if (el.tagName === 'IFRAME') {
      try {
        const doc = el.contentDocument;
        return doc && doc.body ? [doc.body] : [];
      } catch (_) {
        return [];
      }
    }
    const kids = [];
    if (el.shadowRoot) kids.push(...el.shadowRoot.children);
    kids.push(...el.children);
    return kids;
  }

  const SKIP_TAGS = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'SVG', 'PATH', 'META', 'LINK', 'HEAD']);
  const LEAF_CONTROLS = new Set(['A', 'BUTTON', 'INPUT', 'TEXTAREA', 'SELECT', 'SUMMARY']);
  const CONTEXT_ROLES = new Set([
    'heading', 'navigation', 'main', 'banner', 'contentinfo', 'complementary', 'form',
    'dialog', 'alertdialog', 'alert', 'list', 'table', 'region', 'article', 'tablist', 'menu',
    'menubar', 'toolbar', 'search', 'img', 'iframe',
  ]);

  // scope "interactive": controls and headings, flat. scope "all": a tree of the meaningful
  // elements with their text.
  function readPage({ scope = 'interactive', root_ref = '', max_chars = 20000 } = {}) {
    const all = scope === 'all';
    const start = root_ref ? byRef(root_ref) : document.body;
    if (!start) return { error: 'STALE_REF', message: `Element ${root_ref} is gone from the page; read the page again.` };
    const lines = [];
    let used = 0;
    let truncated = false;
    let count = 0;

    function emit(line) {
      if (truncated) return;
      if (used + line.length + 1 > max_chars) {
        truncated = true;
        return;
      }
      lines.push(line);
      used += line.length + 1;
    }

    function walk(el, depth) {
      if (truncated || !el || el.nodeType !== 1 || SKIP_TAGS.has(el.tagName.toUpperCase())) return;
      if (!isVisible(el) && el.tagName !== 'BODY') {
        // Hidden containers can still hold visible fixed-position children, but walking them
        // costs more than it finds; skip.
        return;
      }
      const role = roleOf(el);
      const interactive = isInteractive(el);
      let shown = false;
      if (interactive) {
        emit(formatLine(describe(el), all ? depth : 0, !inViewport(viewportRect(el))));
        count++;
        // The text of these controls is their name: their children add only noise.
        if (LEAF_CONTROLS.has(el.tagName)) return;
        shown = true;
      } else if (all ? CONTEXT_ROLES.has(role) : role === 'heading') {
        const d = describe(el);
        delete d.ref;
        if (all || d.name) {
          emit(formatLine(d, all ? depth : 0, false));
          count++;
          shown = true;
        }
      } else if (all) {
        // Text that sits directly in this element (not in child elements).
        let own = '';
        for (const node of el.childNodes) {
          if (node.nodeType === 3) own += node.textContent;
        }
        own = clean(own, 300);
        if (own) {
          emit('  '.repeat(depth) + `text "${own}"`);
          shown = true;
        }
      }
      for (const child of childrenOf(el)) walk(child, shown ? depth + 1 : depth);
    }

    walk(start, 0);
    return {
      title: document.title,
      url: location.href,
      scope: all ? 'all' : 'interactive',
      elements: count,
      truncated,
      viewport: { width: window.innerWidth, height: window.innerHeight, scroll_y: Math.round(window.scrollY), page_height: document.documentElement.scrollHeight },
      tree: lines.join('\n'),
    };
  }

  function find({ query = '', limit = 20 } = {}) {
    const words = String(query).toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return { error: 'BAD_PARAMS', message: 'query is empty' };
    const hits = [];
    function consider(el) {
      const d = describe(el);
      const hay = [d.name, d.role, d.placeholder, d.value, d.href, el.getAttribute('title'), el.id,
        el.getAttribute('name'), el.getAttribute('data-testid')].filter(Boolean).join(' ').toLowerCase();
      let score = 0;
      for (const w of words) if (hay.includes(w)) score += 1;
      if (!score) return;
      if (d.name && d.name.toLowerCase() === String(query).toLowerCase()) score += 2;
      if (isInteractive(el)) score += 0.5;
      hits.push({ score, d, el });
    }
    function walk(el) {
      if (!el || el.nodeType !== 1 || SKIP_TAGS.has(el.tagName.toUpperCase())) return;
      if (el.tagName !== 'BODY' && !isVisible(el)) return;
      const role = roleOf(el);
      if (isInteractive(el) || CONTEXT_ROLES.has(role) || role === 'label' || role === 'paragraph' || role === 'cell' || role === 'listitem') consider(el);
      for (const child of childrenOf(el)) walk(child);
    }
    walk(document.body);
    hits.sort((a, b) => b.score - a.score);
    // Drop a hit whose element contains a better (or equal) hit: the inner one is what to use.
    const chosen = [];
    for (const h of hits) {
      if (chosen.some((c) => c.el.contains(h.el) || h.el.contains(c.el))) continue;
      chosen.push(h);
      if (chosen.length >= limit) break;
    }
    // Give a ref to every chosen element, interactive or not, so it can be clicked or scrolled to.
    return {
      title: document.title,
      url: location.href,
      matches: chosen.map((h) => {
        const line = formatLine(h.d, 0, !inViewport(viewportRect(h.el)));
        return line;
      }),
    };
  }

  // Is `node` the element `el` or inside it, also across shadow roots and readable frames?
  function isWithin(node, el) {
    let cur = node;
    while (cur && cur !== el) {
      cur = cur.parentNode || cur.host || (cur.defaultView && cur.defaultView !== window && cur.defaultView.frameElement) || null;
    }
    return !!cur;
  }

  // Most boxes of one element that are tried for a point.
  const MAX_BOXES = 12;

  // Points of `el` to click, in this world's viewport: the middle of the element, then the middle
  // of each of its boxes. (A link that wraps onto the next line has two, and the middle of both
  // together lies beside them.) Each is the middle of the part that is in view.
  function pointsOf(el) {
    const off = frameOffset(el);
    // A whole pixel, unless the box is too small to hold one.
    const middle = (from, to) => {
      const whole = Math.round((from + to) / 2);
      return whole >= from && whole < to ? whole : (from + to) / 2;
    };
    const points = [];
    for (const r of [el.getBoundingClientRect(), ...el.getClientRects()].slice(0, MAX_BOXES)) {
      const left = Math.max(r.left + off.x, 0);
      const top = Math.max(r.top + off.y, 0);
      const right = Math.min(r.right + off.x, window.innerWidth);
      const bottom = Math.min(r.bottom + off.y, window.innerHeight);
      if (right > left && bottom > top) points.push({ x: middle(left, right), y: middle(top, bottom) });
    }
    return points;
  }

  // The first of them where the element itself is on top, or something in it, or its label (a
  // click there is a click on the element).
  function openPointOf(el) {
    return pointsOf(el).find(({ x, y }) => {
      const top = deepElementFromPoint(x, y);
      return !!top && (isWithin(top, el) || Array.from(el.labels || []).some((label) => isWithin(top, label)));
    });
  }

  // The point to click for an element, in viewport CSS pixels. The page is scrolled only if the
  // element cannot be clicked where it is. `covered_by`: something else lies on top of it, and
  // would get the click.
  function pointOf({ ref }) {
    const el = byRef(ref);
    if (!el) return { error: 'STALE_REF', message: `Element ${ref} is gone from the page; read the page again.` };
    let at = openPointOf(el);
    if (!at) {
      el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
      at = openPointOf(el);
    }
    if (at) return { ...at, element: describe(el) };
    const { width, height } = el.getBoundingClientRect();
    if (width <= 0 || height <= 0) return { error: 'NOT_VISIBLE', message: `Element ${ref} has no size on the page.` };
    [at] = pointsOf(el);
    if (!at) return { error: 'NOT_VISIBLE', message: `Element ${ref} is outside the visible page, and scrolling does not bring it in.` };
    const top = deepElementFromPoint(at.x, at.y);
    // An element that lets clicks through to what it sits in is not covered.
    const covered = top && !isWithin(el, top) ? { covered_by: describe(top) } : {};
    return { ...at, element: describe(el), ...covered };
  }

  function viewport() {
    return { viewport: { width: window.innerWidth, height: window.innerHeight, dpr: window.devicePixelRatio || 1 } };
  }

  // Where a click goes and what is there, in one look: at the element `ref` (scrolled into view),
  // at x/y, or in the middle of the viewport. With `max_width`, x/y are pixels of a screenshot
  // that is at most that wide (DeskUse scales a wider one down).
  function aim({ ref = '', x, y, max_width = 0 } = {}) {
    let at = { x, y };
    if (ref) {
      at = pointOf({ ref });
      if (at.error) return at;
    } else if (x === undefined || x === null) {
      at = { x: Math.round(window.innerWidth / 2), y: Math.round(window.innerHeight / 2) };
    } else if (max_width && window.innerWidth > max_width) {
      const scale = window.innerWidth / max_width;
      at = { x: x * scale, y: y * scale };
    }
    const seen = { ...viewport(), x: at.x, y: at.y, ...hitTest(at) };
    if (at.covered_by) seen.covered_by = at.covered_by;
    return seen;
  }

  // The element `ref` as it is, without touching the page.
  function elementOf({ ref }) {
    const el = byRef(ref);
    if (!el) return { error: 'STALE_REF', message: `Element ${ref} is gone from the page; read the page again.` };
    return { element: describe(el) };
  }

  // The topmost element at (x, y) of this world's viewport, looking into open shadow roots and
  // into frames whose document this world can read. It stops at a frame it cannot read:
  // `closed` is then set and `box` is that frame's content box in this viewport. A point on a
  // frame's border or padding hits the frame element itself.
  function elementAt(x, y) {
    // DeskUse's own Stop button must not lie there, neither now nor when the click comes. It is
    // noted for a layer that is only just on its way into the page, too (keepClear in live.js).
    globalThis.__deskuseAim = { x, y, at: performance.now() };
    if (globalThis.__deskuseLive) globalThis.__deskuseLive.keepClear();
    let el = document.elementFromPoint(x, y);
    let ox = 0;
    let oy = 0;
    for (let i = 0; el; i++) {
      // Nesting this deep is not a page anyone uses: do not guess what is at the point.
      if (i >= 64) return { el, closed: true, box: null };
      const root = shadowOf(el);
      if (root) {
        const inner = root.elementFromPoint(x - ox, y - oy);
        if (inner && inner !== el) {
          el = inner;
          continue;
        }
      }
      if (isFrameEl(el)) {
        const b = contentBox(el);
        const lx = x - ox;
        const ly = y - oy;
        if (lx < b.left || ly < b.top || lx >= b.left + b.width || ly >= b.top + b.height) break;
        const doc = openDoc(el);
        if (!doc) return { el, closed: true, box: [b.left + ox, b.top + oy, b.width, b.height] };
        ox += b.left;
        oy += b.top;
        const inner = doc.elementFromPoint(x - ox, y - oy);
        if (!inner) break;
        el = inner;
        continue;
      }
      break;
    }
    return { el, closed: false };
  }

  function deepElementFromPoint(x, y) {
    return elementAt(x, y).el;
  }

  // What background.js needs to look into a frame this world cannot read.
  function hopOf(el, box) {
    return { box, src: frameSrc(el), tag: el.tagName, pdf: isPdfEl(el) };
  }

  // Where this frame has last seen the mouse, and when (Date.now). In a frame of another site it
  // tells whether Chrome sends the mouse there yet: see aimMouse in background.js.
  let mouse = { x: NaN, y: NaN, at: 0 };

  function onMouse(e) {
    if (e.isTrusted) mouse = { x: e.clientX, y: e.clientY, at: Date.now() };
  }

  function mouseSeenAt(x, y) {
    // Every time, because document.open() takes it off. It is never there twice.
    window.addEventListener('mousemove', onMouse, { capture: true, passive: true });
    return Math.abs(mouse.x - x) <= 1 && Math.abs(mouse.y - y) <= 1 ? mouse.at : 0;
  }

  // The element that a click at (x, y) would reach: the nearest interactive ancestor of the
  // topmost element there, or that element itself. If that is a frame this world cannot read,
  // the result carries `hop` (see background.js, "Frames from other sites"), and the frame
  // element is kept under `slot`. `inFrame`: this world is in such a frame; `mouse_at` is then
  // when the mouse was last at the point.
  function hitTest({ x, y, slot = '', inFrame = false }) {
    return inFrame ? { ...elementFor(x, y, slot, true), mouse_at: mouseSeenAt(x, y) } : elementFor(x, y, slot, false);
  }

  function elementFor(x, y, slot, inFrame) {
    if (document.contentType === 'application/pdf') return { element: { ...PDF_DOCUMENT } };
    const hit = elementAt(x, y);
    let el = hit.el;
    // The innermost element reached, for the debugger to check for a closed shadow root.
    if (slot) keep(`${slot}i`, el || document.body);
    if (!el) return { element: inFrame ? { role: 'document', tag: 'html', name: '' } : null };
    if (hit.closed) {
      keep(slot, el);
      return { element: describe(el), hop: hopOf(el, hit.box) };
    }
    let cur = el;
    for (let i = 0; cur && i < 8; i++) {
      if (isInteractive(cur)) {
        el = cur;
        break;
      }
      cur = cur.parentElement || (cur.getRootNode && cur.getRootNode().host) || null;
    }
    return { element: describe(el) };
  }

  // A document that is one text area as a whole, as rich text editors have it in a frame.
  function isEditor(doc) {
    return doc.designMode === 'on' || (!!doc.body && doc.body.isContentEditable);
  }

  // The element with the keyboard focus. If the focus is in a frame this world cannot read,
  // the result carries `hop` like hitTest's. In such a frame (`inFrame`), a focused document
  // is reported as the document, not as nothing, so that the frame's address goes with it.
  function focused({ slot = '', inFrame = false } = {}) {
    if (document.contentType === 'application/pdf') return { element: { ...PDF_DOCUMENT } };
    let el = document.activeElement;
    for (let i = 0; el; i++) {
      if (i >= 64) {
        keep(slot, el);
        return { element: describe(el), hop: hopOf(el, null) };
      }
      const root = shadowOf(el);
      if (root && root.activeElement) {
        el = root.activeElement;
        continue;
      }
      if (isFrameEl(el)) {
        const doc = openDoc(el);
        if (!doc) {
          keep(slot, el);
          return { element: describe(el), hop: hopOf(el, frameBox(el)) };
        }
        const inner = doc.activeElement;
        if (inner && ((inner !== doc.body && inner !== doc.documentElement) || isEditor(doc))) {
          el = inner;
          continue;
        }
      }
      break;
    }
    // The innermost element reached, for the debugger to check for a closed shadow root.
    if (slot) keep(`${slot}i`, el || document.body);
    if (!el || el === document.body || el === document.documentElement) {
      if (!inFrame) return { element: el && isEditor(document) ? describe(el) : null };
      const body = document.body || document.documentElement;
      const d = { role: 'document', tag: body ? body.tagName.toLowerCase() : 'html', name: clean(document.title, 120) };
      if (isEditor(document)) d.editable = true;
      return { element: d };
    }
    return { element: describe(el) };
  }

  function focusRef({ ref }) {
    const el = byRef(ref);
    if (!el) return { error: 'STALE_REF', message: `Element ${ref} is gone from the page; read the page again.` };
    el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
    el.focus({ preventScroll: true });
    if (el.getRootNode().activeElement !== el) {
      return {
        error: 'NOT_A_FIELD',
        message: `Element ${ref} (${roleOf(el)}) does not take the keyboard focus, so nothing was typed. Pass the ref of the ` +
          'field itself, or click it (chrome_click) and call chrome_type without ref.',
      };
    }
    return { element: describe(el) };
  }

  function selectAllIn({ ref }) {
    const el = ref ? byRef(ref) : null;
    const target = el || document.activeElement;
    if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) {
      target.focus({ preventScroll: true });
      target.select();
      return { ok: true };
    }
    if (target && target.isContentEditable) {
      target.focus({ preventScroll: true });
      const range = target.ownerDocument.createRange();
      range.selectNodeContents(target);
      const sel = target.ownerDocument.getSelection();
      sel.removeAllRanges();
      sel.addRange(range);
      return { ok: true };
    }
    return { ok: false };
  }

  function truthy(v) {
    if (typeof v === 'boolean') return v;
    return ['true', '1', 'yes', 'on', 'checked'].includes(String(v).trim().toLowerCase());
  }

  function fire(el, type) {
    el.dispatchEvent(new Event(type, { bubbles: true }));
  }

  // Set the value of a form control the way a person's input would leave it.
  function formInput({ ref, value }) {
    const el = byRef(ref);
    if (!el) return { error: 'STALE_REF', message: `Element ${ref} is gone from the page; read the page again.` };
    if (isPassword(el)) return { error: 'PASSWORD_FIELD', message: 'DeskUse does not fill in password fields.' };
    el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
    const tag = el.tagName;
    const type = (el.type || '').toLowerCase();
    if (tag === 'INPUT' && (type === 'checkbox' || type === 'radio')) {
      const want = truthy(value);
      if (el.checked !== want) el.click();
      return { element: describe(el) };
    }
    if (tag === 'SELECT') {
      const wanted = String(value).trim().toLowerCase();
      const options = Array.from(el.options);
      const opt = options.find((o) => o.value.toLowerCase() === wanted) ||
        options.find((o) => clean(o.text, 500).toLowerCase() === wanted) ||
        options.find((o) => clean(o.text, 500).toLowerCase().includes(wanted));
      if (!opt) {
        return { error: 'NO_OPTION', message: `No option "${value}". Options: ${options.slice(0, 30).map((o) => clean(o.text, 60)).join(' | ')}` };
      }
      el.focus({ preventScroll: true });
      el.value = opt.value;
      fire(el, 'input');
      fire(el, 'change');
      return { element: describe(el) };
    }
    if (tag === 'INPUT' || tag === 'TEXTAREA') {
      if (type === 'file') return { error: 'FILE_INPUT', message: 'Use chrome_upload for file inputs.' };
      el.focus({ preventScroll: true });
      el.value = String(value);
      fire(el, 'input');
      fire(el, 'change');
      return { element: describe(el) };
    }
    if (el.isContentEditable) {
      el.focus({ preventScroll: true });
      const doc = el.ownerDocument;
      const range = doc.createRange();
      range.selectNodeContents(el);
      const sel = doc.getSelection();
      sel.removeAllRanges();
      sel.addRange(range);
      if (!doc.execCommand('insertText', false, String(value))) el.textContent = String(value);
      fire(el, 'input');
      return { element: describe(el) };
    }
    return { error: 'NOT_A_FIELD', message: `Element ${ref} (${roleOf(el)}) is not a form field.` };
  }

  function pageText({ max_chars = 20000 } = {}) {
    const main = document.querySelector('main, [role="main"], article') || document.body;
    let text = (main && (main.innerText || main.textContent)) || '';
    text = text.replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim();
    const truncated = text.length > max_chars;
    if (truncated) text = text.slice(0, max_chars);
    return { title: document.title, url: location.href, truncated, text };
  }

  // How many frames of the page (with same-origin frames and open shadow roots) this world
  // cannot read.
  function closedFrameCount() {
    let count = 0;
    const visit = (root) => {
      for (const host of root.querySelectorAll('*')) {
        const inner = isLayer(host) ? null : shadowOf(host);
        if (inner) visit(inner);
      }
      for (const frame of root.querySelectorAll('iframe, frame, object, embed, fencedframe')) {
        const doc = openDoc(frame);
        if (doc) visit(doc);
        else count++;
      }
    };
    visit(document);
    return count;
  }

  // How often the document has changed since the first call; `stop` ends the counting.
  let changeWatcher = null;
  let changeCount = 0;

  function changes({ stop = false } = {}) {
    if (stop && changeWatcher) {
      changeWatcher.disconnect();
      changeWatcher = null;
    } else if (!stop && !changeWatcher) {
      const isOwn = ({ target, addedNodes, removedNodes }) => isLayer(target) ||
        (addedNodes.length + removedNodes.length > 0 && [...addedNodes, ...removedNodes].every(isLayer));
      changeWatcher = new MutationObserver((records) => { if (!records.every(isOwn)) changeCount++; });
      changeWatcher.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    }
    return changeCount;
  }

  // Viewport size and where password fields are, for the screenshot; and the frames in view
  // that this world cannot read (`frames`: rect = the frame's border box, box = its content
  // box, both in this viewport), kept under `slot` in the same order. `hold`: hold DeskUse's own
  // layer back for the capture that follows (see holdLayer); `held` says that it does not show.
  function screenInfo({ slot = '', hold = '' } = {}) {
    const held = hold ? { held: holdLayer(hold) } : {};
    const rects = [];
    const frames = [];
    const closed = [];
    const visit = (root) => {
      for (const el of root.querySelectorAll('input')) {
        if (!isPassword(el)) continue;
        const r = viewportRect(el);
        if (r.width > 0 && r.height > 0 && inViewport(r)) rects.push([r.x, r.y, r.width, r.height]);
      }
      for (const host of root.querySelectorAll('*')) {
        const inner = isLayer(host) ? null : shadowOf(host);
        if (inner) visit(inner);
      }
      for (const frame of root.querySelectorAll('iframe, frame, object, embed, fencedframe')) {
        const doc = openDoc(frame);
        if (doc) {
          visit(doc);
          continue;
        }
        const r = viewportRect(frame);
        if (r.width <= 0 || r.height <= 0 || !inViewport(r)) continue;
        closed.push(frame);
        frames.push({ rect: [r.x, r.y, r.width, r.height], ...hopOf(frame, frameBox(frame)) });
      }
    };
    if (document.contentType !== 'application/pdf') visit(document);
    keep(slot, closed);
    return {
      width: window.innerWidth,
      height: window.innerHeight,
      dpr: window.devicePixelRatio || 1,
      // How far the person has zoomed in with two fingers.
      pinch: window.visualViewport ? visualViewport.scale : 1,
      scroll: [window.scrollX, window.scrollY],
      password_rects: rects,
      frames,
      ...held,
    };
  }

  // The element a wheel at (x, y) scrolls: the nearest scrollable ancestor of what is there.
  function scrollTargetAt(x, y, vertical) {
    let el = deepElementFromPoint(x, y);
    for (let i = 0; el && i < 60; i++) {
      if (el.nodeType === 1) {
        const style = el.ownerDocument.defaultView.getComputedStyle(el);
        const overflow = vertical ? style.overflowY : style.overflowX;
        const room = vertical ? el.scrollHeight > el.clientHeight + 1 : el.scrollWidth > el.clientWidth + 1;
        if (room && /(auto|scroll|overlay)/.test(overflow)) return el;
      }
      el = el.parentElement || (el.getRootNode && el.getRootNode().host) || null;
    }
    return document.scrollingElement || document.documentElement;
  }

  function scrollState({ x, y, vertical = true }) {
    const t = scrollTargetAt(x, y, vertical);
    return { left: Math.round(t.scrollLeft), top: Math.round(t.scrollTop), in_closed_frame: elementAt(x, y).closed };
  }

  // Where the wheel has brought it, once it stays there: Chrome glides to the new place. (Its
  // scrollend event comes half a second after the last turn of the wheel.) `before`: where it was.
  const STILL_FRAMES = 3;
  const NO_SCROLL_MS = 300;
  const LONGEST_GLIDE_MS = 1000;

  function scrollRest({ x, y, vertical = true, before }) {
    const t = scrollTargetAt(x, y, vertical);
    const place = () => ({ left: Math.round(t.scrollLeft), top: Math.round(t.scrollTop) });
    const same = (a, b) => a.left === b.left && a.top === b.top;
    return new Promise((resolve) => {
      let last = before;
      let still = 0;
      let left = false;
      const noScroll = setTimeout(() => { if (!left) resolve(place()); }, NO_SCROLL_MS);
      const longest = setTimeout(() => resolve(place()), LONGEST_GLIDE_MS);
      const look = () => {
        const now = place();
        left = left || !same(now, before);
        still = left && same(now, last) ? still + 1 : 0;
        last = now;
        if (still < STILL_FRAMES) {
          requestAnimationFrame(look);
          return;
        }
        clearTimeout(noScroll);
        clearTimeout(longest);
        resolve(now);
      };
      look();
    });
  }

  function scrollByScript({ x, y, dx, dy }) {
    const t = scrollTargetAt(x, y, dy !== 0);
    t.scrollBy({ left: dx, top: dy, behavior: 'instant' });
    return { left: Math.round(t.scrollLeft), top: Math.round(t.scrollTop) };
  }

  // Mark a file input so that the debugger can find it with a selector.
  function markFileInput({ ref, mark }) {
    const el = byRef(ref);
    if (!el) return { error: 'STALE_REF', message: `Element ${ref} is gone from the page; read the page again.` };
    if (el.tagName !== 'INPUT' || (el.type || '').toLowerCase() !== 'file') {
      return { error: 'NOT_FILE_INPUT', message: `Element ${ref} is not a file input (input type=file).` };
    }
    if (el.ownerDocument !== document || el.getRootNode() !== document) {
      return { error: 'NOT_SUPPORTED', message: 'This file input is inside a frame or a shadow root; DeskUse can only upload to file inputs of the page itself.' };
    }
    el.setAttribute('data-deskuse-upload', mark);
    return { element: describe(el), multiple: !!el.multiple, accept: el.getAttribute('accept') || '' };
  }

  function unmarkFileInput({ mark }) {
    for (const el of document.querySelectorAll('[data-deskuse-upload]')) {
      if (el.getAttribute('data-deskuse-upload') === mark) el.removeAttribute('data-deskuse-upload');
    }
    return { ok: true };
  }

  globalThis.__deskuseDom = {
    version: VERSION,
    readPage, find, viewport, aim, elementOf, pointOf, hitTest, focused, focusRef, selectAllIn, formInput, pageText,
    screenInfo, markFileInput, unmarkFileInput, scrollState, scrollRest, scrollByScript, take,
    closedFrameCount, changes, adoptRoot, adoptOwner, boxOf, releaseLayer,
  };
})();
