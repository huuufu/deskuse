// DeskUse Browser Bridge: what the person sees in the page while DeskUse works in it.
//
// The same picture that DeskUse draws over the desktop, drawn by the page itself: a lit edge while
// DeskUse is attached to the tab, a pointer that flies to where it acts, a ring for a click, a
// frame around the control or the field, arrows for the wheel, and a pill that says what is going
// on and has a Stop button.
//
// background.js injects this file into the extension's isolated world of a tab's main frame, only
// while that tab is in front, and tells it what happens ("cues", see CUES). Nothing waits for it:
// it draws, and it reads nothing but the place of the element that it frames.
//
// * Everything sits in a closed shadow root under one element without a name, in the browser's top
//   layer. The page's styles cannot reach in, and what it says about that element loses against
//   the !important rules of :host.
// * Clicks go through all of it, except the Stop button. The Stop button can only stop, and it
//   never lies where DeskUse is about to click: see keepClear.
// * It is not in a screenshot that DeskUse takes: while one is taken, dom.js holds it back (see
//   holdLayer there). background.js can also be gone from one moment to the next. So the layer
//   leaves by itself a while after the last cue, and at once when the extension is unloaded.
// * Only transform and opacity are animated, which costs the page's own scripts nothing, and only for
//   the moment of an action. The light does not breathe as it does on the desktop: while anything
//   moves in a page, Chrome gives it the turn of a wheel up to two frames later.
(() => {
  'use strict';
  // Raise this, and LIVE_VERSION in background.js with it, when this file changes.
  const VERSION = 2;
  const before = globalThis.__deskuseLive;
  if (before && before.version === VERSION) return;
  if (before) before.remove();

  // A page that has not begun yet: background.js tries again when it has loaded.
  if (!document.documentElement) return;
  // An SVG or XML document has no place for this.
  if (!(document.documentElement instanceof HTMLHtmlElement)) {
    const nothing = () => {};
    globalThis.__deskuseLive = {
      version: VERSION, play: nothing, keepClear: nothing, applyHolds: nothing, remove: nothing, isVisible: () => false, isLayer: () => false,
    };
    return;
  }

  // How long everything stays after the last cue: a little longer than the debugger stays attached
  // after the last request (background.js takes the layer away itself then), or, when only the
  // page was read, for as long as the desktop overlay does.
  const LEASE_ATTACHED_MS = 25000;
  const LEASE_READING_MS = 12000;
  // "Waiting for the next step" replaces the last action after this long.
  const WAITING_AFTER_MS = 500;
  // An action that was announced and does not come: it was refused, or the person is being asked.
  const UNANSWERED_MS = 4000;
  // The frame around a control stays this long after the click, around a field after the text.
  const TARGET_REST_MS = 170;
  const FIELD_REST_MS = 900;
  const LABEL_REST_MS = 1500;
  // The light is dimmer when DeskUse has not acted for this long.
  const DIM_AFTER_MS = 6000;
  const STOPPED_MS = 6000;
  const LEAVE_MS = 320;
  const TICK_MS = 1000;
  // Distance of the pill from the edge of the page, and from a point that DeskUse uses.
  const PILL_GAP = 12;
  const PILL_CLEAR = 14;
  // As long as this after it was looked at, a point counts as one that DeskUse is about to use.
  const GUARD_MS = 5000;

  const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

  // The texts, asked for now: an extension that was reloaded answers nothing any more.
  const language = chrome.i18n.getMessage('language');
  const words = Object.fromEntries([
    'livePointer', 'liveTyping', 'liveWaiting', 'liveLooking', 'liveReading', 'liveClicking', 'liveKeys',
    'liveScrolling', 'liveOpening', 'liveFilling', 'liveUploading', 'liveScript', 'liveStopped', 'btnStop',
  ].map((key) => [key, chrome.i18n.getMessage(key)]));
  const named = (key, name) => chrome.i18n.getMessage(key, [name]);

  // The colours of assets/brand/tokens.css. Amber means one thing in DeskUse: the AI is in control.
  const STYLE = `
    :host {
      all: initial !important;
      position: fixed !important;
      inset: 0 !important;
      display: block !important;
      overflow: clip !important;
      z-index: 2147483647 !important;
      pointer-events: none !important;
      forced-color-adjust: none !important;
    }
    :host::backdrop { display: none !important; }
    @media print { :host { display: none !important; } }

    .layer, .layer * { box-sizing: border-box; }
    .layer {
      position: absolute;
      inset: 0;
      contain: strict;
      opacity: 1;
      transition: opacity ${LEAVE_MS}ms ease-out;
      font: 600 13px/1 "Segoe UI Variable Text", "Segoe UI", system-ui, var(--cjk, "Segoe UI"), sans-serif;
      font-synthesis: none;
      letter-spacing: 0;
      color: #f8fafc;
      cursor: default;
      user-select: none;
      -webkit-user-select: none;
      -webkit-font-smoothing: antialiased;
    }
    .layer:lang(zh) { --cjk: "Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC"; }
    .layer:lang(zh-TW) { --cjk: "Microsoft JhengHei UI", "PingFang TC", "Noto Sans CJK TC"; }
    .layer:lang(ja) { --cjk: "Yu Gothic UI", "Hiragino Sans", "Noto Sans CJK JP"; }
    .layer:lang(ko) { --cjk: "Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR"; }
    .layer.leaving { opacity: 0; }
    .layer.held, .layer.held * { visibility: hidden !important; }

    .edges { position: absolute; inset: 0; opacity: 0; transition: opacity .24s ease-out; }
    .edges > i {
      position: absolute;
      inset: 2px;
      border-radius: 18px;
      box-shadow: 0 0 0 40px rgb(251 191 36 / .92), inset 0 0 10px rgb(245 158 11 / .34), inset 0 0 46px 4px rgb(245 158 11 / .34);
    }

    .target {
      position: absolute;
      left: 0;
      top: 0;
      border: 2px solid #f59e0b;
      background: rgb(245 158 11 / .05);
      box-shadow: 0 0 14px 1px rgb(245 158 11 / .38), inset 0 0 10px rgb(245 158 11 / .16);
      opacity: 0;
      transition: opacity .26s ease-out;
    }
    .target.on { opacity: 1; transition-duration: .11s; }

    .ring, .pointer, .lean, .press { position: absolute; left: 0; top: 0; width: 0; height: 0; }
    .ring > i { position: absolute; border-radius: 50%; opacity: 0; }
    .ring .flash { inset: -26px; background: radial-gradient(closest-side, rgb(253 230 138 / .75), rgb(245 158 11 / .32) 45%, transparent); }
    .ring .r0 { inset: -11px; border: 4px solid #fcd34d; box-shadow: 0 0 9px rgb(245 158 11 / .5); }
    .ring .r1 { inset: -22px; border: 2.75px solid #fbbf24; box-shadow: 0 0 9px rgb(245 158 11 / .45); }
    .ring .r2 { inset: -34px; border: 1.5px solid #f59e0b; box-shadow: 0 0 8px rgb(245 158 11 / .4); }
    .ring .inner { inset: -21px; border: 2px solid #f59e0b; box-shadow: 0 0 6px rgb(245 158 11 / .4); }
    .ring .dot { inset: -6px; background: #f59e0b; box-shadow: 0 0 8px rgb(245 158 11 / .5); }

    .pointer { opacity: 0; transition: opacity .32s ease-out; will-change: transform; }
    .pointer.on { opacity: 1; transition-duration: .09s; }
    .halo {
      position: absolute;
      left: 8px;
      top: 8px;
      width: 148px;
      height: 148px;
      margin: -74px;
      background: radial-gradient(closest-side, rgb(245 158 11 / .6), rgb(245 158 11 / .545) 10%, rgb(245 158 11 / .41) 20%, rgb(245 158 11 / .27) 30%,
        rgb(245 158 11 / .18) 40%, rgb(245 158 11 / .127) 50%, rgb(245 158 11 / .08) 60%, rgb(245 158 11 / .04) 70%, rgb(245 158 11 / .014) 80%, transparent);
    }
    .trail {
      position: absolute;
      left: 6px;
      top: -5px;
      width: 98px;
      height: 22px;
      transform-origin: 0 50%;
      background: radial-gradient(100% 50% at 0 50%, rgb(251 191 36 / .85), rgb(245 158 11 / .5) 30%, rgb(245 158 11 / .14) 65%, transparent);
      opacity: 0;
    }
    .press { transition: transform .11s ease-out; }
    .press.down { transform: scale(.84); }
    .arrow { position: absolute; left: -12px; top: -12px; width: 52px; height: 52px; filter: drop-shadow(0 2.6px 2.6px rgb(11 18 32 / .42)); }

    .wheel { position: absolute; left: -19px; top: 10px; width: 0; height: 0; }
    .wheel svg { position: absolute; left: -9px; width: 18px; height: 10px; opacity: 0; }
    .wheel.up { rotate: 180deg; }
    .wheel.left, .wheel.right { left: 10px; top: -19px; }
    .wheel.left { rotate: 90deg; }
    .wheel.right { rotate: -90deg; }

    .label, .pill {
      display: flex;
      align-items: center;
      white-space: nowrap;
      border: 1px solid transparent;
      border-radius: 999px;
      background: linear-gradient(#18233c, #0b1220 59%) padding-box, linear-gradient(rgb(245 158 11 / .85), rgb(180 105 12 / .72)) border-box;
      box-shadow: 0 4px 14px rgb(11 18 32 / .26), 0 0 20px rgb(245 158 11 / .3);
    }
    .label {
      position: absolute;
      left: 0;
      top: 0;
      height: 30px;
      padding: 0 12px 0 10px;
      gap: 8px;
      font-size: 12.5px;
      opacity: 0;
      transition: opacity .24s ease-out, transform .22s cubic-bezier(.2, .8, .2, 1);
    }
    .label.on { opacity: 1; transition-duration: .14s, .22s; }
    .label.keys { padding: 0 5px; gap: 4px; }
    .label kbd {
      display: grid;
      place-items: center;
      min-width: 21px;
      height: 20px;
      padding: 0 6px 1px;
      border: 1px solid rgb(255 255 255 / .2);
      border-bottom-color: rgb(255 255 255 / .34);
      border-radius: 6px;
      background: rgb(255 255 255 / .1);
      font: inherit;
      font-size: 11.5px;
    }
    .live { flex: none; width: 7px; height: 7px; margin: 0 1px; border-radius: 50%; background: radial-gradient(#fbbf24, #f59e0b); box-shadow: 0 0 7px 1px rgb(245 158 11 / .75); }

    .pill {
      position: absolute;
      left: 50%;
      translate: -50% 0;
      max-width: calc(100% - 24px);
      height: 40px;
      padding: 0 6px 0 13px;
    }
    .pill[data-side="top"] { top: ${PILL_GAP}px; }
    .pill[data-side="bottom"] { bottom: ${PILL_GAP}px; }
    .sign { flex: none; width: 20px; height: 20px; margin-right: 9px; }
    .text { flex: 0 1 auto; max-width: 300px; line-height: 20px; overflow: hidden; text-overflow: ellipsis; }
    .text.quiet { color: #bcc7d6; }
    .stop {
      flex: none;
      position: relative;
      display: flex;
      align-items: center;
      height: 28px;
      margin-left: 14px;
      padding: 0 13px 0 10px;
      gap: 7px;
      border: 1px solid rgb(255 255 255 / .2);
      border-radius: 999px;
      background: rgb(255 255 255 / .1);
      font-size: 12px;
      pointer-events: auto;
      cursor: pointer;
      transition: background-color .12s, border-color .12s;
    }
    .stop::before { content: ""; width: 9px; height: 9px; border-radius: 2px; background: #f87171; transition: background-color .12s; }
    /* A finger or a hurried hand may miss by a little. */
    .stop::after { content: ""; position: absolute; inset: -7px; }
    .stop:hover { background: #dc2626; border-color: #dc2626; }
    .stop:hover::before { background: #fff; }
    .stop:active { background: #b91c1c; animation: pressed 1ms; }
    @keyframes pressed { to { outline-color: transparent; } }
    .shielded .stop { pointer-events: none; }

    .stopped .edges, .stopped .target, .stopped .pointer { transition-duration: .16s; }
    .stopped .stop { display: none; }
    .stopped .pill {
      padding-right: 18px;
      background: linear-gradient(#18233c, #0b1220 59%) padding-box, linear-gradient(rgb(248 113 113 / .85), rgb(220 38 38 / .6)) border-box;
      box-shadow: 0 4px 14px rgb(11 18 32 / .26), 0 0 18px rgb(248 113 113 / .24);
    }
    .stopped .text { max-width: none; }

    @media (prefers-reduced-motion: reduce) {
      .label, .press { transition-property: opacity; }
    }
  `;

  const SVG = 'http://www.w3.org/2000/svg';
  const make = (parent, tag, className) => {
    const el = document.createElementNS('http://www.w3.org/1999/xhtml', tag);
    if (className) el.className = className;
    parent.append(el);
    return el;
  };
  const draw = (parent, tag, attributes) => {
    const el = document.createElementNS(SVG, tag);
    for (const [name, value] of Object.entries(attributes)) el.setAttribute(name, value);
    parent.append(el);
    return el;
  };
  const gradient = (parent, id, line, stops) => {
    const g = draw(parent, 'linearGradient', { id, gradientUnits: 'userSpaceOnUse', ...line });
    for (const [offset, color, opacity] of stops) draw(g, 'stop', { offset, 'stop-color': color, 'stop-opacity': opacity });
  };

  // The pointer of the DeskUse mark. Its outline is the one of the desktop overlay
  // (crates/winuse-win32/src/overlay/paint.rs): these four points, with round corners from the
  // stroke, and a white line around it. What is visible of its tip begins at 0, 0.
  function drawArrow(parent) {
    const svg = draw(parent, 'svg', { class: 'arrow', viewBox: '-12 -12 52 52' });
    const defs = draw(svg, 'defs', {});
    gradient(defs, 'fill', { x1: 0, y1: 0, x2: 21, y2: 21 }, [[0, '#fbbf24', 1], [0.45, '#f59e0b', 1], [1, '#d97706', 1]]);
    gradient(defs, 'shine', { x1: 0, y1: 0, x2: 0, y2: 17 }, [[0, '#fff', 0.6], [1, '#fff', 0]]);
    const d = 'M3.18 3.18 16.44 7.67 10.24 10.24 7.67 16.44Z';
    for (const [paint, width] of [['#fff', 9], ['url(#fill)', 5.2], ['url(#shine)', 3.5], ['url(#fill)', 1.7]]) {
      const filled = paint !== 'url(#shine)';
      draw(svg, 'path', { d, fill: filled ? paint : 'none', stroke: paint, 'stroke-width': width, 'stroke-linejoin': 'round' });
    }
  }

  // The mark as in assets/brand/favicon.svg, the drawing for small sizes.
  function drawMark(svg) {
    draw(svg, 'rect', { width: 16, height: 16, rx: 3.5, fill: '#0b1220' });
    draw(svg, 'path', {
      fill: '#f59e0b',
      d: 'M10 0H12.5A3.5 3.5 0 0 1 16 3.5V12.5A3.5 3.5 0 0 1 12.5 16H3.5A3.5 3.5 0 0 1 0 12.5V10H2V12.5A1.5 1.5 0 0 0 3.5 14H12.5A1.5 1.5 0 0 0 14 12.5V3.5A1.5 1.5 0 0 0 12.5 2H10z',
    });
    draw(svg, 'path', { fill: '#f8fafc', d: 'M2 2l8 2.5V6L7 7l-1 3H4.5z' });
  }

  function drawStopSign(svg) {
    draw(svg, 'circle', { cx: 8, cy: 8, r: 7.2, fill: '#dc2626' });
    draw(svg, 'rect', { x: 5.4, y: 5.4, width: 5.2, height: 5.2, rx: 0.8, fill: '#fff' });
  }

  // ---- What is on the page -------------------------------------------------------------------

  const RINGS = 3;
  let host = null;
  let root = null;
  let el = null; // the parts by name

  function build() {
    host = make(document.documentElement, 'div');
    root = host.attachShadow({ mode: 'closed' });
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(STYLE);
    root.adoptedStyleSheets = [sheet];

    const layer = make(root, 'div', 'layer');
    // dom.js knows a layer by this, also one that an unloaded copy of the extension has left.
    layer.dataset.deskuse = '';
    layer.lang = language;
    layer.dir = 'ltr';
    const picture = make(layer, 'div');
    picture.ariaHidden = 'true';
    const edges = make(picture, 'div', 'edges');
    make(edges, 'i');
    const target = make(picture, 'div', 'target');
    const rings = Array.from({ length: RINGS }, () => {
      const ring = make(picture, 'div', 'ring');
      for (const part of ['flash', 'r0', 'r1', 'r2', 'inner', 'dot']) make(ring, 'i', part);
      return ring;
    });
    const pointer = make(picture, 'div', 'pointer');
    make(pointer, 'div', 'halo');
    const trail = make(pointer, 'div', 'trail');
    const wheel = make(pointer, 'div', 'wheel');
    const chevrons = [-13, -5, 3].map((top) => {
      const svg = draw(wheel, 'svg', { viewBox: '0 0 18 10' });
      svg.style.top = `${top}px`;
      const line = { d: 'M4 3.2 9 6.8 14 3.2', fill: 'none', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' };
      draw(svg, 'path', { ...line, stroke: '#0b1220', 'stroke-opacity': 0.5, 'stroke-width': 5 });
      draw(svg, 'path', { ...line, stroke: '#fbbf24', 'stroke-width': 2.6 });
      return svg;
    });
    const lean = make(pointer, 'div', 'lean');
    const press = make(lean, 'div', 'press');
    drawArrow(press);
    const label = make(pointer, 'div', 'label');

    const pill = make(layer, 'div', 'pill');
    pill.role = 'group';
    pill.ariaLabel = 'DeskUse';
    pill.dataset.side = 'top';
    const sign = draw(pill, 'svg', { class: 'sign', viewBox: '0 0 16 16', 'aria-hidden': 'true' });
    drawMark(sign);
    const text = make(pill, 'div', 'text');
    // Not a <button>: it must not take the keyboard focus from the page, and a Tab or an Enter
    // that DeskUse sends must not end up here. (The popup has a Stop for the keyboard.)
    const stop = make(pill, 'div', 'stop');
    stop.role = 'button';
    stop.append(words.btnStop);

    el = { layer, edges, target, rings, pointer, trail, wheel, chevrons, lean, press, label, pill, sign, text, stop };
    listen();
  }

  // The events this goes by. document.open() takes every listener off the page, off the window and
  // off all that is in the page, this layer included; a page that writes itself anew would so have a
  // Stop button that does nothing. That is why this runs again whenever the layer has to be put back.
  // (A listener that is still there is not added a second time.)
  function listen() {
    listenForStop();
    window.addEventListener('scroll', onScroll, { capture: true, passive: true });
  }

  // Put the layer on the page, on top of everything, if it is not there. The page may have taken
  // the element away or shown something above it since.
  function attach() {
    if (!host) build();
    if (!host.isConnected) {
      document.documentElement.append(host);
      listen();
    }
    if (!host.matches(':popover-open')) {
      host.popover = 'manual';
      host.showPopover();
    }
    // A page can zoom its root element, and all below it: undo that, so that a pixel is a pixel.
    const zoom = document.documentElement.currentCSSZoom || 1;
    el.layer.style.zoom = zoom === 1 ? '' : 1 / zoom;
    applyHolds();
  }

  function raise() {
    host.hidePopover();
    host.showPopover();
  }

  function remove() {
    for (const name of [...timers.keys()]) cancel(name);
    window.removeEventListener('scroll', onScroll, { capture: true });
    window.removeEventListener('pointerdown', onPressAnywhere, { capture: true });
    for (const type of REST_OF_PRESS) window.removeEventListener(type, onRestOfPress, { capture: true });
    if (el) {
      // An animation that a script has started goes on when its element is gone, and the page would
      // draw frame after frame for it.
      for (const animation of el.layer.getAnimations({ subtree: true })) animation.cancel();
      host.remove();
    }
    host = null;
    root = null;
    el = null;
    flight = null;
    now = { ...START };
  }

  // ---- Time ----------------------------------------------------------------------------------

  const timers = new Map(); // name -> timeout

  function later(name, ms, fn) {
    clearTimeout(timers.get(name));
    timers.set(name, setTimeout(() => {
      timers.delete(name);
      fn();
    }, ms));
  }

  function cancel(name) {
    clearTimeout(timers.get(name));
    timers.delete(name);
  }

  function tick() {
    // The extension was reloaded, updated or turned off: nothing works in this tab any more.
    if (!chrome.runtime || !chrome.runtime.id) {
      remove();
      return;
    }
    later('tick', TICK_MS, tick);
    // The page is just being written anew.
    if (!document.documentElement) return;
    attach();
    // A dialog or an element in full screen that the page has shown since lies above the layer.
    const { left, top, width, height } = el.stop.getBoundingClientRect();
    if (width && root.elementFromPoint(left + width / 2, top + height / 2) !== el.stop && !now.stopped && !isShielded()) raise();
  }

  // ---- Movement ------------------------------------------------------------------------------

  // A value that is pulled to its target and never overshoots (a critically damped spring), as in
  // crates/winuse-win32/src/overlay/motion.rs: where it is after `t` ms, and how fast.
  function spring(from, velocity, to, omega, t) {
    const x = from - to;
    const c = velocity + omega * x;
    const decay = Math.exp(-omega * t);
    return { value: to + (x + c * t) * decay, velocity: (velocity - omega * c * t) * decay };
  }

  const STEP_MS = 8;
  let flight = null; // { from, to, omega, animation }

  // Where the pointer is now, and its speed in pixels per millisecond.
  function pointerNow() {
    const { from, to, omega, animation } = flight;
    if (animation && animation.playState !== 'finished') {
      const t = Number(animation.currentTime) || 0;
      const x = spring(from.x, from.vx, to.x, omega, t);
      const y = spring(from.y, from.vy, to.y, omega, t);
      return { x: x.value, y: y.value, vx: x.velocity, vy: y.velocity };
    }
    return { ...to, vx: 0, vy: 0 };
  }

  const smoothstep = (from, to, x) => {
    const t = Math.min(1, Math.max(0, (x - from) / (to - from)));
    return t * t * (3 - 2 * t);
  };

  // Fly to a point: 130 ms for a short hop, 210 ms across a screen, 80 ms at most when the click
  // is already on its way. A new target in mid-flight bends the path instead of restarting it.
  function fly(to, hurry = false) {
    const shown = el.pointer.classList.contains('on');
    let from;
    if (flight && shown) {
      if (flight.to.x === to.x && flight.to.y === to.y && !hurry) return;
      from = pointerNow();
    } else {
      // It appears a little way off, on the side of the middle of the page.
      const [cx, cy] = [innerWidth / 2 - to.x, innerHeight / 2 - to.y];
      const far = Math.hypot(cx, cy) || 1;
      const part = Math.min(120, far) / far;
      from = { x: to.x + cx * part, y: to.y + cy * part, vx: 0, vy: 0 };
    }
    const far = Math.hypot(to.x - from.x, to.y - from.y);
    const settle = Math.min(130 + Math.min(80, far / 12), hurry ? 80 : Infinity);
    const omega = 5.83 / settle;
    const animations = [el.pointer, el.lean, el.trail].flatMap((part) => part.getAnimations({ subtree: false }));
    for (const a of animations) if (a.id === 'fly') a.cancel();
    const place = ({ x, y }) => `translate(${x}px, ${y}px)`;
    el.pointer.style.transform = place(to);
    el.pointer.classList.add('on');
    flight = { from, to, omega, animation: null };
    if (far < 0.5 || calm()) return;

    const angle = Math.atan2(to.y - from.y, to.x - from.x);
    const path = [];
    const lean = [];
    const trail = [];
    for (let t = 0; ; t += STEP_MS) {
      const x = spring(from.x, from.vx, to.x, omega, t);
      const y = spring(from.y, from.vy, to.y, omega, t);
      // Close enough that nobody sees the rest: it stands on the very point.
      const there = Math.hypot(x.value - to.x, y.value - to.y) < 0.3 || t > 1000;
      const speed = there ? 0 : Math.hypot(x.velocity, y.velocity);
      const stretch = 1 + 0.32 * smoothstep(0.5, 7, speed);
      path.push({ transform: place(there ? to : { x: x.value, y: y.value }) });
      lean.push({ transform: `rotate(${angle}rad) scale(${stretch}, ${1 / Math.sqrt(stretch)}) rotate(${-angle}rad)` });
      trail.push({ transform: `rotate(${angle + Math.PI}rad) scaleX(${Math.min(1, speed * 17 / 98)})`, opacity: smoothstep(0.35, 2.5, speed) });
      if (there) break;
    }
    const timing = { duration: (path.length - 1) * STEP_MS, id: 'fly' };
    flight.animation = el.pointer.animate(path, timing);
    el.lean.animate(lean, timing);
    el.trail.animate(trail, timing);
  }

  // A ring that grows and gets thinner. Scaling makes a line thicker instead, so there are three
  // rings that are always equally large, and each hands over to the next one with a thinner line.
  const RING_MS = 420;
  const RING_STEPS = 14;
  const HANDOVER = [
    (r) => 1 - smoothstep(10, 17, r),
    (r) => smoothstep(9, 16, r) - smoothstep(21, 30, r),
    (r) => smoothstep(20, 29, r),
  ];
  const RINGS_KEYFRAMES = (() => {
    const frames = (size, share) => Array.from({ length: RING_STEPS + 1 }, (_, i) => {
      const t = i / RING_STEPS;
      const r = 5 + 29 * (1 - (1 - t) ** 3);
      return { transform: `scale(${r / size})`, opacity: share(r) * (1 - t ** 2) };
    });
    const [r0, r1, r2] = [11, 22, 34].map((size, i) => frames(size, HANDOVER[i]));
    return { r0, r1, r2, inner: frames(34, () => 0.95) };
  })();

  function ring({ x, y }, button, delay) {
    const place = el.rings[now.ring++ % RINGS];
    place.style.transform = `translate(${x}px, ${y}px)`;
    const [flash, r0, r1, r2, inner, dot] = place.children;
    const run = (part, frames) => part.animate(frames, { duration: RING_MS, delay });
    if (calm()) {
      run(r2, [{ opacity: 1 }, { opacity: 0 }]);
    } else {
      run(flash, [{ transform: 'scale(.45)', opacity: 1, easing: 'ease-out' }, { transform: 'scale(1.15)', opacity: 0 }]);
      run(r0, RINGS_KEYFRAMES.r0);
      run(r1, RINGS_KEYFRAMES.r1);
      run(r2, RINGS_KEYFRAMES.r2);
    }
    // The right button draws a second ring inside, the middle one a dot.
    if (button === 'right') run(inner, calm() ? [{ opacity: 1 }, { opacity: 0 }] : RINGS_KEYFRAMES.inner);
    if (button === 'middle') run(dot, [{ opacity: 1 }, { opacity: 1, offset: 0.5 }, { opacity: 0 }]);
  }

  // ---- The parts -----------------------------------------------------------------------------

  // `marked`: { ref, lead }, the element that the frame goes around, and whether the pointer goes to it.
  const START = { acted: false, attached: false, stopped: false, ring: 0, textWidth: 0, marked: null };
  let now = { ...START };

  function light(level) {
    el.edges.style.opacity = level;
  }

  // Every cue comes through here: the layer is there and stays for another while, or for `lease` ms.
  function touch({ acted = false, attached = now.attached, lease = attached ? LEASE_ATTACHED_MS : LEASE_READING_MS } = {}) {
    attach();
    if (!timers.has('tick')) later('tick', TICK_MS, tick);
    el.layer.classList.remove('leaving');
    cancel('leave');
    if (now.stopped) {
      now.stopped = false;
      el.layer.classList.remove('stopped');
      el.sign.replaceChildren();
      drawMark(el.sign);
    }
    now.acted = now.acted || acted;
    now.attached = attached;
    light(now.acted ? 1 : 0.45);
    later('dim', DIM_AFTER_MS, () => light(now.acted ? 0.6 : 0.45));
    later('lease', lease, leave);
  }

  function leave() {
    if (!el) return;
    el.layer.classList.add('leaving');
    later('leave', LEAVE_MS + 40, remove);
  }

  // The line in the pill. Its width only grows, so the Stop button does not move back and forth
  // under the person's mouse. Where the page has less room than that, the line gives way and not the
  // button.
  function status(line, { quiet = false } = {}) {
    const { text } = el;
    if (text.textContent === line) return;
    // How wide the line is when nothing limits it, with the part of a pixel that Chrome leaves out.
    const wide = () => text.scrollWidth + 1;
    text.style.width = '';
    if (!now.textWidth) {
      text.textContent = words.liveWaiting;
      now.textWidth = wide();
    }
    const first = !text.textContent || text.textContent === words.liveWaiting;
    text.textContent = line;
    text.classList.toggle('quiet', quiet);
    if (!el.stop.matches(':hover')) now.textWidth = Math.max(now.textWidth, wide());
    text.style.width = `${now.textWidth}px`;
    if (!calm() && !(first && quiet)) text.animate([{ opacity: 0.05 }, { opacity: 1 }], { duration: 170, easing: 'ease-out' });
    keepClear();
  }

  function waiting() {
    status(words.liveWaiting, { quiet: true });
  }

  function say(content, className = '') {
    const { label } = el;
    if (label.dataset.said !== content) {
      label.dataset.said = content;
      label.className = `label ${className}${label.classList.contains('on') ? ' on' : ''}`;
      label.replaceChildren();
      if (className === 'keys') {
        for (const key of content.split('\n')) make(label, 'kbd').textContent = key;
      } else {
        make(label, 'i', 'live');
        label.append(content);
      }
    }
    label.classList.add('on');
    cancel('label');
    placeLabel();
  }

  function placeLabel() {
    const { label } = el;
    // Below and to the right of the pointer; on the other side near the edge of the page.
    const { x, y } = flight ? flight.to : { x: 0, y: 0 };
    // In a page that has room for neither it covers the pointer rather than being cut off.
    const width = label.offsetWidth;
    const left = Math.max(8 - x, x + 20 + width + 8 > innerWidth ? -(width + 12) : 20);
    const top = Math.max(8 - y, y + 25 + 38 > innerHeight ? -(30 + 12) : 25);
    label.style.transform = `translate(${left}px, ${top}px)`;
  }

  const boxOf = (ref) => {
    const dom = globalThis.__deskuseDom;
    return ref && dom && dom.boxOf ? dom.boxOf({ ref }) : null;
  };

  // DeskUse uses the element `ref`: put the frame around it, and with `lead` the pointer on it.
  function mark(ref, lead) {
    cancel('target');
    now.marked = ref ? { ref, lead } : null;
    placeMark();
  }

  // The element can lie outside of what is in view: the page is scrolled to it a moment later, and the
  // frame and the pointer come along then (onScroll). Until then the pointer stays where it is.
  function placeMark() {
    const box = now.marked && boxOf(now.marked.ref);
    const inView = box && box.width > 0 && box.height > 0 &&
      box.x + box.width > 0 && box.y + box.height > 0 && box.x < innerWidth && box.y < innerHeight;
    if (inView && now.marked.lead) goTo(middle(box), false);
    if (inView) frame(box);
    else el.target.classList.remove('on');
  }

  // The frame around a control or a field. One around something as large as the page says nothing.
  function frame(box) {
    if (box.width * box.height * 3 > innerWidth * innerHeight) {
      el.target.classList.remove('on');
      return;
    }
    const grow = 4;
    const { style } = el.target;
    const [left, top] = [Math.round(box.x) - grow, Math.round(box.y) - grow];
    const [right, bottom] = [Math.round(box.x + box.width) + grow, Math.round(box.y + box.height) + grow];
    style.transform = `translate(${left}px, ${top}px)`;
    style.width = `${right - left}px`;
    style.height = `${bottom - top}px`;
    style.borderRadius = `${Math.min(box.radius ? box.radius + grow : 8, (bottom - top) / 2)}px`;
    el.target.classList.add('on');
  }

  function unframe(ms) {
    later('target', ms, () => {
      now.marked = null;
      el.target.classList.remove('on');
    });
  }

  // The page moves under the frame.
  function onScroll() {
    if (el && now.marked) placeMark();
  }

  // ---- The Stop button -----------------------------------------------------------------------

  function stop() {
    if (now.stopped) return;
    showStopped();
    chrome.runtime.sendMessage({ type: 'stop' }).catch(() => {});
  }

  function showStopped() {
    now.stopped = true;
    for (const name of ['waiting', 'unanswered', 'label', 'dim', 'lease', 'target']) cancel(name);
    el.layer.classList.add('stopped');
    // Amber means that the AI is in control: not any more.
    light(0);
    el.pointer.classList.remove('on');
    el.target.classList.remove('on');
    el.sign.replaceChildren();
    drawStopSign(el.sign);
    now.textWidth = 1;
    status(words.liveStopped);
    later('lease', STOPPED_MS, leave);
  }

  // The person's press on Stop counts whatever the page does with its events. A page can catch
  // every event before the button gets it, so that is not all this goes by:
  // * The button's :active style is set by the browser itself, before and without the page's
  //   scripts. It starts an animation, and the event of that never leaves the shadow root.
  // * While the page shows a modal dialog, the browser lets no click reach anything outside of
  //   that dialog. A press at the place of the button is then taken as one on it.
  // The clicks of DeskUse itself never get here: see keepClear.
  function listenForStop() {
    root.addEventListener('animationstart', onPressedStyle);
    el.stop.addEventListener('pointerdown', onPressOnStop);
    for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'contextmenu']) {
      el.stop.addEventListener(type, keepFromPage);
    }
    window.addEventListener('pointerdown', onPressAnywhere, { capture: true });
    for (const type of REST_OF_PRESS) window.addEventListener(type, onRestOfPress, { capture: true });
  }

  function onPressedStyle(event) {
    if (event.isTrusted && event.animationName === 'pressed') stop();
  }

  function onPressOnStop(event) {
    if (event.isTrusted && event.button === 0) stop();
  }

  function keepFromPage(event) {
    event.preventDefault();
    event.stopPropagation();
  }

  // While a screenshot is taken, the button is not there for the browser: the rest of a press on its
  // place, the click above all, is the page's. The person has pressed Stop and not what lies below.
  const REST_OF_PRESS = ['mousedown', 'pointerup', 'mouseup', 'click'];
  let taken = false; // the press under way was one on Stop

  function onRestOfPress(event) {
    if (!taken || !event.isTrusted) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.type === 'click') taken = false;
  }

  function onPressAnywhere(event) {
    if (event.isTrusted) taken = false;
    if (!el || !event.isTrusted || event.button !== 0 || now.stopped || isShielded()) return;
    const [x, y] = [event.clientX, event.clientY];
    if (!within(el.stop.getBoundingClientRect(), x, y, 0)) return;
    // Something that only lies above the button leaves it in this list; a dialog takes it out.
    if (root.elementsFromPoint(x, y).includes(el.stop)) return;
    taken = true;
    event.preventDefault();
    event.stopImmediatePropagation();
    stop();
  }

  const within = (box, x, y, room) => box.width > 0 &&
    x >= box.left - room && x <= box.right + room && y >= box.top - room && y <= box.bottom + room;

  const isShielded = () => el.layer.classList.contains('shielded');

  // DeskUse has looked at a point, most likely to click it: dom.js notes it (aimed) and calls this.
  // The pill must not be there. A click has to reach the page and not the Stop button, and the
  // person wants to see what is clicked. So the pill moves to the other end of the page, at once;
  // and where the page is too low for that, clicks go through it for a moment. It is also called
  // whenever the pill appears or grows.
  function keepClear() {
    const aim = globalThis.__deskuseAim;
    if (!el || !aim || performance.now() - aim.at > GUARD_MS || !el.text.textContent) return;
    const { x, y } = aim;
    const { pill } = el;
    const inTheWay = () => within(pill.getBoundingClientRect(), x, y, PILL_CLEAR);
    if (!inTheWay()) return;
    const side = pill.dataset.side;
    pill.dataset.side = side === 'top' ? 'bottom' : 'top';
    if (inTheWay()) {
      pill.dataset.side = side;
      el.layer.classList.add('shielded');
      later('shield', GUARD_MS, () => el.layer.classList.remove('shielded'));
      return;
    }
    if (!calm()) {
      const from = side === 'top' ? '10px' : '-10px';
      pill.animate([{ transform: `translateY(${from})`, opacity: 0 }, { transform: 'none', opacity: 1 }], { duration: 200, easing: 'ease-out' });
    }
  }

  // ---- Screenshots ---------------------------------------------------------------------------

  // dom.js keeps the list of the captures under way (holdLayer): the layer shows only when there
  // is none, also one that is only being put on the page. What was moving waits and then goes on, so
  // that a screenshot right after a click does not swallow the ring.
  let waitingFor = []; // the animations that a capture has halted

  function applyHolds() {
    if (!el) return;
    const held = !!globalThis.__deskuseHolds && globalThis.__deskuseHolds.size > 0;
    if (held && !el.layer.classList.contains('held')) {
      waitingFor = el.layer.getAnimations({ subtree: true }).filter((animation) => animation.playState === 'running');
      for (const animation of waitingFor) animation.pause();
    }
    el.layer.classList.toggle('held', held);
    if (!held) for (const animation of waitingFor.splice(0)) if (animation.playState === 'paused') animation.play();
  }

  function isVisible() {
    return !!el && host.isConnected && getComputedStyle(el.layer).visibility !== 'hidden';
  }

  // ---- Cues ----------------------------------------------------------------------------------

  const KEY_NAMES = {
    ctrl: 'Ctrl', control: 'Ctrl', alt: 'Alt', shift: 'Shift', meta: 'Win', win: 'Win', cmd: 'Win', command: 'Win',
    enter: 'Enter', return: 'Enter', escape: 'Esc', esc: 'Esc', delete: 'Del', del: 'Del', backspace: 'Backspace',
    arrowup: '↑', up: '↑', arrowdown: '↓', down: '↓', arrowleft: '←', left: '←', arrowright: '→', right: '→',
    pageup: 'PgUp', pagedown: 'PgDn', space: 'Space', tab: 'Tab',
  };
  const keyName = (key) => KEY_NAMES[key.toLowerCase()] || (key.length === 1 ? key.toUpperCase() : key[0].toUpperCase() + key.slice(1));

  function line(plain, withName, name) {
    return name ? named(withName, name) : words[plain];
  }

  const middle = (box) => {
    const inside = (from, size, limit) => Math.round((Math.max(from, 0) + Math.min(from + size, limit)) / 2);
    return { x: inside(box.x, box.width, innerWidth), y: inside(box.y, box.height, innerHeight) };
  };

  // The pointer goes to a point that DeskUse uses.
  function goTo({ x, y }, hurry) {
    if (Number.isFinite(x) && Number.isFinite(y)) fly({ x, y }, hurry);
    if (flight) {
      placeLabel();
      globalThis.__deskuseAim = { ...flight.to, at: performance.now() };
      keepClear();
    }
  }

  function sayKeys(keys) {
    status(words.liveKeys);
    say(keys.map(keyName).join('\n'), 'keys');
  }

  const CUES = {
    // DeskUse works in this tab (again): a page that has just loaded, or a tab brought to the front.
    // `at`: where the pointer was on the page before. `lease`: how long the last request counts on.
    show({ attached, at, acted, lease }) {
      touch({ attached, lease });
      now.acted = now.acted || !!acted;
      if (at && !flight) {
        flight = { from: at, to: at, omega: 0, animation: null };
        el.pointer.style.transform = `translate(${at.x}px, ${at.y}px)`;
        el.pointer.classList.add('on');
      }
      waiting();
      light(now.acted ? 1 : 0.45);
    },

    // It looks at the page or loads another one.
    look({ state, attached }) {
      touch({ attached });
      status(words[state]);
    },

    // It is about to use this point or element. `keys`: which ones it is going to press.
    aim({ use, name, ref, x, y, keys, attached }) {
      touch({ acted: true, attached });
      if (use === 'click') {
        goTo({ x, y }, false);
        mark(ref, false);
        status(line('liveClicking', 'liveClickingName', name));
        say(words.livePointer);
      } else {
        mark(ref, true);
        if (keys) {
          sayKeys(keys);
        } else {
          status(line('liveTyping', 'liveTypingName', name));
          say(words.liveTyping);
        }
      }
      later('unanswered', UNANSWERED_MS, () => rest(0));
    },

    press({ x, y, button, clicks, name, attached }) {
      touch({ acted: true, attached });
      goTo({ x, y }, true);
      status(line('liveClicking', 'liveClickingName', name));
      say(words.livePointer);
      for (let i = 0; i < Math.min(RINGS, Math.max(1, clicks)); i++) ring({ x, y }, button, i * 95);
      el.press.classList.add('down');
      later('up', 90, () => el.press.classList.remove('down'));
      unframe(TARGET_REST_MS);
    },

    type({ ref, name, state, attached }) {
      touch({ acted: true, attached });
      if (ref) mark(ref, true);
      status(state ? words[state] : line('liveTyping', 'liveTypingName', name));
      say(words[state || 'liveTyping']);
    },

    keys({ keys, ref, attached }) {
      touch({ acted: true, attached });
      if (ref) mark(ref, true);
      sayKeys(keys);
    },

    scroll({ x, y, dx, dy, attached }) {
      touch({ acted: true, attached });
      goTo({ x, y }, false);
      unframe(0);
      status(words.liveScrolling);
      say(words.livePointer);
      if (!dx && !dy) return;
      el.wheel.className = `wheel ${dy ? (dy > 0 ? 'down' : 'up') : dx > 0 ? 'right' : 'left'}`;
      const lit = [{ opacity: 0 }, { opacity: 0.35, offset: 0.1 }, { opacity: 1, offset: 0.35 }, { opacity: 0.35, offset: 0.7 }, { opacity: 0 }];
      el.chevrons.forEach((chevron, i) => {
        for (const a of chevron.getAnimations()) a.cancel();
        chevron.animate(lit, { duration: 560, delay: calm() ? 0 : i * 90, fill: 'backwards' });
      });
    },

    // The request that acted has been answered. If DeskUse has let go of the tab since, it stays so.
    done({ attached }) {
      if (!el || now.stopped || el.layer.classList.contains('leaving')) return;
      touch({ attached });
      rest(TARGET_REST_MS);
    },

    // DeskUse lets go of the tab.
    end() {
      if (el && !now.stopped) leave();
    },

    // The person stopped DeskUse, here or in another place.
    stopped() {
      if (el && !now.stopped) showStopped();
    },
  };

  function rest(ms) {
    cancel('unanswered');
    const typed = el.label.dataset.said !== words.livePointer;
    unframe(typed && ms ? FIELD_REST_MS : ms);
    later('waiting', WAITING_AFTER_MS, waiting);
    later('label', LABEL_REST_MS, () => el.label.classList.remove('on'));
  }

  // A cue can come late: the page was busy, or a dialog was open. What is long over is not shown any
  // more, only that DeskUse works here.
  const FRESH_MS = 1500;
  const TIMELESS = new Set(['show', 'end', 'stopped']);

  function play(cues) {
    for (const cue of cues) {
      const over = !TIMELESS.has(cue.do) && Date.now() - cue.sent > FRESH_MS;
      const name = over ? 'show' : cue.do;
      if (name !== 'done' && name !== 'end') for (const timer of ['waiting', 'unanswered', 'label']) cancel(timer);
      CUES[name](over ? { attached: cue.attached } : cue);
    }
  }

  globalThis.__deskuseLive = {
    version: VERSION, play, keepClear, applyHolds, isVisible, remove, isLayer: (node) => !!host && node === host,
  };
})();
