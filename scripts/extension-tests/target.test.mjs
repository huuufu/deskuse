// Input reaches the element DeskUse rated, where it is at that moment, or nothing at all.
import assert from 'node:assert/strict';
import { after, before, beforeEach, describe, test } from 'node:test';

import { needsBrowser, start } from './harness.mjs';

const at = (left, top, width = 160, height = 40) => `position:absolute;left:${left}px;top:${top}px;width:${width}px;height:${height}px`;

describe('exact targets', needsBrowser, () => {
  let browser;
  let tab;

  before(async () => {
    browser = await start((other) => ({
      '/': `<title>Targets</title><style>body { margin: 0; height: 3000px; font: 16px/20px sans-serif }</style>
        <button id="go" style="${at(20, 20)}">Go</button>
        <div style="${at(300, 20, 200, 60)}"><span style="display:inline-block;width:150px"></span><a id="wrapped" href="#w">two words that wrap</a></div>
        <button id="under" style="${at(20, 100)}">Under</button><div id="cover" role="dialog" aria-label="Cookies" style="${at(10, 90, 200, 60)};background:#eee"></div>
        <input id="box" type="checkbox" style="${at(20, 200, 20, 20)};margin:0"><label for="box" id="painted" style="${at(20, 200, 200, 20)};background:#ddd">I agree</label>
        <input id="field" aria-label="Field" style="${at(20, 260)}"><input id="other" aria-label="Other" style="${at(300, 260)}">
        <div id="editor" contenteditable style="${at(20, 320, 300, 60)}">Dear</div>
        <ul id="list" role="listbox" style="${at(20, 400, 200, 80)}"><li role="option" tabindex="0">One</li><li role="option" tabindex="-1">Two</li><li role="option" tabindex="-1">Three</li></ul>
        <div id="host" style="${at(300, 400)}"></div>
        <button id="save" style="${at(600, 480)}">Save<i class="tip">Ctrl+S</i></button><button id="icon" style="${at(800, 480)}" onmouseenter="this.textContent = 'Delete'"></button>
        <style>.tip { display: none } button:hover .tip { display: inline }</style>
        <iframe id="mail" srcdoc="<body contenteditable>Hi" style="${at(600, 300, 300, 150)};border:0"></iframe>
        <label style="${at(20, 600)}"><span id="count">Message (11/100)</span><textarea id="message">hello world</textarea></label>
        <form id="form" style="${at(300, 600)}"><button id="del">Delete file</button></form><button id="more" style="${at(500, 600)}">More</button>
        <button id="far" style="${at(20, 2000)}">Far</button>
        <iframe src="${other}/" style="${at(600, 20, 300, 200)};border:0"></iframe>
        <script>
          window.log = [];
          for (const t of ['mousedown', 'click', 'keydown', 'input'])
            addEventListener(t, (e) => log.push(t + ' ' + (e.target.closest('[id]')?.id || e.target.tagName)), true);
          host.attachShadow({ mode: 'open' }).innerHTML = '<button style="width:160px;height:40px"><b>Deep</b></button>';
          message.addEventListener('input', () => { count.textContent = 'Message (' + message.value.length + '/100)'; });
          list.addEventListener('keydown', (e) => { if (e.key === 'ArrowDown') document.activeElement.nextElementSibling?.focus(); });
        </script>`,
    }), { framePages: { '/': '<button style="position:fixed;left:0;top:0;width:200px;height:100px" onclick="this.textContent = \'Clicked\'">Inside</button>' } });
  });
  after(() => browser?.close());

  beforeEach(async () => {
    tab = await browser.open('/', { front: true });
  });

  const pin = () => ({ tab_id: tab, expect_origin: browser.origin });
  const ref = async (query) => (await browser.call('find', { ...pin(), query })).matches[0].match(/e\d+/)[0];
  const resolve = (params) => browser.call('resolve', { ...pin(), ...params });
  // As DeskUse does it: what was rated goes along with the input.
  const rated = ({ element }) => ({
    expect_element: element && { ref: element.ref ?? null, tag: element.tag, role: element.role, type: element.type ?? null, name: element.name_is_text ? null : element.name },
    expect_frames: { frames: element?.frames ?? [], unresolved: false, url: null, src: null },
  });
  const click = (seen, params = {}) => browser.call('click', { ...pin(), x: seen.x, y: seen.y, ...rated(seen), ...params });
  const page = (fn, ...args) => browser.inPage(tab, fn, ...args);
  const log = () => page(() => window.log.splice(0));
  const code = (promise) => promise.then(() => 'done', (e) => e.code);

  test('a link that wraps onto a second line is clicked on one of its lines', async () => {
    const link = await ref('two words');
    const seen = await resolve({ use: 'click', ref: link });
    assert.equal(seen.element.tag, 'a');
    assert.equal(seen.covered_by, undefined);
    await click(seen, { ref: link });
    assert.deepEqual(await log(), ['mousedown wrapped', 'click wrapped']);
  });

  test('an element that can be clicked where it is does not move the page', async () => {
    await resolve({ use: 'click', ref: await ref('Go') });
    assert.equal(await page(() => scrollY), 0);
    const seen = await resolve({ use: 'click', ref: await ref('Far') });
    assert.equal(seen.element.name, 'Far');
    assert.ok(await page(() => scrollY) > 0);
  });

  test('what covers the element is reported, and is what gets rated', async () => {
    const seen = await resolve({ use: 'click', ref: await ref('Under') });
    assert.deepEqual([seen.covered_by.role, seen.covered_by.name], ['dialog', 'Cookies']);
    assert.equal(seen.element.name, 'Cookies');
  });

  test('a control under its own label is not covered', async () => {
    const box = await ref('I agree');
    const checkbox = await page(() => document.getElementById('box').getBoundingClientRect().x);
    const seen = await browser.call('resolve', { ...pin(), use: 'click', x: checkbox + 10, y: 210 });
    assert.equal(seen.element.name, 'I agree');
    await click(await resolve({ use: 'click', ref: box }), { ref: box });
    assert.equal(await page(() => document.getElementById('box').checked), true);
  });

  test('shadow roots and frames of other sites', async () => {
    const deep = await ref('Deep');
    const seen = await resolve({ use: 'click', ref: deep });
    assert.deepEqual([seen.element.name, seen.covered_by], ['Deep', undefined]);
    assert.equal(await code(click(seen, { ref: deep })), 'done');
    const inside = await resolve({ use: 'click', x: 700, y: 60 });
    assert.equal(inside.element.name, 'Inside');
    assert.equal(await code(click(inside)), 'done');
    // The click changed the button: the same click again would press something else.
    assert.equal(await code(click(inside)), 'ELEMENT_CHANGED');
  });

  test('an element that has moved is clicked where it is now', async () => {
    const go = await ref('Go');
    const seen = await resolve({ use: 'click', ref: go });
    await page(() => { document.getElementById('go').style.left = '900px'; document.getElementById('go').style.top = '400px'; });
    await click(seen, { ref: go });
    assert.deepEqual(await log(), ['mousedown go', 'click go']);
  });

  test('the mouse follows an element that moves when it arrives', async () => {
    const go = await ref('Go');
    const seen = await resolve({ use: 'click', ref: go });
    await page(() => {
      const button = document.getElementById('go');
      const places = ['490px', '550px'];
      button.addEventListener('mousemove', () => { if (places.length) button.style.top = places.shift(); });
    });
    await click(seen, { ref: go });
    assert.deepEqual(await log(), ['mousedown go', 'click go']);
  });

  test('nothing is pressed when another element took the place of the rated one', async () => {
    const changes = {
      'another element on top': () => { const b = document.createElement('button'); b.textContent = 'Delete all'; b.style.cssText = 'position:absolute;left:0;top:0;width:300px;height:80px'; document.body.append(b); },
      'another text': () => { document.getElementById('go').textContent = 'Delete all'; },
      'another role': () => { document.getElementById('go').setAttribute('role', 'link'); },
      'another place': () => { document.getElementById('go').style.left = '900px'; },
      'another element when the mouse arrives': () => { document.getElementById('go').addEventListener('mousemove', (e) => { e.target.textContent = 'Delete all'; }); },
    };
    for (const [name, change] of Object.entries(changes)) {
      const seen = await resolve({ use: 'click', x: 100, y: 40 });
      assert.equal(seen.element.name, 'Go', name);
      await page(change);
      assert.equal(await code(click(seen)), 'ELEMENT_CHANGED', name);
      assert.deepEqual(await log(), [], name);
      await browser.call('navigate', { ...pin(), history: 'reload' });
    }
    // The element is the same, but the page gave it another text: it was not rated with that one.
    const go = await ref('Go');
    const seen = await resolve({ use: 'click', ref: go });
    await page(changes['another text']);
    assert.equal(await code(click(seen, { ref: go })), 'ELEMENT_CHANGED');
    assert.deepEqual(await log(), []);
  });

  test('a tooltip that a button shows inside itself does not make it another button', async () => {
    const save = await resolve({ use: 'click', x: 680, y: 500 });
    assert.equal(save.element.name, 'Save');
    // Nothing is pressed with text that was not rated: DeskUse is told what the button says now,
    // rates that, and names it.
    const renamed = await click(save).catch((e) => e);
    assert.equal(renamed.code, 'ELEMENT_RENAMED');
    assert.deepEqual([renamed.element.name, renamed.element.ref], ['SaveCtrl+S', save.element.ref]);
    assert.deepEqual(await log(), []);
    await click({ ...save, element: renamed.element });
    assert.deepEqual(await log(), ['mousedown save', 'click save']);
    // The tooltip tells what an icon does: the model did not know it when it chose the icon.
    const icon = await resolve({ use: 'click', x: 880, y: 500 });
    assert.equal(icon.element.name, '');
    assert.equal(await code(click(icon)), 'ELEMENT_CHANGED');
    assert.deepEqual(await log(), []);
    const again = await resolve({ use: 'click', x: 880, y: 500 });
    assert.equal(again.element.name, 'Delete');
    assert.equal(await code(click(again)), 'done');
  });

  test('an editor that is a whole document gets its text', async () => {
    const editor = await ref('Hi');
    const seen = await resolve({ use: 'field', ref: editor });
    assert.equal(seen.element.tag, 'body');
    const type = { ...pin(), text: 'Hello', ...rated(seen) };
    await browser.call('type', { ...type, ref: editor, clear_first: true });
    const inside = () => page(() => document.getElementById('mail').contentDocument.body.innerText.trim());
    assert.equal(await inside(), 'Hello');
    assert.equal((await resolve({ use: 'focus' })).element.tag, 'body');
    await browser.call('type', type);
    assert.equal(await inside(), 'HelloHello');
  });

  test('text goes only to the rated field', async () => {
    const field = await ref('Field');
    const type = (seen, params) => browser.call('type', { ...pin(), text: 'hello', ...rated(seen), ...params });
    const seen = await resolve({ use: 'field', ref: field });
    await type(seen, { ref: field });
    assert.equal(await page(() => document.getElementById('field').value), 'hello');
    // The focus went somewhere else after it was rated.
    const focused = await resolve({ use: 'focus' });
    assert.equal(focused.element.name, 'Field');
    await page(() => document.getElementById('other').focus());
    assert.equal(await code(type(focused)), 'ELEMENT_CHANGED');
    // The page sends the focus on when the field gets it.
    await page(() => document.getElementById('field').addEventListener('focus', () => document.getElementById('other').focus()));
    assert.equal(await code(type(seen, { ref: field })), 'NOT_A_FIELD');
    assert.equal(await page(() => document.getElementById('other').value), '');
  });

  test('typing into page content changes its name, and still goes on', async () => {
    const editor = await ref('Dear');
    const seen = await resolve({ use: 'field', ref: editor });
    assert.equal(seen.element.name_is_text, true);
    const typed = { ...pin(), ref: editor, text: 'Hello', clear_first: true, press_enter: true, ...rated(seen) };
    assert.equal(await code(browser.call('type', typed)), 'done');
    assert.match(await page(() => document.getElementById('editor').innerText), /^Hello\n/);
  });

  test('a label that counts the characters does not stop the typing half way', async () => {
    const seen = await resolve({ use: 'field', ref: await ref('textbox Message') });
    assert.equal(seen.element.name, 'Message (11/100)');
    const typed = { ...pin(), ref: seen.element.ref, text: 'Bye', clear_first: true, press_enter: true, ...rated(seen) };
    assert.equal(await code(browser.call('type', typed)), 'done');
    assert.equal(await page(() => document.getElementById('message').value), 'Bye\n');
    // Another text before anything was done is still another field.
    assert.equal(await code(browser.call('type', typed)), 'ELEMENT_CHANGED');
    // And so is another element after the first step: nothing is typed into it.
    const next = await resolve({ use: 'field', ref: seen.element.ref });
    await page(() => document.getElementById('message').addEventListener('input', () => document.getElementById('other').focus(), { once: true }));
    assert.equal(await code(browser.call('type', { ...typed, ...rated(next) })), 'ELEMENT_CHANGED');
    assert.equal(await page(() => document.getElementById('other').value), '');
  });

  test('a reference that takes no text is refused instead of typing elsewhere', async () => {
    await page(() => document.getElementById('other').focus());
    const label = await browser.inWorker(async (id) => (await inPage(id, 'find', { query: 'label I agree' })).matches[0].match(/e\d+/)[0], tab);
    const seen = await resolve({ use: 'field', ref: label });
    assert.equal(seen.element.role, 'label');
    assert.equal(await code(browser.call('type', { ...pin(), ref: label, text: 'x', ...rated(seen) })), 'NOT_A_FIELD');
    assert.equal(await page(() => document.getElementById('other').value), '');
  });

  test('keys start at the rated element and may move the focus on', async () => {
    await page(() => document.querySelector('#list li').focus());
    const seen = await resolve({ use: 'focus' });
    assert.equal(seen.element.name, 'One');
    const keys = { ...pin(), keys: ['ArrowDown'], repeat: 2, ...rated(seen) };
    assert.equal((await browser.call('key', keys)).pressed, 2);
    assert.equal(await page(() => document.activeElement.textContent), 'Three');
    assert.equal(await code(browser.call('key', keys)), 'ELEMENT_CHANGED');
  });

  test('Enter and Space press only the control that was rated, however often', async () => {
    const press = async (id, keys, repeat = 3) => {
      await page((i) => document.getElementById(i).focus(), id);
      await log();
      const seen = await resolve({ use: 'focus' });
      const { pressed } = await browser.call('key', { ...pin(), keys, repeat, ...rated(seen) });
      return [pressed, (await log()).filter((e) => e.startsWith('click'))];
    };
    // The same button again and again: a list that grows, a page that is turned.
    assert.deepEqual(await press('more', ['Enter']), [3, ['click more', 'click more', 'click more']]);
    // A press opens a question, and the focus is on its button.
    await page(() => document.getElementById('form').addEventListener('submit', (e) => {
      e.preventDefault();
      document.body.insertAdjacentHTML('beforeend', '<dialog id="ask"><button id="sure">Delete all files for ever</button></dialog>');
      document.getElementById('ask').showModal();
    }));
    for (const keys of [['Enter'], ['shift', 'Enter'], ['Space']]) {
      assert.deepEqual(await press('del', keys), [1, ['click del']], keys.join('+'));
      await page(() => document.getElementById('ask').remove());
    }
    // The button becomes another one.
    await page(() => document.getElementById('more').addEventListener('click', (e) => { e.target.textContent += ' and delete everything'; }));
    assert.deepEqual(await press('more', ['Enter']), [1, ['click more']]);
    // New lines in a text are no presses of a control, even if the page counts them in the label.
    await page(() => { document.getElementById('message').value = ''; });
    assert.equal((await press('message', ['Enter']))[0], 3);
    assert.equal(await page(() => document.getElementById('message').value), '\n\n\n');
  });

  test('a form field that has become another one is not set', async () => {
    const field = await ref('Field');
    const seen = await resolve({ use: 'field', ref: field });
    const set = () => browser.call('form_input', { ...pin(), ref: field, value: '1', ...rated(seen) });
    await page(() => document.getElementById('field').setAttribute('aria-label', 'Amount to pay'));
    assert.equal(await code(set()), 'ELEMENT_CHANGED');
    await page(() => document.getElementById('field').setAttribute('aria-label', 'Field'));
    assert.equal(await code(set()), 'done');
    assert.equal(await page(() => document.getElementById('field').value), '1');
  });
});
