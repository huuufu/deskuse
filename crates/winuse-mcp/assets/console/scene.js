// ---------------------------------------------------------------- the signs over a picture
// What the AI does, drawn over a picture of the desktop. It follows the overlay on the desktop
// (crates/winuse-win32/src/overlay/scene.rs): the same flight, the same times, the same signs.
// Positions are kept in screen pixels and turned into places on the picture when they are
// drawn, so the picture may change its size at any moment.
//
// Per cue this writes transforms and opacities only. The loop that moves the pointer runs
// while it flies and stops when it has arrived; a picture nothing happens on costs nothing.
const SCENE = {
  targetRest: 170, // the frame stays this long after the click
  labelRest: 1500, // the words go this long after the action has returned
  breatheFor: 6000, // the light stops breathing this long after the last action
  linger: 12000, // everything goes this long after the last action
  ring: 420,
  edge: 16, // room for the light around a target piece
  grow: 3
};
const smoothstep = (a, b, x) => { const v = Math.min(1, Math.max(0, (x - a) / (b - a))); return v * v * (3 - 2 * v); };

// A value that is pulled to its target and never overshoots (a critically damped spring). The
// step is the exact solution, so the path does not depend on the frame rate, and a new target
// in mid-flight bends the path instead of restarting it.
function springStep(s, target, settle, dt) {
  if (settle <= 0) { s.v = target; s.d = 0; return; }
  const w = 5.83 / settle;
  const x = s.v - target;
  const c = s.d + w * x;
  const k = Math.exp(-w * dt);
  s.v = target + (x + c * dt) * k;
  s.d = (s.d - w * c * dt) * k;
}

function createScene(host) {
  host.appendChild($('tplScene').content.cloneNode(true));
  const q = (sel) => host.querySelector(sel);
  const edges = q('.sc-edges'), target = q('.sc-target'), trail = q('.sc-trail'), pointer = q('.sc-pointer');
  const halo = q('.sc-halo'), tilt = q('.sc-tilt'), arrow = q('.sc-arrow'), wheel = q('.sc-wheel');
  const label = q('.sc-label'), status = q('.sc-status');
  const pills = Array.from(label.children); // the pointer's words, typing, keys
  const pieces = Array.from(target.children);
  const rings = Array.from(host.querySelectorAll('.sc-ring'));
  const options = { small: 0, pointer: true, edges: true, status: false, calm: false, linger: SCENE.linger };

  let w = 0, h = 0, s = 1; // size of the picture, and of the signs on it
  let view = [0, 0, 1, 1]; // the part of the desktop the picture shows
  const x = { v: 0, d: 0 }, y = { v: 0, d: 0 };
  let goal = null, settle = 0, track = null, last = 0, raf = 0;
  let shown = false, busy = false, acted = false, behind = false, breatheUntil = 0, breath = null; // behind: in a window that stays where it is
  let active = false; // the signs belong to something now, also while it is outside the picture
  let labelIndex = 0, labelWidth = [0, 0, 0], nextRing = 0;
  let aimed = null, frameRect = null; // the target, and the same when the picture has it
  let restTimer = 0, targetTimer = 0, thinkTimer = 0, lingerTimer = 0;

  const calm = () => options.calm || reducedMotion.matches;
  const placeX = (px) => (px - view[0]) / (view[2] - view[0]) * w;
  const placeY = (py) => (py - view[1]) / (view[3] - view[1]) * h;
  const inside = (p) => p[0] >= view[0] && p[0] < view[2] && p[1] >= view[1] && p[1] < view[3];
  const fade = (el, on) => { el.style.opacity = on === true ? '1' : (on ? String(on) : '0'); if (el.dataset) el.dataset.on = on ? 'true' : 'false'; };

  function size() {
    const box = host.getBoundingClientRect();
    if (box.width === w && box.height === h) return;
    w = box.width;
    h = box.height;
    s = Math.min(1.15, Math.max(.62, w / (options.small || 1050)));
    host.style.setProperty('--s', s.toFixed(3));
    measure();
    if (frameRect) placeTarget(frameRect);
    draw(0);
  }
  // Measured when the size or the language changes, never per cue.
  function measure() {
    labelWidth = pills.map((p) => p.offsetWidth);
  }
  function words() {
    pills[0].lastElementChild.textContent = t('overlay.pointer');
    pills[1].lastElementChild.textContent = t('overlay.typing');
    measure();
  }

  function draw(dt) {
    if (!goal && !shown) return;
    const px = placeX(x.v), py = placeY(y.v);
    const vx = x.d * w / (view[2] - view[0]), vy = y.d * h / (view[3] - view[1]);
    const speed = Math.hypot(vx, vy);
    pointer.style.transform = 'translate3d(' + px.toFixed(2) + 'px,' + py.toFixed(2) + 'px,0)';
    // The arrow stretches a little in the direction it flies in.
    const stretch = 1 + .32 * smoothstep(.5, 7, speed / s);
    if (stretch > 1.002) {
      const ux = vx / speed, uy = vy / speed, narrow = 1 / Math.sqrt(stretch);
      const a = stretch * ux * ux + narrow * uy * uy, b = (stretch - narrow) * ux * uy, d = stretch * uy * uy + narrow * ux * ux;
      tilt.style.transform = 'matrix(' + a.toFixed(3) + ',' + b.toFixed(3) + ',' + b.toFixed(3) + ',' + d.toFixed(3) + ',0,0)';
    } else if (tilt.style.transform) {
      tilt.style.transform = '';
    }
    const strength = shown ? .8 * smoothstep(.25 * s, 1.8 * s, speed) : 0;
    if (strength > .01) {
      const long = Math.min(speed * 17, 98 * s) / 98;
      trail.style.transform = 'translate3d(' + (px + 6 * s).toFixed(1) + 'px,' + (py + 6 * s).toFixed(1) + 'px,0) rotate(' + Math.atan2(-vy, -vx).toFixed(3) + 'rad) scaleX(' + long.toFixed(3) + ')';
    }
    trail.style.opacity = strength > .01 ? strength.toFixed(2) : '0';
    placeLabel(px, py);
  }
  // Below and to the right of the pointer, on the other side where the picture ends.
  function placeLabel(px, py) {
    const width = labelWidth[labelIndex] || 0, height = 29 * s;
    let lx = px + 20 * s, ly = py + 26 * s;
    if (lx + width > w - 6) lx = Math.max(6, px - 14 * s - width);
    if (ly + height > h - 6) ly = py - 20 * s - height;
    label.style.transform = 'translate3d(' + lx.toFixed(1) + 'px,' + ly.toFixed(1) + 'px,0)';
  }
  function trackAt(now) {
    const done = Math.min(1, Math.max(0, (now - track.at) / track.ms));
    let left = track.length * done;
    for (let i = 1; i < track.path.length; i++) {
      const a = track.path[i - 1], b = track.path[i];
      const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
      if (left <= len && len > 0) return [a[0] + (b[0] - a[0]) * left / len, a[1] + (b[1] - a[1]) * left / len];
      left -= len;
    }
    return track.path[track.path.length - 1];
  }
  function step(now) {
    raf = 0;
    const dt = Math.min(100, Math.max(0, now - last));
    last = now;
    if (track) {
      goal = trackAt(now);
      if (now - track.at >= track.ms) { track = null; pointer.dataset.held = 'false'; }
    }
    if (!goal) return;
    springStep(x, goal[0], settle, dt);
    springStep(y, goal[1], settle, dt);
    const there = Math.hypot(x.v - goal[0], y.v - goal[1]) < .3 && Math.hypot(x.d, y.d) < .01;
    if (there) { x.v = goal[0]; y.v = goal[1]; x.d = y.d = 0; }
    draw(dt);
    if (track || !there) raf = requestAnimationFrame(step);
  }
  function run() {
    if (raf) return;
    last = performance.now();
    raf = requestAnimationFrame(step);
  }

  function fly(to) {
    track = null;
    pointer.dataset.held = 'false';
    if (!shown) {
      // The first time it comes from where it was last, or from the middle of the picture.
      if (!goal) { x.v = (view[0] + view[2]) / 2; y.v = (view[1] + view[3]) / 2; }
      x.d = y.d = 0;
    }
    if (!goal || goal[0] !== to[0] || goal[1] !== to[1] || !settle) {
      // 130 ms for a short hop, 210 ms across a screen.
      settle = 130 + Math.min(80, Math.hypot(to[0] - x.v, to[1] - y.v) / 12);
    }
    goal = to;
    active = true;
    if (calm() || document.hidden) settle = 0;
    showPointer(inside(to));
    run();
  }
  function showPointer(on) {
    shown = on && options.pointer;
    fade(pointer, shown);
    if (!shown) fade(label, false);
    if (api.onElsewhere) api.onElsewhere(!on);
  }
  function say(index) {
    if (labelIndex !== index || pills[index].dataset.on !== 'true') {
      labelIndex = index;
      pills.forEach((p, i) => { p.dataset.on = i === index ? 'true' : 'false'; });
      if (goal) placeLabel(placeX(x.v), placeY(y.v));
    }
    fade(label, shown);
  }
  function placeTarget(r) {
    // At least as large as its two corners.
    // On whole pixels of the display, so that no seam shows between the pieces.
    const px = window.devicePixelRatio || 1, snap = (v) => Math.round(v * px) / px;
    let left = snap(placeX(r.left) - SCENE.grow), right = snap(placeX(r.right) + SCENE.grow), top = snap(placeY(r.top) - SCENE.grow), bottom = snap(placeY(r.bottom) + SCENE.grow);
    const min = 20;
    if (right - left < min) { const m = (left + right) / 2; left = m - min / 2; right = m + min / 2; }
    if (bottom - top < min) { const m = (top + bottom) / 2; top = m - min / 2; bottom = m + min / 2; }
    const e = SCENE.edge, c = 26, inX = right - left - 2 * (c - e), inY = bottom - top - 2 * (c - e);
    const at = (piece, x, y, sx, sy) => { piece.style.transform = 'translate3d(' + x.toFixed(2) + 'px,' + y.toFixed(2) + 'px,0)' + (sx === undefined ? '' : ' scale(' + sx.toFixed(4) + ',' + sy.toFixed(4) + ')'); };
    at(pieces[0], left - e, top - e);
    at(pieces[1], right - (c - e), top - e);
    at(pieces[2], left - e, bottom - (c - e));
    at(pieces[3], right - (c - e), bottom - (c - e));
    at(pieces[4], left + (c - e), top - e, inX / 16, 1);
    at(pieces[5], left + (c - e), bottom - (c - e), inX / 16, 1);
    at(pieces[6], left - e, top + (c - e), 1, inY / 16);
    at(pieces[7], right - (c - e), top + (c - e), 1, inY / 16);
  }
  function frameTarget() {
    frameRect = aimed && options.pointer && inside([(aimed.left + aimed.right) / 2, (aimed.top + aimed.bottom) / 2]) ? aimed : null;
    if (frameRect) placeTarget(frameRect);
    fade(target, !!frameRect);
  }
  function showTarget(r) {
    clearTimeout(targetTimer);
    aimed = r || null;
    frameTarget();
  }
  function targetGoes(after) {
    clearTimeout(targetTimer);
    targetTimer = setTimeout(() => { aimed = null; frameTarget(); }, after);
  }
  function ring(point, button, delay) {
    if (!options.pointer || !inside(point) || document.hidden) return;
    const el = rings[nextRing];
    nextRing = (nextRing + 1) % rings.length;
    el.style.transform = 'translate3d(' + placeX(point[0]).toFixed(1) + 'px,' + placeY(point[1]).toFixed(1) + 'px,0)';
    const quiet = calm();
    const time = { duration: SCENE.ring, delay: delay, easing: 'cubic-bezier(.2,.7,.3,1)', fill: 'backwards' };
    const [flash, thick, thin] = el.children;
    if (quiet) {
      thin.animate([{ opacity: 0, transform: 'scale(.8)' }, { opacity: 1, transform: 'scale(.8)', offset: .2 }, { opacity: 0, transform: 'scale(.8)' }], time);
      return;
    }
    flash.animate([{ opacity: 0, transform: 'scale(.35)' }, { opacity: .9, transform: 'scale(.5)', offset: .08 }, { opacity: 0, transform: 'scale(1)' }], time);
    thick.animate([{ opacity: 0, transform: 'scale(.15)' }, { opacity: 1, transform: 'scale(.25)', offset: .06 }, { opacity: .75, transform: 'scale(.62)', offset: .35 }, { opacity: 0, transform: 'scale(.9)' }], time);
    thin.animate([{ opacity: 0, transform: 'scale(.3)' }, { opacity: .85, transform: 'scale(.7)', offset: .35 }, { opacity: 0, transform: 'scale(1)' }], time);
    if (button === 'right') thin.animate([{ opacity: 0, transform: 'scale(.2)' }, { opacity: .7, transform: 'scale(.45)', offset: .4 }, { opacity: 0, transform: 'scale(.62)' }], Object.assign({ composite: 'add' }, time));
    if (delay === 0) arrow.animate([{ transform: 'scale(1)' }, { transform: 'scale(.84)', offset: .35 }, { transform: 'scale(1)' }], { duration: 240, easing: 'ease-out' });
  }
  function turnWheel(dx, dy) {
    wheel.dataset.dir = dy > 0 ? 'down' : (dy < 0 ? 'up' : (dx > 0 ? 'right' : 'left'));
    if (document.hidden) return;
    Array.from(wheel.children).forEach((i, n) => {
      i.animate([{ opacity: 0 }, { opacity: 1, offset: .3 }, { opacity: .25, offset: .62 }, { opacity: .9, offset: .8 }, { opacity: 0 }], { duration: 640, delay: n * 60, fill: 'backwards' });
    });
  }

  // The light around the pointer and along the edges breathes while the AI is at work.
  function breathe() {
    if (breath || calm() || document.hidden) return;
    const keys = (low) => [{ opacity: 1 }, { opacity: low }, { opacity: 1 }];
    const time = { duration: 1600, easing: 'ease-in-out' };
    breath = halo.animate(keys(.6), time);
    breath.onfinish = () => { breath = null; if (performance.now() < breatheUntil || busy) breathe(); };
    breath.oncancel = () => { breath = null; };
  }
  function light() {
    fade(edges, options.edges && !behind ? (acted ? 1 : .5) : false);
  }
  function touch() {
    breatheUntil = performance.now() + SCENE.breatheFor;
    light();
    breathe();
    clearTimeout(restTimer);
    clearTimeout(lingerTimer);
    if (busy) return;
    restTimer = setTimeout(() => fade(label, false), SCENE.labelRest);
    lingerTimer = setTimeout(clear, options.linger);
    clearTimeout(thinkTimer);
  }
  function clear() {
    track = null;
    busy = acted = active = false;
    clearTimeout(restTimer);
    clearTimeout(lingerTimer);
    showTarget(null);
    fade(label, false);
    fade(edges, false);
    fade(status, false);
    shown = false;
    fade(pointer, false);
    trail.style.opacity = '0';
    pointer.dataset.held = 'false';
    if (api.onElsewhere) api.onElsewhere(false);
  }

  // Words of the moment next to the pointer, in place of the two it always has.
  function sayOnce(text) {
    pills[2].replaceChildren(document.createTextNode(text));
    labelWidth[2] = pills[2].offsetWidth;
    say(2);
  }

  function cue(c) {
    switch (c.cue) {
      case 'aim':
        busy = true;
        behind = !!c.behind;
        acted = !(c.action === 'look' || c.action === 'wait');
        touch();
        if (c.point) fly(c.point);
        if (behind) sayOnce(t('overlay.behind'));
        else if (c.action === 'type') say(1);
        else if (c.action === 'click' || c.action === 'hover' || c.action === 'scroll' || c.action === 'drag') say(0);
        showTarget(c.target);
        break;
      case 'press':
        acted = true;
        touch();
        fly(c.point);
        settle = Math.min(settle, 80);
        for (let n = 0; n < Math.min(3, Math.max(1, c.clicks)); n++) ring(c.point, c.button, n * 95);
        if (!behind) say(0);
        targetGoes(SCENE.targetRest);
        break;
      case 'drag':
        if (!c.path || !c.path.length) break;
        acted = true;
        touch();
        fly(c.path[0]);
        settle = calm() ? 0 : 70;
        track = { path: c.path, at: performance.now(), ms: Math.max(1, c.duration_ms), length: c.path.reduce((sum, p, i) => sum + (i ? Math.hypot(p[0] - c.path[i - 1][0], p[1] - c.path[i - 1][1]) : 0), 0) };
        pointer.dataset.held = 'true';
        say(0);
        run();
        break;
      case 'scroll':
        acted = true;
        touch();
        if (c.point) fly(c.point);
        turnWheel(c.dx, c.dy);
        if (!behind) say(0);
        break;
      case 'typing':
        acted = true;
        touch();
        if (!behind) say(1);
        break;
      case 'keys': {
        acted = true;
        touch();
        const caps = String(c.chord).split(' + ');
        pills[2].replaceChildren(...caps.map((k) => el('kbd', '', k)));
        // Close enough to keep the label on the picture; reading its real width would force a
        // layout for every shortcut.
        labelWidth[2] = (12 + caps.reduce((sum, k) => sum + Math.max(20, 14 + k.length * 7.5) + 4, 0)) * s;
        say(2);
        break;
      }
      case 'point':
        // The AI shows the person something: the pointer, a frame, and its words.
        busy = acted = behind = false;
        touch();
        clearTimeout(restTimer);
        fly(c.point);
        showTarget(c.target);
        targetGoes(c.duration_ms);
        sayOnce(c.text || t('overlay.here'));
        restTimer = setTimeout(() => fade(label, false), c.duration_ms);
        clearTimeout(lingerTimer);
        lingerTimer = setTimeout(clear, Math.max(options.linger, c.duration_ms + 500));
        break;
      case 'done':
        busy = false;
        targetGoes(SCENE.targetRest);
        touch();
        break;
      case 'state':
        if (c.state !== 'ready' && c.state !== 'busy') clear();
        break;
      default:
    }
  }
  // A picture from before: the signs stand where they were, without words and light.
  function still(mark) {
    clear();
    if (!mark || !mark.point || !inside(mark.point)) return;
    x.v = mark.point[0];
    y.v = mark.point[1];
    x.d = y.d = 0;
    goal = mark.point;
    shown = active = true;
    fade(pointer, true);
    if (mark.target) showTarget(mark.target);
    draw(0);
  }

  const api = {
    cue: cue,
    clear: clear,
    still: still,
    size: size,
    words: words,
    options: options,
    where: () => (goal && shown ? (goal[0] - view[0]) / (view[2] - view[0]) : 0), // from left to right, 0..1
    onElsewhere: null,
    setView: (rect) => {
      if (rect.join() === view.join()) return;
      view = rect;
      frameTarget();
      if (!goal || !active) return;
      const was = shown;
      showPointer(inside(goal));
      if (shown && !was && busy) say(labelIndex);
      draw(0);
    },
    status: (text) => {
      status.querySelector('span span').textContent = text;
      fade(status, options.status && !!text);
    }
  };
  words();
  new ResizeObserver(size).observe(host);
  return api;
}
