// ---------------------------------------------------------------- recipes: steps that the AI has kept
let recipes = null;
const openRecipes = new Set();

async function loadRecipes() {
  try {
    const d = await getJson('/api/local/recipes');
    recipes = (d && d.recipes) || [];
  } catch (_) {}
  renderRecipes();
}
// A gap in a text, "{{month}}", is what the person fills in.
function withGaps(node, text) {
  for (const part of String(text).split(/(\{\{[^{}]+\}\})/)) {
    const gap = /^\{\{(.+)\}\}$/.exec(part);
    node.append(gap ? el('span', 'gap', gap[1].trim()) : visible(part));
  }
  return node;
}
function recipeStep(step) {
  const li = el('li');
  const mark = el('span', 'kind-ico');
  mark.appendChild(icon(actionInfo(step.action).icon));
  const text = el('span', 'recipe-words');
  text.appendChild(el('b', '', actionTitle(step.action)));
  if (step.target) text.append(' ', withGaps(el('span', 'step-about'), step.target));
  if (step.says) text.append(' ', withGaps(el('span', 'recipe-says mono'), step.says));
  li.append(mark, text);
  return li;
}
function recipeCard(r, old) {
  const li = el('li', 'recipe');
  const open = openRecipes.has(r.name);
  const id = 'recipe-' + recipes.indexOf(r);
  const head = button('recipe-head', '', () => {
    if (openRecipes.has(r.name)) openRecipes.delete(r.name); else openRecipes.add(r.name);
    const now = openRecipes.has(r.name);
    head.setAttribute('aria-expanded', now ? 'true' : 'false');
    show(more, now);
  });
  head.setAttribute('aria-expanded', open ? 'true' : 'false');
  head.setAttribute('aria-controls', id);
  const about = [r.target_window, t('web.recipes.steps', { n: numberText(r.steps.length) }), agoText(r.age_sec)].filter(Boolean).join(' · ');
  head.append(icon('i-chev', 'icon recipe-chev'), el('b', '', visible(r.name)), el('span', 'muted', visible(about)));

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
  const drop = button('ibtn', null, () => confirmFirst(t('web.recipes.delete_title', { name: visible(r.name) }), t('web.recipes.delete_text'), t('web.recipes.delete'), () => deleteRecipe(r, drop)));
  drop.setAttribute('aria-label', t('web.recipes.delete'));
  drop.title = t('web.recipes.delete');
  drop.appendChild(icon('i-trash'));
  run.append(start, drop);
  run.addEventListener('submit', (e) => { e.preventDefault(); runRecipe(r, Object.fromEntries(li.inputs.map(([name, input]) => [name, input.value])), start); });

  const more = el('div', 'recipe-more');
  more.id = id;
  more.hidden = !open;
  const steps = el('ol', 'recipe-steps');
  steps.append(...r.steps.map(recipeStep));
  const file = el('details', 'approval-tech');
  file.append(el('summary', '', t('web.recipes.file')), el('pre', 'mono recipe-file', visible(r.text)));
  more.append(steps, file);

  const top = el('div', 'recipe-top');
  top.append(head, run);
  li.append(top, more);
  return li;
}
function renderRecipes(force) {
  if (view !== 'recipes' || !recipes) return;
  // While a value is typed in, the row stays as it is.
  syncList($('recipeList'), recipes, (r) => r.name, (r) => r.text + (force ? Math.random() : ''), recipeCard);
  show($('recipeList'), recipes.length > 0);
  show($('recipesNone'), !recipes.length);
}
// The text goes along: what runs is what the person has read, or nothing.
async function runRecipe(r, values, btn) {
  if (await post('/api/local/recipes/run', { name: r.name, text: r.text, values: values }, btn)) { toast('web.recipes.started'); go('live'); } else loadRecipes();
}
async function deleteRecipe(r, btn) {
  if (await post('/api/local/recipes/delete', { name: r.name }, btn)) toast('web.recipes.deleted');
  loadRecipes();
}
