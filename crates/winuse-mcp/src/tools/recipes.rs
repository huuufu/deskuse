//! Steps that worked once and can be run again by name.
//!
//! The first time a model needs several turns to find out how a report is exported. It can keep
//! the steps then, with gaps for what is different every time ("{{month}}"), and later one
//! call runs all of them. They are carried out like any other batch: every step is checked
//! again and may ask the person.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::aim::arg_hwnd;
use super::batch::STEPS_MAX;
use super::*;

/// Longest name of a recipe.
const NAME_MAX_CHARS: usize = 60;
/// Most recipes that are listed.
const LISTED_MAX: usize = 100;

/// Steps under a name, as they are kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Recipe {
    pub name: String,
    /// The window all steps are about, unless a step says otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_window: Option<String>,
    pub steps: Vec<Value>,
}

/// The folder in which they are kept, one file each.
pub(super) struct Recipes {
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

    fn all(&self) -> Vec<Recipe> {
        let Ok(files) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut all: Vec<Recipe> = files
            .flatten()
            .map(|file| file.path())
            .filter(|path| path.extension().is_some_and(|e| e == "json"))
            .filter_map(|path| std::fs::read_to_string(path).ok())
            .filter_map(|text| serde_json::from_str(&text).ok())
            .take(LISTED_MAX)
            .collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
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
        // A window is moved to a place on the screen, which is the same tomorrow.
        let moves_window = action_name("deskuse", step) == "window_control";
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
    pub(super) fn recipes(&self) -> Recipes {
        Recipes::below(&self.cfg.data_dir_path())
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
        let steps = match &from {
            Some(name) => {
                let recipe = self.recipes().load(name)?;
                window = window.or(recipe.target_window);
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
            steps: vec![
                json!({"action": "click", "find": "Export"}),
                json!({"action": "type", "find": "Month", "text": "{{month}} {{ year }}", "clear_first": true}),
                json!({"action": "hotkey", "keys": ["ctrl", "{{key}}"]}),
            ],
        }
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
        ] {
            let why = ensure_repeatable(&[json!({"action": "wait"}), step]).unwrap_err();
            let why = why.to_string();
            assert!(why.contains("step 2") && why.contains(key), "{why}");
        }
    }
}
