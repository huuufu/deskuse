//! The question of Windows itself whether the AI may do something, for a person who does not
//! have the console open.
//!
//! It says what is going to happen, who wants it and how long there is time. "Deny" is the
//! answer to Enter, to Esc, to closing the window and to no answer at all, and the question
//! goes away when it was answered somewhere else or nobody waits for the answer any more.

use winuse_common::{ApprovalDecisionKind, ApprovalTicket, Locale};

/// What the person is asked.
pub struct ApprovalQuestion<'a> {
    pub locale: Locale,
    pub ticket: &'a ApprovalTicket,
    /// The server has a console, which shows the whole text and can allow similar actions.
    pub console: bool,
}

impl ApprovalQuestion<'_> {
    /// What is going to happen and where, why DeskUse asks, and why the model wants it. A
    /// dialog grows with its text and cannot scroll: a long command would push the buttons off
    /// the screen. It gets the beginning and the end, and a note about the rest. What is not to
    /// be seen in a text has been made visible in the ticket.
    fn content(&self) -> String {
        let (locale, ticket) = (self.locale, self.ticket);
        let note = if self.console {
            "dialog.approval_cut"
        } else {
            "dialog.approval_cut_here"
        };
        let cut = |hidden: usize| locale.tf(note, &[("count", &hidden)]);
        let mut parts = vec![dialog_text(ticket.said.resolve(locale), 900, 600, 250, cut)];
        if !ticket.quote.is_empty() {
            parts.push(dialog_text(&ticket.quote, 900, 600, 250, cut));
        }
        let (title, program) = (&ticket.target_window_title, &ticket.target_process);
        if !title.trim().is_empty() {
            let title = dialog_text(title, 120, 90, 20, |_| "\u{2026}".into());
            let place = [("title", &title as _), ("program", program as _)];
            parts.push(locale.tf("dialog.approval_window", &place));
        }
        let why = ticket.why.resolve(locale);
        if !why.is_empty() {
            parts.push(why.to_string());
        }
        let reason = dialog_text(&ticket.reason, 400, 300, 60, cut);
        if !reason.trim().is_empty() {
            let reason = reason.trim();
            parts.push(locale.tf("dialog.approval_reason", &[("reason", &reason)]));
        }
        parts.join("\n\n")
    }

    /// What stands behind "Details".
    fn details(&self) -> String {
        let rule = [("risk_rule", &self.ticket.risk_rule as _)];
        let mut text = self.locale.tf("dialog.approval_rule", &rule);
        if self.console {
            text.push('\n');
            text.push_str(self.locale.t("dialog.approval_similar"));
        }
        text
    }
}

/// What the answer of the native approval dialog counts as. A Yes that arrives while a click
/// or key press may be the server's own (`RuntimeState::own_input_just_sent`) is not taken
/// as a person's approval: it counts as a denial, like every other doubtful answer. A No is
/// always a No.
pub fn native_dialog_answer(
    answer: ApprovalDecisionKind,
    own_input_just_sent: bool,
) -> ApprovalDecisionKind {
    use ApprovalDecisionKind as Kind;
    match answer {
        Kind::ApproveOnce | Kind::ApproveSession if own_input_just_sent => {
            tracing::warn!(
                "The approval dialog was answered with Yes while or right after this server sent mouse or keyboard input, with no physical input in between; the answer is treated as No."
            );
            Kind::Deny
        }
        other => other,
    }
}

/// Text for one field of the dialog: line breaks become a visible mark (the field is one
/// paragraph), and a text of more than `max` characters keeps its first `head` and its last
/// `tail` characters around the note that `cut_note` returns for the number of characters left
/// out.
fn dialog_text(
    text: &str,
    max: usize,
    head: usize,
    tail: usize,
    cut_note: impl Fn(usize) -> String,
) -> String {
    let flat = text
        .replace("\r\n", "\n")
        .replace(['\n', '\r'], " \u{21b5} ")
        .replace('\t', " ");
    let total = flat.chars().count();
    if total <= max {
        return flat;
    }
    let first: String = flat.chars().take(head).collect();
    let last: String = flat.chars().skip(total - tail).collect();
    format!("{first} {} {last}", cut_note(total - head - tail))
}

/// The time that is left, as `0:48`.
fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Ask the person and wait for the answer. `still_open` tells whether anybody waits for it.
#[cfg(windows)]
pub fn show_native_approval_dialog(
    question: &ApprovalQuestion<'_>,
    still_open: &dyn Fn() -> bool,
) -> ApprovalDecisionKind {
    windows_dialog::ask(question, still_open)
        .unwrap_or_else(|| windows_dialog::ask_in_a_message_box(question))
}

#[cfg(not(windows))]
pub fn show_native_approval_dialog(
    _question: &ApprovalQuestion<'_>,
    _still_open: &dyn Fn() -> bool,
) -> ApprovalDecisionKind {
    ApprovalDecisionKind::Deny
}

#[cfg(windows)]
mod windows_dialog {
    use std::time::{Duration, Instant};

    use windows::core::{s, w, HRESULT, PCWSTR};
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, S_OK, WPARAM};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::Controls::{
        PBST_PAUSED, TASKDIALOGCONFIG, TASKDIALOG_BUTTON, TASKDIALOG_NOTIFICATIONS, TDE_FOOTER,
        TDF_ALLOW_DIALOG_CANCELLATION, TDF_CALLBACK_TIMER, TDF_EXPAND_FOOTER_AREA,
        TDF_SHOW_PROGRESS_BAR, TDF_USE_COMMAND_LINKS, TDF_USE_HICON_MAIN, TDM_CLICK_BUTTON,
        TDM_SET_ELEMENT_TEXT, TDM_SET_PROGRESS_BAR_POS, TDM_SET_PROGRESS_BAR_RANGE,
        TDM_SET_PROGRESS_BAR_STATE, TDN_CREATED, TDN_TIMER,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        LoadIconW, LoadImageW, MessageBoxW, SendMessageW, SetForegroundWindow, SetWindowPos, HICON,
        HWND_TOPMOST, ICON_BIG, ICON_SMALL, IDI_WARNING, IDYES, IMAGE_ICON, LR_SHARED,
        MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL, MB_YESNO, SWP_NOMOVE,
        SWP_NOSIZE, WM_SETICON,
    };
    use winuse_common::ApprovalDecisionKind;

    use super::{clock, ApprovalQuestion};

    const ALLOW: i32 = 100;
    const DENY: i32 = 101;

    type TaskDialog = unsafe extern "system" fn(
        *const TASKDIALOGCONFIG,
        *mut i32,
        *mut i32,
        *mut BOOL,
    ) -> HRESULT;

    /// A NUL would end the text for Windows, and hide what follows.
    fn wide(text: &str) -> Vec<u16> {
        let text = text.replace('\0', "\u{2400}");
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// The task dialog of Windows. It exists only for programs whose manifest asks for the
    /// current look of dialogs, so it is looked up instead of linked: other programs that use
    /// this crate, tests above all, would not start.
    fn task_dialog() -> Option<TaskDialog> {
        // SAFETY: the library stays loaded, and the function has this signature.
        unsafe {
            let library = LoadLibraryW(w!("comctl32.dll")).ok()?;
            let found = GetProcAddress(library, s!("TaskDialogIndirect"))?;
            Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                TaskDialog,
            >(found))
        }
    }

    /// The icon of this program in the size that is asked for, else the warning sign.
    fn icon(size: i32) -> HICON {
        // SAFETY: icons that are shared need no care.
        unsafe {
            GetModuleHandleW(None)
                .and_then(|module| {
                    // The resource compiler numbers the icon of the program 1.
                    let first = PCWSTR(std::ptr::without_provenance(1));
                    LoadImageW(module, first, IMAGE_ICON, size, size, LR_SHARED)
                })
                .map(|handle| HICON(handle.0))
                .or_else(|_| LoadIconW(None, IDI_WARNING))
                .unwrap_or_default()
        }
    }

    /// What the callback needs while the dialog is open.
    struct Open<'a> {
        question: &'a ApprovalQuestion<'a>,
        still_open: &'a dyn Fn() -> bool,
        until: Instant,
        /// The seconds that the text shows now.
        shown: u64,
    }

    impl Open<'_> {
        fn left(&self) -> u64 {
            let left = self.until.saturating_duration_since(Instant::now());
            left.as_millis().div_ceil(1_000) as u64
        }

        fn footer(&self, seconds: u64) -> String {
            let time = clock(seconds);
            let text = "dialog.approval_time";
            self.question.locale.tf(text, &[("time", &time)])
        }
    }

    pub(super) fn ask(
        question: &ApprovalQuestion<'_>,
        still_open: &dyn Fn() -> bool,
    ) -> Option<ApprovalDecisionKind> {
        let show = task_dialog()?;
        let t = |key: &'static str| question.locale.t(key);
        let seconds = question.ticket.timeout_sec;
        let mut open = Open {
            question,
            still_open,
            until: Instant::now() + Duration::from_secs(seconds),
            shown: seconds,
        };
        let (title, main) = (
            wide(t("title.approval_dialog")),
            wide(t("dialog.approval_question")),
        );
        let (content, details) = (wide(&question.content()), wide(&question.details()));
        let (more, less) = (
            wide(t("dialog.approval_more")),
            wide(t("dialog.approval_less")),
        );
        let footer = wide(&open.footer(seconds));
        let (allow, deny) = (
            wide(t("dialog.approval_allow")),
            wide(t("dialog.approval_deny")),
        );
        let buttons = [(ALLOW, &allow), (DENY, &deny)].map(|(id, text)| TASKDIALOG_BUTTON {
            nButtonID: id,
            pszButtonText: PCWSTR(text.as_ptr()),
        });
        let mut config = TASKDIALOGCONFIG {
            cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION
                | TDF_USE_COMMAND_LINKS
                | TDF_USE_HICON_MAIN
                | TDF_SHOW_PROGRESS_BAR
                | TDF_CALLBACK_TIMER
                | TDF_EXPAND_FOOTER_AREA,
            pszWindowTitle: PCWSTR(title.as_ptr()),
            pszMainInstruction: PCWSTR(main.as_ptr()),
            pszContent: PCWSTR(content.as_ptr()),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: DENY,
            pszExpandedInformation: PCWSTR(details.as_ptr()),
            pszExpandedControlText: PCWSTR(less.as_ptr()),
            pszCollapsedControlText: PCWSTR(more.as_ptr()),
            pszFooter: PCWSTR(footer.as_ptr()),
            pfCallback: Some(answer_the_dialog),
            lpCallbackData: (&raw mut open).cast::<()>() as isize,
            cxWidth: 260,
            ..Default::default()
        };
        config.Anonymous1.hMainIcon = icon(32);
        let mut pressed = DENY;
        // SAFETY: every text, the buttons and `open` live until the dialog is closed, which
        // ends the call. The callback gets `open` back and nobody else uses it meanwhile.
        let shown = unsafe {
            show(
                &config,
                &mut pressed,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if shown.is_err() {
            tracing::warn!("The approval dialog could not be shown ({shown}); using a message box");
            return None;
        }
        // Only this one button allows anything.
        Some(if pressed == ALLOW {
            ApprovalDecisionKind::ApproveOnce
        } else {
            ApprovalDecisionKind::Deny
        })
    }

    unsafe extern "system" fn answer_the_dialog(
        dialog: HWND,
        what: TASKDIALOG_NOTIFICATIONS,
        _: WPARAM,
        _: LPARAM,
        open: isize,
    ) -> HRESULT {
        // SAFETY: what `ask` has passed along, and only from inside of its call.
        let open = &mut *(open as *mut Open<'_>);
        let tell = |message: i32, wparam: usize, lparam: isize| {
            SendMessageW(dialog, message as u32, WPARAM(wparam), LPARAM(lparam));
        };
        match what {
            TDN_CREATED => {
                for (which, size) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
                    let icon = icon(size).0 as isize;
                    SendMessageW(dialog, WM_SETICON, WPARAM(which as usize), LPARAM(icon));
                }
                let seconds = open.question.ticket.timeout_sec.clamp(1, 60_000) as isize;
                tell(TDM_SET_PROGRESS_BAR_RANGE.0, 0, seconds << 16);
                tell(TDM_SET_PROGRESS_BAR_POS.0, seconds as usize, 0);
                // Amber, like everything here that waits for the person.
                tell(TDM_SET_PROGRESS_BAR_STATE.0, PBST_PAUSED as usize, 0);
                let _ = SetWindowPos(dialog, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                let _ = SetForegroundWindow(dialog);
                let _ = MessageBeep(MB_ICONWARNING);
            }
            TDN_TIMER => {
                let left = open.left();
                if left == 0 || !(open.still_open)() {
                    // Answered in the console, taken back by the client, or out of time.
                    tell(TDM_CLICK_BUTTON.0, DENY as usize, 0);
                } else if left != open.shown {
                    open.shown = left;
                    let footer = wide(&open.footer(left));
                    let text = footer.as_ptr() as isize;
                    tell(TDM_SET_ELEMENT_TEXT.0, TDE_FOOTER.0 as usize, text);
                    tell(TDM_SET_PROGRESS_BAR_POS.0, left as usize, 0);
                }
            }
            _ => {}
        }
        S_OK
    }

    /// The same question where there is no task dialog.
    pub(super) fn ask_in_a_message_box(question: &ApprovalQuestion<'_>) -> ApprovalDecisionKind {
        let locale = question.locale;
        let body = [
            locale.t("dialog.approval_question"),
            &question.content(),
            locale.t("dialog.approval_yes_no"),
        ]
        .join("\n\n");
        let (title, body) = (
            wide(question.locale.t("title.approval_dialog")),
            wide(&body),
        );
        // SAFETY: both texts end with a zero and live until the box is closed.
        let answer = unsafe {
            MessageBoxW(
                HWND::default(),
                PCWSTR(body.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_YESNO | MB_ICONWARNING | MB_SYSTEMMODAL | MB_SETFOREGROUND | MB_DEFBUTTON2,
            )
        };
        // Only an explicit Yes allows; No, Esc, closing the box, or an error all deny.
        if answer == IDYES {
            ApprovalDecisionKind::ApproveOnce
        } else {
            ApprovalDecisionKind::Deny
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_that_is_left_is_a_clock() {
        for (seconds, shown) in [(0, "0:00"), (9, "0:09"), (60, "1:00"), (605, "10:05")] {
            assert_eq!(clock(seconds), shown);
        }
    }

    /// Security review S-01: a Yes on the approval dialog that may be the server's own key
    /// press or click is a denial; a No is never turned into anything else.
    #[test]
    fn a_yes_that_may_be_the_servers_own_input_is_a_denial() {
        use winuse_common::ApprovalDecisionKind as Kind;
        assert_eq!(
            native_dialog_answer(Kind::ApproveOnce, false),
            Kind::ApproveOnce
        );
        assert_eq!(native_dialog_answer(Kind::ApproveOnce, true), Kind::Deny);
        assert_eq!(native_dialog_answer(Kind::ApproveSession, true), Kind::Deny);
        assert_eq!(native_dialog_answer(Kind::Deny, false), Kind::Deny);
        assert_eq!(native_dialog_answer(Kind::Deny, true), Kind::Deny);
        assert_eq!(native_dialog_answer(Kind::Timeout, true), Kind::Timeout);
    }

    /// What, where, why DeskUse asks and why the model wants it, each only when it is known.
    #[test]
    fn the_dialog_says_what_and_where_and_why() {
        let mut ticket = ApprovalTicket {
            ticket_id: "t".into(),
            created_at: winuse_common::UtcTimestamp::now(),
            tool_name: "desktop_click".into(),
            summary: "click left x1 on 'Delete'".into(),
            said: winuse_common::LocalizedText::render(|_| "Click Delete".into()),
            quote: String::new(),
            reason: " The person asked me to. ".into(),
            risk_rule: "high_risk_element_click".into(),
            why: winuse_common::LocalizedText::render(|_| "It says delete.".into()),
            target_process: "explorer.exe".into(),
            target_window_title: "Downloads".into(),
            folder: None,
            grant_scope_key: None,
            timeout_sec: 60,
            preview_image_b64: None,
        };
        let ask = |ticket: &ApprovalTicket, console| {
            let question = ApprovalQuestion {
                locale: Locale::EN,
                ticket,
                console,
            };
            (question.content(), question.details())
        };
        let (content, details) = ask(&ticket, true);
        let parts: Vec<&str> = content.split("\n\n").collect();
        assert_eq!(parts[0], "Click Delete");
        assert!(parts[1].contains("Downloads") && parts[1].contains("explorer.exe"));
        assert_eq!(parts[2], "It says delete.");
        assert!(parts[3].ends_with("The person asked me to."), "{content}");
        assert!(details.contains("high_risk_element_click") && details.contains("console"));

        // A command has no window, and an app that started the server no console.
        ticket.said = winuse_common::LocalizedText::render(|_| "x".repeat(2_000));
        (ticket.why, ticket.reason) = Default::default();
        ticket.target_window_title.clear();
        let (content, details) = ask(&ticket, false);
        assert!(
            !content.contains("\n\n") && !content.contains("console"),
            "{content}"
        );
        assert!(content.contains("1150 characters"), "{content}");
        assert!(!details.contains("console"), "{details}");
    }

    /// Security review S-04: the dialog (like the console) showed the first 90 characters of
    /// a shell command. It now gets the whole text when that fits a message box, and the
    /// beginning and the end otherwise.
    #[test]
    fn dialog_text_keeps_both_ends_of_a_long_command_and_flattens_line_breaks() {
        let note = |hidden: usize| format!("[{hidden} not shown]");
        assert_eq!(dialog_text("Get-Date", 900, 600, 250, note), "Get-Date");
        assert_eq!(
            dialog_text("a\r\nb\nc\rd\te", 900, 600, 250, note),
            "a \u{21b5} b \u{21b5} c \u{21b5} d e"
        );
        let padding = "Write-Output 'nothing to see here'; ".repeat(40);
        let command = format!("{padding}Remove-Item -Recurse -Force D:\\Backups");
        let shown = dialog_text(&command, 900, 600, 250, note);
        assert!(shown.starts_with("Write-Output 'nothing to see here';"));
        assert!(
            shown.ends_with("Remove-Item -Recurse -Force D:\\Backups"),
            "{shown}"
        );
        let total = command.chars().count();
        assert!(
            shown.contains(&format!("[{} not shown]", total - 850)),
            "{shown}"
        );
        assert!(shown.chars().count() < 900);
        // Counted in characters, not bytes.
        let wide = "\u{65e5}".repeat(1000);
        let shown = dialog_text(&wide, 900, 600, 250, note);
        assert!(shown.contains("[150 not shown]"));
        // Every locale has the note, with its placeholder.
        for loc in Locale::all() {
            for key in ["dialog.approval_cut", "dialog.approval_cut_here"] {
                let text = loc.tf(key, &[("count", &123)]);
                assert!(
                    text.contains("123") && !text.contains("{count}"),
                    "{loc}: {text}"
                );
            }
        }
    }
}
