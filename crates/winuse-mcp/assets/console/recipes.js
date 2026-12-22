// ---------------------------------------------------------------- recipes: steps that the AI has kept
// An agent on this PC has a DeskUse of its own. When it keeps a recipe, no event comes here, so
// the list is read again while it is open.
const RECIPES_EVERY_MS = 3000;
let recipes = null; // null: not known
let recipesAt = 0; // when they were asked for
const openRecipes = new Set();
const readRecipes = new Set(); // whose steps the person has had before them
let recipeCards = 0; // how many were made: each has an id of its own

// The page reads the list again by itself, too. Then the steps that the person has read stay as
// they are: Run sends those, and the server refuses them when the file has others by now.
// `fresh`: they have opened the view, or were told that it is read again.
async function loadRecipes(fresh) {
  recipesAt = Date.now();
  try {
    const d = await getJson('/api/local/recipes');
    if (d) {
      const now = d.recipes || [];
      const before = fresh || !recipes ? [] : recipes;
      if (fresh) { readRecipes.clear(); for (const name of openRecipes) readRecipes.add(name); }
      // Nobody loses the field they are typing in: the next letters would be keys of the page.
      const field = document.activeElement.closest('.recipe input');
      const typedIn = (r) => !!field && $('recipeList').rowsByKey.get(r.name).contains(field);
      recipes = now.map((r) => {
        const old = before.find((b) => b.name === r.name);
        const stays = old && old.text !== r.text && (readRecipes.has(r.name) || typedIn(r));
        return stays ? Object.assign(old, { age_sec: r.age_sec }) : r;
      }).concat(before.filter((b) => typedIn(b) && !now.some((r) => r.name === b.name)));
    }
  } catch (_) {}
  renderRecipes();
}
// A gap in a text, "{{month}}", is what the person fills in. Other braces are only braces.
function withGaps(node, text, values) {
  for (const part of String(text).split(/(\{\{[^{}]+\}\})/)) {
    const gap = part.startsWith('{{') ? part.slice(2, -2).trim() : '';
    node.append(values.includes(gap) ? el('span', 'gap', gap) : visible(part));
  }
  return node;
}
const BUTTON = { left: '', right: 'web.recipes.click_right', middle: 'web.recipes.click_middle' };
const CLICKS = { 1: '', 2: 'web.recipes.click_double', 3: 'web.recipes.click_triple' };
function recipeStep(step, values) {
  const li = el('li');
  const mark = el('span', 'kind-ico');
  mark.appendChild(icon(actionInfo(step.action).icon));
  const text = el('span', 'recipe-words');
  const more = Object.assign({}, step.more);
  // What there are words for is said with them, the rest by its name in the file.
  const take = (name, words) => {
    if (!Object.hasOwn(words, more[name])) return '';
    const key = words[more[name]];
    delete more[name];
    return key;
  };
  const add = (className, what) => { if (what) text.append(' ', withGaps(el('span', className), what, values)); };
  const how = step.action === 'click' ? take('button', BUTTON) || take('clicks', CLICKS) : '';
  text.appendChild(el('b', '', how ? t(how) : actionTitle(step.action)));
  add('step-about', step.target);
  // Typing a line break is pressing Enter.
  add('recipe-says mono', step.action === 'type' ? step.says.replace(/\r\n?|\n/g, '\u21b5\n') : step.says);
  if (step.into != null) { text.append(' \u2192'); add(step.action === 'drag' ? 'step-about' : 'recipe-says mono', step.into); }
  if (take('press_enter', { true: 'Enter' })) text.append(' + ', el('kbd', '', 'Enter'));
  const clears = take('clear_first', { true: 'web.recipes.clear_first' });
  const rest = Object.entries(more).map(([name, value]) => value === 'true' ? name : name + ': ' + value);
  add('recipe-rest', (clears ? [t(clears)] : []).concat(rest).join(' \u00b7 '));
  li.append(mark, text);
  return li;
}
function recipeCard(r, old) {
  const li = el('li', 'recipe');
  const open = openRecipes.has(r.name);
  const id = 'recipe-' + recipeCards++;
  const labelled = (btn, key) => btn.setAttribute('aria-label', t(key) + ' \u00b7 ' + visible(r.name));
  const head = button('recipe-head', '', () => {
    if (openRecipes.has(r.name)) openRecipes.delete(r.name); else { openRecipes.add(r.name); readRecipes.add(r.name); }
    const now = openRecipes.has(r.name);
    head.setAttribute('aria-expanded', now ? 'true' : 'false');
    show(more, now);
  });
  head.setAttribute('aria-expanded', open ? 'true' : 'false');
  head.setAttribute('aria-controls', id);
  head.append(icon('i-chev', 'icon recipe-chev'), el('b', '', visible(r.name)), el('span', 'muted'));

  const run = el('form', 'recipe-run');
  li.inputs = r.values.map((name) => {
    const label = el('label', 'recipe-value');
    const input = el('input', 'input');
    input.type = 'text';
    input.required = true;
    input.autocomplete = 'off';
    // The steps may have changed under the hands of the person. What they typed stays.
    const typed = old && old.inputs.find((known) => known[0] === name);
    if (typed) input.value = typed[1].value;
    label.append(el('span', '', name), input);
    run.appendChild(label);
    return [name, input];
  });
  const start = el('button', 'btn btn--sm btn--primary');
  start.type = 'submit';
  start.append(icon('i-play', 'icon icon--fill'), el('span', '', t('web.recipes.run')));
  labelled(start, 'web.recipes.run');
  const drop = button('ibtn', null, () => confirmFirst(t('web.recipes.delete_title', { name: visible(r.name) }), t('web.recipes.delete_text'), t('web.recipes.delete'), () => deleteRecipe(r, drop)));
  labelled(drop, 'web.recipes.delete');
  drop.title = t('web.recipes.delete');
  drop.appendChild(icon('i-trash'));
  run.append(start, drop);
  run.addEventListener('submit', (e) => { e.preventDefault(); runRecipe(r, Object.fromEntries(li.inputs.map(([name, input]) => [name, input.value])), start); });

  const more = el('div', 'recipe-more');
  more.id = id;
  more.hidden = !open;
  const steps = el('ol', 'recipe-steps');
  steps.append(...r.steps.map((step) => recipeStep(step, r.values)));
  const file = el('details', 'approval-tech');
  file.append(el('summary', '', t('web.recipes.file')), el('pre', 'mono recipe-file', visible(r.text)));
  more.append(steps, file);

  const top = el('div', 'recipe-top');
  top.append(head, run);
  li.append(top, more);
  return li;
}
function renderRecipes() {
  if (view !== 'recipes' || !recipes) return;
  const list = $('recipeList');
  const at = Array.from(list.children).findIndex((row) => row.contains(document.activeElement));
  // While a value is typed in, the row stays as it is. Only its age goes on.
  syncList(list, recipes, (r) => r.name, (r) => r.text, recipeCard);
  for (const r of recipes) setText(list.rowsByKey.get(r.name).querySelector('.recipe-head .muted'), visible([r.target_window, stepsText(r.steps.length), r.background ? t('web.recipes.behind') : '', agoText(r.age_sec)].filter(Boolean).join(' · ')));
  show(list, recipes.length > 0);
  show($('recipesNone'), !recipes.length);
  // The card with the focus is gone. It goes on where that was, or to the view.
  if (at >= 0 && !list.contains(document.activeElement)) {
    const heads = list.querySelectorAll('.recipe-head');
    (heads[Math.min(at, heads.length - 1)] || $('main')).focus({ preventScroll: true });
  }
}
// The text goes along: what runs is what the person has read, or nothing.
async function runRecipe(r, values, btn) {
  if (await post('/api/local/recipes/run', { name: r.name, text: r.text, values: values }, btn)) { toast('web.recipes.started'); go('live'); } else loadRecipes(true);
}
async function deleteRecipe(r, btn) {
  if (await post('/api/local/recipes/delete', { name: r.name }, btn)) toast('web.recipes.deleted');
  loadRecipes();
}
