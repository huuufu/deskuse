//! What a request for approval says to the person: the action as a sentence, and why DeskUse
//! asks, in every language of the program. The console and the dialog of Windows show the same.

use std::fmt::Display;
use std::sync::OnceLock;

use regex::{Captures, Regex};
use winuse_common::{ApprovalTicket, Locale, LocalizedText};

/// Text that the person reads before they answer, with everything in it that is not to be seen
/// on the screen made visible. The AI chooses these texts, or a web page, or whoever named a
/// file: a NUL ends a text for Windows, and marks for the writing direction show a name the
/// other way round.
pub(crate) fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            // A shell takes a lone one for a line break, too.
            '\r' if letters.peek() == Some(&'\n') => {}
            '\r' => out.push('\n'),
            '\n' | '\t' => out.push(c),
            // Pictures of these characters follow each other in the same order.
            '\0'..='\x1f' => out.extend(char::from_u32(0x2400 + c as u32)),
            '\x7f' => out.push('\u{2421}'),
            '\u{80}'..='\u{9f}'
            | '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e007f}' => out.push_str(&format!("<U+{:04X}>", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

/// The action as a sentence, and what it is about word by word, if that is a command, a script
/// or a list of files. The line for the log, `summary`, is made of a few forms; a name or an
/// address in it is taken over whole. A form that is not known stays as it is, so nothing is
/// ever hidden or guessed.
pub(crate) fn action_in_words(ticket: &ApprovalTicket) -> (LocalizedText, String) {
    let say = |form: &Form, parts: &Captures, locale| (form.say)(&Words { locale, ticket }, parts);
    let known = forms().iter().find_map(|form| {
        let parts = form.pattern.captures(&ticket.summary)?;
        // It may have no words for what it has found.
        say(form, &parts, Locale::EN)?;
        Some((form, parts))
    });
    let Some((form, parts)) = known else {
        let as_it_is = LocalizedText::render(|_| ticket.summary.clone());
        return (as_it_is, String::new());
    };
    let said = LocalizedText::render(|locale| say(form, &parts, locale).unwrap_or_default());
    let quote = form.quotes.and_then(|n| parts.get(n));
    (said, quote.map_or("", |q| q.as_str()).to_string())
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
        "client_config_write" => "ask.why.client",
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

    /// `one` when there is only one of them, else `many` with the number.
    fn count(&self, n: &str, one: &'static str, many: &'static str) -> Option<String> {
        self.say(if n == "1" { one } else { many }, &[("n", &n)])
    }

    fn quoted(&self, name: &str) -> String {
        self.locale.tf("ask.named", &[("name", &name)])
    }

    fn point(&self, x: &str, y: &str) -> Option<String> {
        self.say("ask.point", &[("x", &x), ("y", &y)])
    }

    /// `ctrl+f4` as `Ctrl + F4`.
    fn keys(&self, keys: &str) -> String {
        let capital = |key: &str| {
            let mut letters = key.trim().chars();
            let first = letters.next().map(char::to_uppercase);
            first.into_iter().flatten().chain(letters).collect()
        };
        let keys: Vec<String> = keys.split('+').map(capital).collect();
        keys.join(" + ")
    }

    /// Where a command runs, with the name that people know the shell by.
    fn run(&self) -> Option<String> {
        let shell = match self.ticket.target_process.as_str() {
            "powershell.exe" => "PowerShell",
            "pwsh.exe" => "PowerShell 7",
            "cmd.exe" => "cmd",
            _ => return None,
        };
        let folder = self.ticket.folder.as_ref()?;
        self.say("ask.run", &[("shell", &shell), ("folder", folder)])
    }
}

type Say = fn(&Words, &Captures) -> Option<String>;

/// One form of a summary.
struct Form {
    pattern: Regex,
    /// The group with the command, the script or the files.
    quotes: Option<usize>,
    say: Say,
}

fn forms() -> &'static [Form] {
    static FORMS: OnceLock<Vec<Form>> = OnceLock::new();
    FORMS.get_or_init(|| {
        let mut forms: Vec<Form> = Vec::new();
        let mut add = |pattern: &str, quotes: Option<usize>, say: Say| {
            // What is quoted can have several lines.
            let pattern = Regex::new(&format!("(?s){pattern}")).expect("a valid pattern");
            forms.push(Form {
                pattern,
                quotes,
                say,
            });
        };
        add(
            r"^click (\w+ x\d+)(?: with (\S+))?(?: on '(.*?)'(?: \(was '(.*)'\))?)?(?: at \((-?\d+), (-?\d+)\))?(?: in the frame '(.*)')?(?: in Chrome)?$",
            None,
            |w, m| {
                let key = match &m[1] {
                    "left x1" => "ask.click",
                    "left x2" => "ask.click_double",
                    "left x3" => "ask.click_triple",
                    "right x1" => "ask.click_right",
                    "middle x1" => "ask.click_middle",
                    _ => return None,
                };
                let what = match (m.get(3), m.get(5), m.get(6)) {
                    (Some(name), ..) => w.quoted(name.as_str()),
                    (None, Some(x), Some(y)) => w.point(x.as_str(), y.as_str())?,
                    _ => match m.get(7).map(|address| address.as_str()) {
                        Some("") => w.say("ask.frame_unknown", &[])?,
                        Some(address) => w.say("ask.frame", &[("address", &address)])?,
                        None => w.say("ask.nameless", &[])?,
                    },
                };
                let what = match m.get(4) {
                    Some(old) => {
                        let old = w.quoted(old.as_str());
                        w.say("ask.was", &[("what", &what), ("old", &old)])?
                    }
                    None => what,
                };
                let said = w.say(key, &[("what", &what)])?;
                match m.get(2) {
                    Some(keys) => {
                        let keys = w.keys(keys.as_str());
                        w.say("ask.held", &[("said", &said), ("keys", &keys)])
                    }
                    None => Some(said),
                }
            },
        );
        add(r"^click-to-focus \((-?\d+), (-?\d+)\)", None, |w, m| {
            w.say("ask.click", &[("what", &w.point(&m[1], &m[2])?)])
        });
        add(r"^tick '(.+)' in Chrome$", None, |w, m| {
            w.say("ask.tick", &[("what", &w.quoted(&m[1]))])
        });
        add(
            r"^type (\d+) chars \(enter=(\w+)\)(?: into '(.*?)')?(?: in the frame '.*')?(?: in Chrome)?$",
            None,
            |w, m| {
                let mut said = w.count(&m[1], "ask.type_one", "ask.type")?;
                if let Some(field) = m.get(3) {
                    let what = w.quoted(field.as_str());
                    said = w.say("ask.into", &[("said", &said), ("what", &what)])?;
                }
                match m.get(2).map(|enter| enter.as_str()) {
                    Some("true") => w.say("ask.then_enter", &[("said", &said)]),
                    _ => Some(said),
                }
            },
        );
        add(
            r"^(?:hotkey|press) (.+?)(?: x(\d+))?(?: on '(.*)')?(?: in the frame '.*')?(?: in Chrome)?$",
            None,
            |w, m| {
                let keys = w.keys(&m[1]);
                let said = match m.get(3) {
                    Some(name) => {
                        let what = w.quoted(name.as_str());
                        w.say("ask.press_on", &[("keys", &keys), ("what", &what)])?
                    }
                    None => w.say("ask.press", &[("keys", &keys)])?,
                };
                match m.get(2).map(|n| n.as_str()) {
                    None | Some("1") => Some(said),
                    Some(n) => w.say("ask.times", &[("said", &said), ("n", &n)]),
                }
            },
        );
        add(
            r"^drag \((-?\d+),(-?\d+)\) -> \((-?\d+),(-?\d+)\)$",
            None,
            |w, m| {
                let (a, b) = (
                    format!("{}, {}", &m[1], &m[2]),
                    format!("{}, {}", &m[3], &m[4]),
                );
                w.say("ask.drag", &[("a", &a), ("b", &b)])
            },
        );
        add(r"^close hwnd=", None, |w, _| {
            let title = w.ticket.target_window_title.trim();
            let name = match title {
                "" => &w.ticket.target_process,
                title => title,
            };
            w.say("ask.close", &[("what", &w.quoted(name))])
        });
        add(r"^launch '([^']*)'$", None, |w, m| {
            w.say("ask.launch", &[("what", &&m[1])])
        });
        add(r"^launch (.+)$", None, |w, m| {
            w.say("ask.launch", &[("what", &&m[1])])
        });
        add(r"^cwd: (.+)$", None, |w, m| {
            w.say("ask.folder", &[("what", &&m[1])])
        });
        add(r"^write (?:xlsx|docx) '(.+)'$", None, |w, m| {
            w.say("ask.write", &[("what", &&m[1])])
        });
        add(
            r"^edit (\d+) places in '([^\r\n]+)':\n(.*)$",
            Some(3),
            |w, m| w.say("ask.edit_places", &[("n", &&m[1]), ("what", &&m[2])]),
        );
        // No file has a line break in its name.
        add(
            r"^(write|append to|edit) '([^\r\n]+)':\n(.*)$",
            Some(3),
            |w, m| {
                let key = match &m[1] {
                    "write" => "ask.write",
                    "edit" => "ask.edit",
                    _ => "ask.append",
                };
                w.say(key, &[("what", &&m[2])])
            },
        );
        add(
            r"^(?:open|navigate Chrome to) '(.+?)'(?: in Chrome)?$",
            None,
            |w, m| w.say("ask.open", &[("what", &&m[1])]),
        );
        add(
            r"^switch isolation mode from '(.*)' to '(.*)'$",
            None,
            |w, m| w.say("ask.mode", &[("a", &&m[1]), ("b", &&m[2])]),
        );
        add(
            r"^run JavaScript in (.*?):\n(.*)$",
            Some(2),
            |w, m| w.say("ask.js", &[("site", &&m[1])]),
        );
        add(
            r"^upload (\d+) file\(s\) to (.*?):\n(.*)$",
            Some(3),
            |w, m| {
                let key = match &m[1] {
                    "1" => "ask.upload_one",
                    _ => "ask.upload",
                };
                w.say(key, &[("n", &&m[1]), ("site", &&m[2])])
            },
        );
        add(r#"^answer OK to "(.*)" in Chrome$"#, None, |w, m| {
            w.say("ask.dialog", &[("what", &w.quoted(&m[1]))])
        });
        add(
            r"^set (?:a form field|the field '(.+)') in Chrome$",
            None,
            |w, m| match m.get(1) {
                Some(name) => {
                    let what = w.quoted(name.as_str());
                    w.say("ask.field_named", &[("what", &what)])
                }
                None => w.say("ask.field", &[]),
            },
        );
        add(
            r"^stdin\([^)]*\) of '([^']*)': (.*)$",
            Some(2),
            |w, m| w.say("ask.stdin", &[("what", &w.quoted(&m[1]))]),
        );
        add(r"^run: (.*)$", Some(1), |w, _| w.run());
        forms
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
            quote: String::new(),
            reason: String::new(),
            risk_rule: String::new(),
            why: LocalizedText::default(),
            target_process: "notepad.exe".into(),
            target_window_title: "Notes".into(),
            folder: None,
            grant_scope_key: None,
            timeout_sec: 60,
            preview_image_b64: None,
        }
    }

    #[test]
    fn a_request_is_a_sentence_in_every_language() {
        for (summary, english) in [
            ("click left x1 on 'Delete' at (640, 380)", "Click “Delete”"),
            (
                "click left x2 at (640, -38)",
                "Double-click the point 640, -38",
            ),
            ("click right x1 on 'a 'b' c'", "Right-click “a 'b' c”"),
            ("click left x3 on 'C:\\>'", "Triple-click “C:\\>”"),
            (
                "click middle x1 on 'a'",
                "Click “a” with the middle mouse button",
            ),
            (
                "click left x1 with ctrl+shift on 'Delete' at (6, 8)",
                "Click “Delete” with Ctrl + Shift held",
            ),
            (
                "click left x1 on 'Continue and pay 499 EUR' (was 'Continue') at (6, 8)",
                "Click “Continue and pay 499 EUR” (it was “Continue” when the AI looked)",
            ),
            (
                "click-to-focus (5, 6) before typing",
                "Click the point 5, 6",
            ),
            ("type 12 chars (enter=false)", "Type 12 characters"),
            ("type 1 chars (enter=false)", "Type one character"),
            (
                "type 3 chars (enter=true)",
                "Type 3 characters, then press Enter",
            ),
            (
                "type 3 chars (enter=true) into 'Send a message'",
                "Type 3 characters into “Send a message”, then press Enter",
            ),
            ("hotkey alt+f4", "Press Alt + F4"),
            ("hotkey alt+f4 x50", "Press Alt + F4, 50 times"),
            (
                "hotkey enter on 'Delete account'",
                "Press Enter on “Delete account”",
            ),
            (
                "hotkey space x2 on 'I agree'",
                "Press Space on “I agree”, 2 times",
            ),
            ("drag (1,2) -> (-3,4)", "Drag from 1, 2 to -3, 4"),
            ("close hwnd=77", "Close the window “Notes”"),
            ("launch 'C:\\a.exe'", "Start C:\\a.exe"),
            ("launch 'cmd' /c dir", "Start 'cmd' /c dir"),
            ("cwd: D:\\x", "Run a command in the folder D:\\x"),
            ("write xlsx 'D:\\a.xlsx'", "Write the file D:\\a.xlsx"),
            (
                "navigate Chrome to 'https://a.b'",
                "Open https://a.b in Chrome",
            ),
            (
                "switch isolation mode from 'host' to 'hyperv'",
                "Change the desktop mode from host to hyperv",
            ),
            ("click left x1 on 'Pay' in Chrome", "Click “Pay”"),
            (
                "click left x2 with ctrl on 'Pay' in Chrome",
                "Double-click “Pay” with Ctrl held",
            ),
            (
                "click right x1 in Chrome",
                "Right-click something without a name",
            ),
            (
                "click left x1 in the frame 'https://pay.example/card' in Chrome",
                "Click something in an embedded page (https://pay.example/card)",
            ),
            (
                "click left x1 in the frame '' in Chrome",
                "Click something in an embedded page whose address is not known",
            ),
            (
                "type 5 chars (enter=false) into 'Search' in Chrome",
                "Type 5 characters into “Search”",
            ),
            (
                "type 5 chars (enter=true) in Chrome",
                "Type 5 characters, then press Enter",
            ),
            (
                "press enter x3 on 'Delete account' in Chrome",
                "Press Enter on “Delete account”, 3 times",
            ),
            ("press ctrl+a in Chrome", "Press Ctrl + A"),
            ("set the field 'Amount' in Chrome", "Fill in “Amount”"),
            ("open 'https://a.b' in Chrome", "Open https://a.b in Chrome"),
            ("tick 'I agree' in Chrome", "Tick “I agree”"),
            (
                "set a form field in Chrome",
                "Fill in a field of a web page",
            ),
            ("answer OK to \"Leave?\" in Chrome", "Answer OK to “Leave?”"),
        ] {
            let (said, quote) = action_in_words(&asked("a tool", summary));
            assert_eq!(said.english(), Some(english), "{summary}");
            assert_eq!(quote, "", "{summary}");
            for locale in Locale::all().filter(|l| *l != Locale::EN) {
                let other = said.get(locale).unwrap_or_default();
                assert_ne!(other, english, "{locale} {summary}");
                assert!(!other.contains('{'), "{other}");
            }
        }
    }

    /// The person who approves a command sees all of it, and where it runs. It said "Remove-Item
    /// * -Recurse" and nothing about the folder.
    #[test]
    fn a_command_is_shown_whole_and_with_its_folder() {
        let long = "Remove-Item 'a b'\nrun: x; # ".to_string() + &"y".repeat(5_000);
        let mut run = asked("shell_start", &format!("run: {long}"));
        run.folder = Some(r"C:\Users\me\Documents".into());
        for (program, shell) in [
            ("powershell.exe", "PowerShell"),
            ("pwsh.exe", "PowerShell 7"),
            ("cmd.exe", "cmd"),
        ] {
            run.target_process = program.into();
            let (said, quote) = action_in_words(&run);
            let english = format!(r"Run a {shell} command in C:\Users\me\Documents");
            assert_eq!(said.english(), Some(english.as_str()));
            assert_eq!(quote, long);
        }
        for (summary, english, quoted) in [
            (
                format!("stdin(sh_1) of 'python': {long}"),
                "Send input to the running command “python”",
                long.as_str(),
            ),
            (
                "run JavaScript in a.b:\nalert(1)\n// x".into(),
                "Run JavaScript in a.b",
                "alert(1)\n// x",
            ),
            (
                "upload 2 file(s) to a.b:\na.txt\nb.txt".into(),
                "Upload 2 files to a.b",
                "a.txt\nb.txt",
            ),
            (
                "upload 1 file(s) to a.b:\na.txt".into(),
                "Upload a file to a.b",
                "a.txt",
            ),
            (
                "write 'D:\\it's\\mcp.json':\n{\n':\n}".into(),
                "Write the file D:\\it's\\mcp.json",
                "{\n':\n}",
            ),
            (
                "append to 'D:\\x\\config.toml':\n[a]".into(),
                "Add to the file D:\\x\\config.toml",
                "[a]",
            ),
            (
                "edit 3 places in 'D:\\x\\mcp.json':\n- a\n+ b".into(),
                "Change 3 places in the file D:\\x\\mcp.json",
                "- a\n+ b",
            ),
            (
                "edit 'D:\\x\\mcp.json':\n- a\n+ b".into(),
                "Change the file D:\\x\\mcp.json",
                "- a\n+ b",
            ),
        ] {
            let (said, quote) = action_in_words(&asked("a tool", &summary));
            assert_eq!((said.english(), &*quote), (Some(english), quoted));
        }
    }

    #[test]
    fn what_is_not_known_stays_as_it_is() {
        for summary in [
            "click middle x2 on 'a'",
            "something new: a",
            // Without a shell and a folder it is not a command.
            "run: x",
        ] {
            let (said, quote) = action_in_words(&asked("later", summary));
            assert_eq!(quote, "");
            for locale in Locale::all() {
                assert_eq!(said.get(locale), Some(summary), "{locale}");
            }
        }
    }

    /// `Write-Output ok # <NUL><line break>Remove-Item ...` was asked about as
    /// `Write-Output ok #`: Windows takes a NUL for the end of the text.
    #[test]
    fn nothing_in_a_question_is_invisible() {
        assert_eq!(visible("dir # \0\r\ndel x"), "dir # ␀\ndel x");
        assert_eq!(visible("a\rb\tc\x1b[2K\x7f\u{85}"), "a\nb\tc␛[2K␡<U+0085>");
        assert_eq!(visible("invoice\u{202e}fdp.exe"), "invoice<U+202E>fdp.exe");
        assert_eq!(visible("Re\u{200b}move\u{feff}"), "Re<U+200B>move<U+FEFF>");
        assert_eq!(visible("x\u{e0041}"), "x<U+E0041>");
        // Ordinary text of every language, and what emoji are made of.
        let plain = "日本語 한국어 “ça” \u{1f468}\u{200d}\u{1f469} می\u{200c}شود";
        assert_eq!(visible(plain), plain);
    }
}
