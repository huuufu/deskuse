//! Steps that worked once and can be run again by name.
//!
//! The first time a model needs several turns to find out how a report is exported. It can keep
//! the steps then, with gaps for what is different every time ("{{month}}"), and later one
//! call runs all of them. They are carried out like any other batch: every step is checked
//! again and may ask the person.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::aim::arg_hwnd;
use super::batch::{check_steps, STEPS_MAX};
use super::*;

tokio::task_local! {
    /// The recipe that the person has read in the console and runs now. Its steps come from
    /// here: the file may be another one by the time they are needed.
    static READ_BY_THE_PERSON: Recipe;
}

/// Longest name of a recipe.
const NAME_MAX_CHARS: usize = 60;
/// Most recipes that are listed.
const LISTED_MAX: usize = 100;

/// Steps under a name, as they are kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Recipe {
    pub name: String,
    /// The window all steps are about, unless a step says otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_window: Option<String>,
    /// Whether they were carried out in the background, when the batch said so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<bool>,
    pub steps: Vec<Value>,
}

/// A recipe as the person has read it, with everything it needs to begin.
#[derive(Debug)]
pub(crate) struct ReadyRecipe {
    recipe: Recipe,
    call: Value,
}

/// The folder in which they are kept, one file each.
pub(crate) struct Recipes {
    dir: PathBuf,
}

impl Recipes {
    pub fn below(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("recipes"),
        }
    }

    /// The file for a name. Names that differ only in capitals and signs are the same recipe.
    fn file(&self, name: &str) -> WinUseResult<PathBuf> {
        let name = name.trim();
        let words: Vec<String> = name
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect();
        if words.is_empty() || name.chars().count() > NAME_MAX_CHARS {
            return Err(WinUseError::InvalidParams(format!(
                "a recipe needs a name of letters and digits, at most {NAME_MAX_CHARS} characters"
            )));
        }
        // The word in front keeps names like "con" from being a device.
        Ok(self.dir.join(format!("recipe-{}.json", words.join("-"))))
    }

    pub fn save(&self, recipe: &Recipe) -> WinUseResult<()> {
        let file = self.file(&recipe.name)?;
        let text = serde_json::to_string_pretty(recipe)
            .map_err(|e| WinUseError::Internal(e.to_string()))?;
        std::fs::create_dir_all(&self.dir)?;
        // Written next to it first: a recipe is there as a whole or not at all.
        let draft = file.with_extension("tmp");
        std::fs::write(&draft, text)?;
        std::fs::rename(&draft, &file)?;
        Ok(())
    }

    pub fn load(&self, name: &str) -> WinUseResult<Recipe> {
        if let Ok(read) = READ_BY_THE_PERSON.try_with(Recipe::clone) {
            return Ok(read);
        }
        let known = || {
            let all: Vec<String> = self.all().into_iter().map(|r| r.name).collect();
            match all.as_slice() {
                [] => "There is none yet; keep one with 'save_as'.".to_string(),
                all => format!("There are: {}.", all.join(", ")),
            }
        };
        let text = std::fs::read_to_string(self.file(name)?).map_err(|_| {
            WinUseError::InvalidParams(format!(
                "there is no recipe '{}'. {}",
                truncate(name, NAME_MAX_CHARS),
                known()
            ))
        })?;
        serde_json::from_str(&text).map_err(|e| {
            WinUseError::InvalidParams(format!("the recipe '{name}' cannot be read: {e}"))
        })
    }

    /// Every recipe with its file and the text in it, by name.
    fn files(&self) -> Vec<(PathBuf, String, Recipe)> {
        let Ok(files) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut all: Vec<(PathBuf, String, Recipe)> = files
            .flatten()
            .map(|file| file.path())
            .filter(|path| path.extension().is_some_and(|e| e == "json"))
            .filter_map(|path| {
                let text = std::fs::read_to_string(&path).ok()?;
                let recipe = serde_json::from_str(&text).ok()?;
                Some((path, text, recipe))
            })
            .take(LISTED_MAX)
            .collect();
        all.sort_by(|(_, _, a), (_, _, b)| a.name.cmp(&b.name));
        all
    }

    fn all(&self) -> Vec<Recipe> {
        self.files().into_iter().map(|(_, _, it)| it).collect()
    }

    /// What there is, for the model: the names, how many steps, and which values they need.
    pub fn list(&self) -> Vec<Value> {
        self.all()
            .iter()
            .map(|recipe| {
                let mut entry = json!({ "name": recipe.name, "steps": recipe.steps.len() });
                let gaps = gaps(&recipe.steps);
                if !gaps.is_empty() {
                    entry["values"] = json!(gaps);
                }
                entry
            })
            .collect()
    }
}

/// A recipe as the person reads it in the console.
#[derive(Debug, Serialize)]
pub(crate) struct Kept {
    name: String,
    target_window: Option<String>,
    /// What has to be filled in for a run.
    values: Vec<String>,
    steps: Vec<KeptStep>,
    /// Seconds since it was kept.
    age_sec: u64,
    /// The file, word by word: nothing in it is hidden from the person.
    text: String,
}

/// One step of it, like an action in the log.
#[derive(Debug, Serialize)]
struct KeptStep {
    action: String,
    target: String,
    /// What is typed, pressed or written.
    says: String,
}

impl KeptStep {
    fn of(step: &Value) -> Self {
        let step = &merge_unified_args(step);
        let action = action_name("deskuse", step);
        let says = match step.get("keys").and_then(Value::as_array) {
            Some(keys) => {
                let keys = keys.iter().filter_map(Value::as_str).map(str::to_string);
                let keys: Vec<String> = keys.collect();
                let chord = display_chord(&keys).filter(|_| gaps_in(&keys.concat()).is_empty());
                chord.unwrap_or_else(|| keys.join(" + "))
            }
            None => [
                "text",
                "value",
                "content",
                "input",
                "window_action",
                "until",
            ]
            .iter()
            .find_map(|key| text_arg(step, key))
            .unwrap_or_default()
            .to_string(),
        };
        Self {
            target: trace::action_target(&action, step).map_or_else(String::new, |(it, _)| it),
            says: truncate(&says, 300),
            action,
        }
    }
}

impl Recipes {
    /// All of them for the person, the newest first.
    pub fn kept(&self) -> Vec<Kept> {
        let mut all: Vec<Kept> = self
            .files()
            .into_iter()
            .filter_map(|(file, text, recipe)| self.read(&file, text, recipe))
            .collect();
        all.sort_by_key(|recipe| recipe.age_sec);
        all
    }

    /// None for a file that its own name does not lead to: nothing could run or delete it.
    fn read(&self, file: &Path, text: String, recipe: Recipe) -> Option<Kept> {
        let name_of = |path: &Path| Some(path.file_name()?.to_string_lossy().to_lowercase());
        if name_of(&self.file(&recipe.name).ok()?) != name_of(file) {
            return None;
        }
        let changed = std::fs::metadata(file).and_then(|about| about.modified());
        let age = changed.ok().and_then(|at| at.elapsed().ok());
        Some(Kept {
            values: gaps(&recipe.steps).into_iter().collect(),
            steps: recipe.steps.iter().map(KeptStep::of).collect(),
            age_sec: age.unwrap_or_default().as_secs(),
            text,
            name: recipe.name,
            target_window: recipe.target_window,
        })
    }

    /// False when there is none of this name.
    pub fn delete(&self, name: &str) -> bool {
        let file = self.file(name);
        file.is_ok_and(|file| std::fs::remove_file(file).is_ok())
    }
}

/// Go through every text in a value.
fn each_text(value: &Value, look: &mut impl FnMut(&str)) {
    match value {
        Value::String(text) => look(text),
        Value::Array(all) => all.iter().for_each(|v| each_text(v, look)),
        Value::Object(all) => all.values().for_each(|v| each_text(v, look)),
        _ => {}
    }
}

/// The names between `{{` and `}}` in a text, and where they are.
fn gaps_in(text: &str) -> Vec<(std::ops::Range<usize>, &str)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find("{{").map(|at| from + at) {
        let Some(end) = text[start..].find("}}").map(|at| start + at + 2) else {
            break;
        };
        let name = text[start + 2..end - 2].trim();
        let plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | ' ');
        if !name.is_empty() && name.len() <= 60 && name.chars().all(plain) {
            found.push((start..end, name));
            from = end;
        } else {
            from = start + 2;
        }
    }
    found
}

/// The names of everything that has to be filled in.
pub(super) fn gaps(steps: &[Value]) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for step in steps {
        each_text(step, &mut |text| {
            all.extend(gaps_in(text).into_iter().map(|(_, name)| name.to_string()));
        });
    }
    all
}

/// The steps with their gaps filled in. An error names the values that are missing.
pub(super) fn filled(steps: &[Value], values: Option<&Value>) -> WinUseResult<Vec<Value>> {
    let value_of = |name: &str| match values.and_then(|v| v.get(name)) {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Bool(b)) => Some(b.to_string()),
        _ => None,
    };
    let missing: Vec<String> = gaps(steps)
        .into_iter()
        .filter(|name| value_of(name).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(WinUseError::InvalidParams(format!(
            "'values' lacks: {}",
            missing.join(", ")
        )));
    }
    fn fill(value: &Value, value_of: &dyn Fn(&str) -> Option<String>) -> Value {
        match value {
            Value::String(text) => {
                let mut out = String::with_capacity(text.len());
                let mut from = 0;
                for (place, name) in gaps_in(text) {
                    out.push_str(&text[from..place.start]);
                    out.push_str(&value_of(name).unwrap_or_default());
                    from = place.end;
                }
                out.push_str(&text[from..]);
                Value::String(out)
            }
            Value::Array(all) => all.iter().map(|v| fill(v, value_of)).collect(),
            Value::Object(all) => {
                let filled = all.iter().map(|(k, v)| (k.clone(), fill(v, value_of)));
                Value::Object(filled.collect())
            }
            other => other.clone(),
        }
    }
    Ok(steps.iter().map(|step| fill(step, &value_of)).collect())
}

/// Steps that hold only for the picture they were made from cannot be repeated: the number of
/// a control, a place in a screenshot, the handle of a window.
fn ensure_repeatable(steps: &[Value]) -> WinUseResult<()> {
    const ONLY_NOW: [&str; 15] = [
        "element_id",
        "observation_id",
        "hwnd",
        "x",
        "y",
        "start_x",
        "start_y",
        "start_element_id",
        "end_x",
        "end_y",
        "end_element_id",
        "via",
        "region",
        "session_id",
        "tab_id",
    ];
    for (index, step) in steps.iter().enumerate() {
        // As it is carried out: the arguments may be inside of `params`.
        let step = &merge_unified_args(step);
        let action = action_name("deskuse", step);
        if action.starts_with("chrome_") {
            // Its elements have numbers of their own every time a page is read.
            return Err(WinUseError::InvalidParams(format!(
                "this cannot be kept as a recipe: step {} works in a page of Chrome, where 'ref' and 'tab_id' are only valid now",
                index + 1
            )));
        }
        // A window is moved to a place on the screen, which is the same tomorrow.
        let moves_window = action == "window_control";
        let key = ONLY_NOW.iter().find(|key| {
            step.get(**key).is_some_and(|v| !v.is_null())
                && !(moves_window && matches!(**key, "x" | "y"))
        });
        if let Some(key) = key {
            return Err(WinUseError::InvalidParams(format!(
                "this cannot be kept as a recipe: step {} uses '{key}', which is only valid now. Name the control with 'find' and the window with 'target_window'.",
                index + 1
            )));
        }
    }
    Ok(())
}

impl ToolRegistry {
    pub(crate) fn recipes(&self) -> Recipes {
        Recipes::below(&self.cfg.data_dir_path())
    }

    /// Get a recipe ready that the person has read as `text`. An agent on this PC can keep
    /// other steps under the same name at any time, and the AI can write to the file, so this
    /// is compared with what is there now. Whatever would keep it from beginning is said here,
    /// by a code: the person still has it in front of them.
    pub(crate) fn ready_recipe(
        &self,
        name: &str,
        text: &str,
        values: Value,
    ) -> Result<ReadyRecipe, &'static str> {
        let now = self.recipes().file(name).map(std::fs::read_to_string);
        if !matches!(now, Ok(Ok(now)) if now == text) {
            return Err("RECIPE_CHANGED");
        }
        let ready = || {
            let recipe: Recipe = serde_json::from_str(text)
                .map_err(|e| WinUseError::InvalidParams(e.to_string()))?;
            let steps = filled(&recipe.steps, Some(&values))?;
            check_steps(&json!({ "steps": steps }))?;
            Ok(recipe)
        };
        let recipe = ready().map_err(|why: WinUseError| why.code())?;
        let call = json!({ "action": "batch", "recipe": name, "values": values });
        Ok(ReadyRecipe { recipe, call })
    }

    /// Run it, like any batch of an AI.
    pub(crate) async fn run_recipe(&self, ready: ReadyRecipe) -> Value {
        let ReadyRecipe { recipe, call } = ready;
        let run = self.call("deskuse", call);
        READ_BY_THE_PERSON.scope(recipe, run).await
    }

    /// The arguments of a batch with the steps it is to run: those of a recipe, and with the
    /// gaps filled in. Also what to keep when all of them have worked.
    pub(super) fn batch_to_run(&self, args: &Value) -> WinUseResult<(Value, Option<Recipe>)> {
        let mut args = args.clone();
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let (from, save_as) = (text("recipe"), text("save_as"));
        let values = args.get("values").filter(|v| v.is_object()).cloned();
        if from.is_none() && save_as.is_none() && values.is_none() {
            return Ok((args, None));
        }
        let mut window = text("target_window");
        let mut background = args.get("background").and_then(Value::as_bool);
        let steps = match &from {
            Some(name) => {
                let recipe = self.recipes().load(name)?;
                window = window.or(recipe.target_window);
                background = background.or(recipe.background);
                recipe.steps
            }
            None => args
                .get("steps")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        };
        let keep = match save_as {
            Some(name) => {
                // Everything that would keep it from being kept is said before a step runs.
                self.recipes().file(&name)?;
                if steps.is_empty() || steps.len() > STEPS_MAX {
                    return Err(WinUseError::InvalidParams(format!(
                        "'save_as' needs one to {STEPS_MAX} 'steps'"
                    )));
                }
                ensure_repeatable(&steps)?;
                if window.is_none() && arg_hwnd(&args).is_some() {
                    return Err(WinUseError::InvalidParams(
                        "this cannot be kept as a recipe: 'hwnd' is only valid now. Name the window with 'target_window'."
                            .into(),
                    ));
                }
                let plain = json!(steps).to_string();
                if self.policy.redact_text(&plain) != plain {
                    return Err(WinUseError::InvalidParams(
                        "this cannot be kept as a recipe: a step contains what looks like a secret or personal data. Use a gap like {{name}} and pass it in 'values'."
                            .into(),
                    ));
                }
                Some(Recipe {
                    name,
                    target_window: window.clone(),
                    background,
                    steps: steps.clone(),
                })
            }
            None => None,
        };
        let run = filled(&steps, values.as_ref())?;
        if let Some(map) = args.as_object_mut() {
            map.insert("steps".into(), json!(run));
            if let Some(window) = window {
                map.insert("target_window".into(), json!(window));
            }
            if let Some(background) = background {
                map.insert("background".into(), json!(background));
            }
        }
        Ok((args, keep))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> Recipes {
        let dir = std::env::temp_dir().join(format!("deskuse-{name}-{}", uuid::Uuid::new_v4()));
        Recipes::below(&dir)
    }

    fn export() -> Recipe {
        Recipe {
            name: "Export report".into(),
            target_window: Some("Ledger".into()),
            background: None,
            steps: vec![
                json!({"action": "click", "find": "Export"}),
                json!({"action": "type", "find": "Month", "text": "{{month}} {{ year }}", "clear_first": true}),
                json!({"action": "hotkey", "keys": ["ctrl", "{{key}}"]}),
            ],
        }
    }

    #[test]
    fn the_person_reads_what_is_kept_and_can_delete_it() {
        let recipes = folder("recipes-kept");
        recipes.save(&export()).unwrap();
        let kept = json!(recipes.kept());
        let recipe = &kept[0];
        assert_eq!(recipe["name"], "Export report");
        assert_eq!(recipe["values"], json!(["key", "month", "year"]));
        assert_eq!(
            recipe["steps"],
            json!([
                {"action": "click", "target": "Export", "says": ""},
                {"action": "type", "target": "Month", "says": "{{month}} {{ year }}"},
                {"action": "hotkey", "target": "", "says": "ctrl + {{key}}"},
            ])
        );
        let copy = json!({"action": "hotkey", "keys": ["control", "c"], "target_window": "Ledger"});
        assert_eq!(
            json!(KeptStep::of(&copy)),
            json!({"action": "hotkey", "target": "Ledger", "says": "Ctrl + C"})
        );
        assert!(recipe["text"].as_str().unwrap().contains("clear_first"));
        assert!(recipe["age_sec"].as_u64().unwrap() < 60);
        assert!(!recipes.delete("Another one") && !recipes.delete("../secret"));
        assert!(recipes.delete("export REPORT"));
        assert!(recipes.kept().is_empty() && !recipes.delete("Export report"));
        std::fs::remove_dir_all(recipes.dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_recipe_is_kept_and_found_again_by_its_name() {
        let recipes = folder("keep");
        assert!(recipes.list().is_empty());
        let missing = recipes.load("export report").unwrap_err().to_string();
        assert!(missing.contains("There is none yet"), "{missing}");
        recipes.save(&export()).unwrap();
        assert_eq!(recipes.load(" EXPORT  report! ").unwrap(), export());
        let listed = recipes.list();
        assert_eq!(
            listed,
            [json!({"name": "Export report", "steps": 3, "values": ["key", "month", "year"]})]
        );
        let other = recipes.load("print").unwrap_err().to_string();
        assert!(other.contains("There are: Export report."), "{other}");
        // Saved again under the same name, it replaces the old one.
        let mut shorter = export();
        shorter.steps.truncate(1);
        recipes.save(&shorter).unwrap();
        assert_eq!(recipes.list().len(), 1);
        assert_eq!(recipes.load("export report").unwrap().steps.len(), 1);
        // A name in any language, but never a path or a device.
        let inside = |name: &str| recipes.file(name).unwrap();
        assert_eq!(inside(r"..\..\x").parent(), Some(recipes.dir.as_path()));
        assert!(inside("con").ends_with("recipe-con.json"));
        assert!(inside("\u{5bfc}\u{51fa} 1").ends_with("recipe-\u{5bfc}\u{51fa}-1.json"));
        for bad in ["", " ../ ", &"x".repeat(61)] {
            assert!(recipes.file(bad).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(recipes.dir.parent().unwrap()).unwrap();
    }

    /// Steps that had worked behind the person's window took their mouse and keyboard the next
    /// time.
    #[test]
    fn steps_run_where_they_ran_when_they_were_kept() {
        let dir = std::env::temp_dir().join(format!("deskuse-behind-{}", uuid::Uuid::new_v4()));
        let (reg, _rt) = super::super::tests::make_registry_with(AppConfig {
            data_dir: dir.display().to_string(),
            ..Default::default()
        });
        let runs = |args: Value| {
            let (run, keep) = reg.batch_to_run(&args).unwrap();
            if let Some(recipe) = keep {
                reg.recipes().save(&recipe).unwrap();
            }
            run.get("background").cloned()
        };
        let steps = json!([{"action": "click", "find": "Export"}]);
        let kept = |name: &str| json!({"save_as": name, "steps": steps});
        let mut quiet = kept("behind");
        quiet["background"] = json!(true);
        assert_eq!(runs(quiet), Some(json!(true)));
        assert_eq!(runs(json!({"recipe": "behind"})), Some(json!(true)));
        // Unless the call wants it otherwise this time.
        let here = json!({"recipe": "behind", "background": false});
        assert_eq!(runs(here), Some(json!(false)));
        // What the batch had left open stays open, also in a recipe from an older version.
        assert_eq!(runs(kept("open")), None);
        assert_eq!(runs(json!({"recipe": "open"})), None);
        assert!(!json!(reg.recipes().load("open").unwrap())
            .to_string()
            .contains("background"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gaps_are_filled_in_and_missing_values_are_named() {
        let values = json!({"month": "March", "year": 2026, "key": "s", "more": "is ignored"});
        let steps = filled(&export().steps, Some(&values)).unwrap();
        assert_eq!(steps[1]["text"], "March 2026");
        assert_eq!(steps[1]["clear_first"], true);
        assert_eq!(steps[2]["keys"], json!(["ctrl", "s"]));
        let why = filled(&export().steps, Some(&json!({"month": "May"}))).unwrap_err();
        assert!(why.to_string().contains("lacks: key, year"), "{why}");
        // Braces that are no gap stay as they are, and a value is not looked through again.
        let odd = [json!({"text": "{{}} {{a;b}} {{ {{x}} }}"})];
        let done = filled(&odd, Some(&json!({"x": "{{y}}"}))).unwrap();
        assert_eq!(done[0]["text"], "{{}} {{a;b}} {{ {{y}} }}");
    }

    #[test]
    fn only_what_holds_tomorrow_can_be_kept() {
        ensure_repeatable(&export().steps).unwrap();
        let moved =
            json!({"action": "window_control", "window_action": "move_resize", "x": 0, "y": 0});
        ensure_repeatable(&[moved]).unwrap();
        for (step, key) in [
            (json!({"action": "click", "element_id": 4}), "'element_id'"),
            (json!({"action": "click", "x": 4, "y": 5}), "'x'"),
            (json!({"action": "observe", "hwnd": 77}), "'hwnd'"),
            (
                json!({"action": "click", "params": {"element_id": 4}}),
                "'element_id'",
            ),
            (json!({"action": "chrome_click", "ref": "e4"}), "'ref'"),
        ] {
            let why = ensure_repeatable(&[json!({"action": "wait"}), step]).unwrap_err();
            let why = why.to_string();
            assert!(why.contains("step 2") && why.contains(key), "{why}");
        }
    }
}
