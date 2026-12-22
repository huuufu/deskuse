//! Names of keys. People and models call one key by several names, "Return" and "enter",
//! "super" and "win". Whatever compares keys or shows them starts from one name for each.

/// The name that everything else uses, in lower case. One that is not known stays as it is.
pub fn key_name(name: &str) -> String {
    let name = name.trim().to_ascii_lowercase();
    let usual = match name.as_str() {
        "control" | "lctrl" | "rctrl" => "ctrl",
        "menu" | "lalt" | "ralt" => "alt",
        "super" | "meta" | "cmd" | "command" | "lwin" | "rwin" => "win",
        "lshift" | "rshift" => "shift",
        "return" => "enter",
        "escape" => "esc",
        "bs" => "backspace",
        "del" => "delete",
        "ins" => "insert",
        "pgup" | "page_up" => "pageup",
        "pgdn" | "page_down" => "pagedown",
        "break" => "pause",
        "prtsc" => "printscreen",
        "context" => "apps",
        _ => return name,
    };
    usual.to_string()
}

/// One name for a chord, whatever its keys are called and in whatever order they go down:
/// `["shift", "Control", "escape"]` is `ctrl+shift+esc`.
pub fn chord_name<K: AsRef<str>>(keys: impl IntoIterator<Item = K>) -> String {
    const MODIFIERS: [&str; 4] = ["ctrl", "alt", "shift", "win"];
    let mut names: Vec<String> = keys.into_iter().map(|key| key_name(key.as_ref())).collect();
    let place = |name: &String| {
        let modifier = MODIFIERS.iter().position(|m| m == name);
        modifier.unwrap_or(MODIFIERS.len())
    };
    names.sort_by_key(place);
    // The left and the right one do what one of them does.
    names.dedup();
    names.join("+")
}

/// A key chord as people write it ("Ctrl + Shift + T"), or `None` when showing it could give
/// away what is typed: a single character without Ctrl, Alt or Win is text, not a shortcut.
pub fn display_chord(keys: &[String]) -> Option<String> {
    let mut parts: Vec<String> = Vec::with_capacity(keys.len());
    let mut has_command_modifier = false;
    let mut has_plain_character = false;
    for key in keys {
        let name = key_name(key);
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            continue;
        };
        has_command_modifier |= matches!(name.as_str(), "ctrl" | "alt" | "win");
        has_plain_character |= chars.as_str().is_empty();
        parts.push(match name.as_str() {
            "pageup" => "PgUp".to_string(),
            "pagedown" => "PgDn".to_string(),
            _ => first.to_uppercase().chain(chars).collect(),
        });
    }
    if parts.is_empty() || (has_plain_character && !has_command_modifier) {
        return None;
    }
    Some(parts.join(" + "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(keys: &[&str]) -> Option<String> {
        display_chord(&keys.iter().map(|k| k.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn a_chord_is_shown_only_when_it_is_a_shortcut_and_not_text() {
        assert_eq!(chord(&["ctrl", "f"]).as_deref(), Some("Ctrl + F"));
        assert_eq!(
            chord(&["control", "SHIFT", "t"]).as_deref(),
            Some("Ctrl + Shift + T")
        );
        assert_eq!(chord(&["win", "r"]).as_deref(), Some("Win + R"));
        assert_eq!(chord(&["enter"]).as_deref(), Some("Enter"));
        assert_eq!(chord(&["f12"]).as_deref(), Some("F12"));
        assert_eq!(chord(&["page_down"]).as_deref(), Some("PgDn"));
        // One character could be a letter of a password that is typed key by key.
        assert_eq!(chord(&["a"]), None);
        assert_eq!(chord(&["shift", "a"]), None);
        assert_eq!(chord(&["\u{65e5}"]), None);
        assert_eq!(chord(&[]), None);
        assert_eq!(chord(&["  "]), None);
    }

    #[test]
    fn a_chord_has_one_name_whatever_its_keys_are_called() {
        for (keys, name) in [
            (&["ctrl", "shift", "esc"][..], "ctrl+shift+esc"),
            (&["Shift", "Control", "Escape"], "ctrl+shift+esc"),
            (&["super", "R"], "win+r"),
            (&["Return"], "enter"),
            (&["lctrl", "rctrl", "return"], "ctrl+enter"),
            (&["del", "rshift"], "shift+delete"),
            (&["ctrl", "+"], "ctrl++"),
            // Keys that are not modifiers go down one after the other.
            (&["b", "a"], "b+a"),
        ] {
            assert_eq!(chord_name(keys), name);
        }
        assert_eq!(chord_name("ctrl+shift+escape".split('+')), "ctrl+shift+esc");
        assert_eq!(chord_name([""; 0]), "");
    }
}
