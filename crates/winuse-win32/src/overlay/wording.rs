//! The words of the overlay, in the language of the interface.

use winuse_common::{LiveAction, Locale};

use super::scene::{Activity, LabelText, Mode, StatusView};

/// The line in the status pill.
pub(crate) fn status(locale: Locale, view: &StatusView) -> String {
    match view.mode {
        Mode::Working => activity(locale, &view.activity),
        Mode::Approval => locale.t("overlay.status.approval").to_string(),
        Mode::HandedOver if matches!(view.activity, Activity::Notice { .. }) => {
            activity(locale, &view.activity)
        }
        Mode::Paused | Mode::HandedOver => locale.t("overlay.status.paused").to_string(),
        Mode::Stopped => locale.t("overlay.status.stopped").to_string(),
    }
}

fn activity(locale: Locale, activity: &Activity) -> String {
    let (action, name) = match activity {
        Activity::Thinking => return locale.t("overlay.status.thinking").to_string(),
        Activity::Resumed => return locale.t("overlay.status.resumed").to_string(),
        Activity::Pointing => return locale.t("overlay.status.point").to_string(),
        // Whose words these are is always said: nobody may take them for DeskUse's own.
        Activity::Notice { text, .. } => {
            return locale.tf("overlay.status.notice", &[("text", text)])
        }
        Activity::Doing {
            action,
            name,
            behind: true,
        } => {
            let what = doing(locale, *action, name.as_deref());
            return locale.tf("overlay.status.behind", &[("what", &what)]);
        }
        Activity::Doing { action, name, .. } => (*action, name.as_deref()),
    };
    doing(locale, action, name)
}

fn doing(locale: Locale, action: LiveAction, name: Option<&str>) -> String {
    let named = |with: &'static str, without: &'static str| match name {
        Some(name) => locale.tf(with, &[("name", &name)]),
        None => locale.t(without).to_string(),
    };
    match action {
        LiveAction::Look => locale.t("overlay.status.look").to_string(),
        LiveAction::Click => named("overlay.status.click_name", "overlay.status.click"),
        LiveAction::Hover => locale.t("overlay.status.hover").to_string(),
        LiveAction::Type => named("overlay.status.type_name", "overlay.status.type"),
        LiveAction::Keys => locale.t("overlay.status.keys").to_string(),
        LiveAction::Scroll => locale.t("overlay.status.scroll").to_string(),
        LiveAction::Drag => locale.t("overlay.status.drag").to_string(),
        LiveAction::Window => locale.t("overlay.status.window").to_string(),
        LiveAction::Launch => named("overlay.status.launch_name", "overlay.status.launch"),
        LiveAction::Clipboard => locale.t("overlay.status.clipboard").to_string(),
        LiveAction::Wait => locale.t("overlay.status.wait").to_string(),
    }
}

/// The words next to the pointer; `None` for a key chord, which is drawn as keys.
pub(crate) fn label(locale: Locale, text: &LabelText) -> Option<String> {
    let words = match text {
        LabelText::Pointer => locale.t("overlay.pointer"),
        LabelText::Typing => locale.t("overlay.typing"),
        LabelText::Here(None) => locale.t("overlay.here"),
        LabelText::Here(Some(text)) => text,
        LabelText::Keys(_) => return None,
    };
    Some(words.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every line of the overlay exists in every language that is compiled in, and a name
    /// ends up in it.
    #[test]
    fn every_action_has_words_in_every_language() {
        let actions = [
            LiveAction::Look,
            LiveAction::Click,
            LiveAction::Hover,
            LiveAction::Type,
            LiveAction::Keys,
            LiveAction::Scroll,
            LiveAction::Drag,
            LiveAction::Window,
            LiveAction::Launch,
            LiveAction::Clipboard,
            LiveAction::Wait,
        ];
        for locale in Locale::all() {
            for action in actions {
                for name in [None, Some("Save".to_string())] {
                    let named = name.is_some();
                    let line = |behind: bool| {
                        let name = name.clone();
                        activity(
                            locale,
                            &Activity::Doing {
                                action,
                                name,
                                behind,
                            },
                        )
                    };
                    let (line, behind) = (line(false), line(true));
                    assert!(!line.is_empty() && !line.contains('{'), "{line}");
                    assert!(behind.contains(&line) && behind != line, "{behind}");
                    if named && matches!(action, LiveAction::Click | LiveAction::Launch) {
                        assert!(line.contains("Save"), "{line}");
                    }
                }
            }
            for other in [Activity::Thinking, Activity::Resumed, Activity::Pointing] {
                assert!(!activity(locale, &other).is_empty());
            }
            assert!(label(locale, &LabelText::Pointer).is_some_and(|t| !t.is_empty()));
            assert!(label(locale, &LabelText::Here(None)).is_some_and(|t| !t.is_empty()));
            let own = label(locale, &LabelText::Here(Some("Click here".into())));
            assert_eq!(own.as_deref(), Some("Click here"));
            assert!(label(locale, &LabelText::Keys("Ctrl + F".into())).is_none());
        }
    }
}
