//! What a request for approval says to the person: the action as a sentence, and why DeskUse
//! asks, in every language of the program. The console and the dialog of Windows show the same.

use std::fmt::Display;
use std::sync::OnceLock;

use regex::{Captures, Regex};
use winuse_common::{ApprovalTicket, Locale, LocalizedText};

/// The action as a sentence. The line for the log, `summary`, is made of a few forms; what it
/// quotes (a name, an address, a command) is taken over whole. A form that is not known stays
/// as it is, so nothing is ever hidden or guessed.
pub(crate) fn action_in_words(ticket: &ApprovalTicket) -> LocalizedText {
    let known = forms()
        .iter()
        .find_map(|(form, say)| form.captures(&ticket.summary).map(|parts| (say, parts)));
    LocalizedText::render(|locale| {
        let words = Words { locale, ticket };
        let said = known.as_ref().and_then(|(say, parts)| say(&words, parts));
        said.unwrap_or_else(|| ticket.summary.clone())
    })
}

/// Why DeskUse asks, by the name of the rule that made it ask. Empty for a rule that has no
/// words of its own.
pub fn rule_in_words(rule: &str) -> LocalizedText {
    let key = match rule {
        "high_risk_process_click" | "high_risk_process_type" => "ask.why.process",
        "high_risk_element_click" | "high_risk_element_key" => "ask.why.element",
        "messaging_send_enter" | "messaging_send_hotkey" => "ask.why.send",
        "high_risk_hotkey" => "ask.why.hotkey",
        "window_close" => "ask.why.close",
        "isolation_mode_switch" => "ask.why.mode",
        "loopback_url_launch" | "loopback_url_navigate" => "ask.why.loopback",
        "script_interpreter_launch" | "whitelisted_app_risky_args" => "ask.why.script",
        "non_whitelisted_app_launch" => "ask.why.app",
        "shell_input_control" => "ask.why.input",
        "high_risk_shell_command" => "ask.why.shell",
        "activation_key_unverified" | "chrome_frame_unresolved" => "ask.why.blind",
        "chrome_upload" => "ask.why.upload",
        "chrome_javascript" => "ask.why.js",
        _ => return LocalizedText::default(),
    };
    LocalizedText::key(key)
}

struct Words<'a> {
    locale: Locale,
    ticket: &'a ApprovalTicket,
}

impl Words<'_> {
    fn say(&self, key: &'static str, args: &[(&str, &dyn Display)]) -> Option<String> {
        Some(self.locale.tf(key, args))
    }

    fn quoted(&self, name: &str) -> String {
        self.locale.tf("ask.named", &[("name", &name)])
    }

    /// `ctrl+f4` as `Ctrl + F4`.
    fn press(&self, keys: &str) -> Option<String> {
        let capital = |key: &str| {
            let mut letters = key.trim().chars();
            let first = letters.next().map(char::to_uppercase);
            first.into_iter().flatten().chain(letters).collect()
        };
        let keys: Vec<String> = keys.split('+').map(capital).collect();
        self.say("ask.press", &[("keys", &keys.join(" + "))])
    }
}

type Say = fn(&Words, &Captures) -> Option<String>;

/// The forms of a summary, with what makes a sentence of each.
fn forms() -> &'static [(Regex, Say)] {
    static FORMS: OnceLock<Vec<(Regex, Say)>> = OnceLock::new();
    FORMS.get_or_init(|| {
        let forms: Vec<(&str, Say)> = vec![
            (
                r"^click (\w+ x\d+)(?: on '(.*)')?(?: at \((-?\d+), (-?\d+)\))?$",
                |w, m| {
                    let key = match &m[1] {
                        "left x1" => "ask.click",
                        "left x2" => "ask.click_double",
                        "right x1" => "ask.click_right",
                        _ => return None,
                    };
                    let what = match (m.get(2), m.get(3), m.get(4)) {
                        (Some(name), ..) => w.quoted(name.as_str()),
                        (None, Some(x), Some(y)) => {
                            w.say("ask.point", &[("x", &x.as_str()), ("y", &y.as_str())])?
                        }
                        _ => return None,
                    };
                    w.say(key, &[("what", &what)])
                },
            ),
            (r"^click-to-focus \((-?\d+), (-?\d+)\)", |w, m| {
                let what = w.say("ask.point", &[("x", &&m[1]), ("y", &&m[2])])?;
                w.say("ask.click", &[("what", &what)])
            }),
            (r"^click '(.+)' in Chrome$", |w, m| {
                w.say("ask.click", &[("what", &w.quoted(&m[1]))])
            }),
            (r"^tick '(.+)' in Chrome$", |w, m| {
                w.say("ask.tick", &[("what", &w.quoted(&m[1]))])
            }),
            (
                r"^type (\d+) char(?:s \(enter=(\w+)\)|acters in Chrome)$",
                |w, m| {
                    let enter = m.get(2).is_some_and(|enter| enter.as_str() == "true");
                    let key = if enter { "ask.type_enter" } else { "ask.type" };
                    w.say(key, &[("n", &&m[1])])
                },
            ),
            (r"^(?:hotkey|press) (.+?)(?: in Chrome)?$", |w, m| {
                w.press(&m[1])
            }),
            (
                r"^drag \((-?\d+),(-?\d+)\) -> \((-?\d+),(-?\d+)\)$",
                |w, m| {
                    let (a, b) = (
                        format!("{}, {}", &m[1], &m[2]),
                        format!("{}, {}", &m[3], &m[4]),
                    );
                    w.say("ask.drag", &[("a", &a), ("b", &b)])
                },
            ),
            (r"^close hwnd=", |w, _| {
                let title = w.ticket.target_window_title.trim();
                let name = if title.is_empty() {
                    &w.ticket.target_process
                } else {
                    title
                };
                w.say("ask.close", &[("what", &w.quoted(name))])
            }),
            (r"^launch '([^']*)'$", |w, m| {
                w.say("ask.launch", &[("what", &&m[1])])
            }),
            (r"^launch (.+)$", |w, m| {
                w.say("ask.launch", &[("what", &&m[1])])
            }),
            (r"^cwd: (.+)$", |w, m| {
                w.say("ask.folder", &[("what", &&m[1])])
            }),
            (
                r"^(?:open|navigate Chrome to) '(.+?)'(?: in Chrome)?$",
                |w, m| w.say("ask.open", &[("what", &&m[1])]),
            ),
            (r"^switch isolation mode from '(.*)' to '(.*)'$", |w, m| {
                w.say("ask.mode", &[("a", &&m[1]), ("b", &&m[2])])
            }),
            (r"^run JavaScript in (.*?):\n(.*)$", |w, m| {
                let first = w.say("ask.js", &[("site", &&m[1])])?;
                Some(format!("{first}\n{}", &m[2]))
            }),
            (r"^upload (\d+) file\(s\) to (.*?):\n(.*)$", |w, m| {
                let first = w.say("ask.upload", &[("n", &&m[1]), ("site", &&m[2])])?;
                Some(format!("{first}\n{}", &m[3]))
            }),
            (r#"^answer OK to "(.*)" in Chrome$"#, |w, m| {
                w.say("ask.dialog", &[("what", &w.quoted(&m[1]))])
            }),
            (r"^set a form field in Chrome$", |w, _| {
                w.say("ask.field", &[])
            }),
            // A command stands alone, without the word the log puts before it.
            (r"^stdin\([^)]*\): (.*)$", |_, m| Some(m[1].to_string())),
            (r"^run: (.*)$", |w, m| {
                (w.ticket.tool_name == "shell_start").then(|| m[1].to_string())
            }),
        ];
        forms
            .into_iter()
            .map(|(form, say)| {
                // What is quoted can have several lines.
                let form = Regex::new(&format!("(?s){form}")).expect("a valid pattern");
                (form, say)
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use winuse_common::UtcTimestamp;

    fn asked(tool: &str, summary: &str) -> ApprovalTicket {
        ApprovalTicket {
            ticket_id: "t".into(),
            created_at: UtcTimestamp::now(),
            tool_name: tool.into(),
            summary: summary.into(),
            said: LocalizedText::default(),
            reason: String::new(),
            risk_rule: String::new(),
            why: LocalizedText::default(),
            target_process: "notepad.exe".into(),
            target_window_title: "Notes".into(),
            grant_scope_key: None,
            timeout_sec: 60,
            preview_image_b64: None,
        }
    }

    #[test]
    fn a_request_is_a_sentence_in_every_language() {
        let click = "desktop_click";
        for (tool, summary, english) in [
            (
                click,
                "click left x1 on 'Delete' at (640, 380)",
                "Click \u{201c}Delete\u{201d}",
            ),
            (
                click,
                "click left x2 at (640, -38)",
                "Double-click the point 640, -38",
            ),
            (
                click,
                "click right x1 on 'a 'b' c'",
                "Right-click \u{201c}a 'b' c\u{201d}",
            ),
            (
                "desktop_type",
                "click-to-focus (5, 6) before typing",
                "Click the point 5, 6",
            ),
            (
                "desktop_type",
                "type 12 chars (enter=false)",
                "Type 12 characters",
            ),
            (
                "desktop_type",
                "type 3 chars (enter=true)",
                "Type 3 characters and press Enter",
            ),
            ("desktop_hotkey", "hotkey alt+f4", "Press Alt + F4"),
            (
                "desktop_drag",
                "drag (1,2) -> (-3,4)",
                "Drag from 1, 2 to -3, 4",
            ),
            (
                "desktop_window_control",
                "close hwnd=77",
                "Close the window \u{201c}Notes\u{201d}",
            ),
            (
                "desktop_launch_app",
                "launch 'C:\\a.exe'",
                "Start C:\\a.exe",
            ),
            (
                "desktop_launch_app",
                "launch 'cmd' /c dir",
                "Start 'cmd' /c dir",
            ),
            (
                "shell_start",
                "cwd: D:\\x",
                "Run a command in the folder D:\\x",
            ),
            (
                "browser_navigate",
                "navigate Chrome to 'https://a.b'",
                "Open https://a.b in Chrome",
            ),
            (
                "desktop_switch_mode",
                "switch isolation mode from 'host' to 'hyperv'",
                "Change the desktop mode from host to hyperv",
            ),
            (
                "chrome_click",
                "click 'Pay' in Chrome",
                "Click \u{201c}Pay\u{201d}",
            ),
            (
                "chrome_type",
                "type 5 characters in Chrome",
                "Type 5 characters",
            ),
            ("chrome_type", "press Enter in Chrome", "Press Enter"),
            ("chrome_key", "press ctrl+a in Chrome", "Press Ctrl + A"),
            (
                "chrome_open",
                "open 'https://a.b' in Chrome",
                "Open https://a.b in Chrome",
            ),
            (
                "chrome_form_input",
                "tick 'I agree' in Chrome",
                "Tick \u{201c}I agree\u{201d}",
            ),
            (
                "chrome_form_input",
                "set a form field in Chrome",
                "Fill in a field of a web page",
            ),
            (
                "chrome_upload",
                "upload 2 file(s) to a.b:\na.txt\nb.txt",
                "Upload 2 files to a.b:\na.txt\nb.txt",
            ),
            (
                "chrome_javascript",
                "run JavaScript in a.b:\nalert(1)\n// x",
                "Run JavaScript in a.b:\nalert(1)\n// x",
            ),
            (
                "chrome_dialog",
                "answer OK to \"Leave?\" in Chrome",
                "Answer OK to \u{201c}Leave?\u{201d}",
            ),
        ] {
            let said = action_in_words(&asked(tool, summary));
            assert_eq!(said.english(), Some(english), "{summary}");
            for locale in Locale::all().filter(|l| *l != Locale::EN) {
                assert_ne!(said.get(locale), Some(english), "{locale} {summary}");
            }
        }
    }

    /// The person who approves a command sees all of it, and nothing else.
    #[test]
    fn a_command_is_shown_whole_and_what_is_not_known_as_it_is() {
        let command = "Remove-Item 'a b'\nrun: x; # ".to_string() + &"y".repeat(5_000);
        for (tool, summary, shown) in [
            ("shell_start", format!("run: {command}"), command.as_str()),
            ("shell_input", format!("stdin(sh_1): {command}"), &command),
            // Only the shell has a command there.
            ("fs_write", "run: x".into(), "run: x"),
            (
                "desktop_click",
                "click middle x1 on 'a'".into(),
                "click middle x1 on 'a'",
            ),
            ("later", "something new: a".into(), "something new: a"),
        ] {
            let said = action_in_words(&asked(tool, &summary));
            for locale in Locale::all() {
                assert_eq!(said.get(locale), Some(shown), "{locale} {summary}");
            }
        }
    }
}
