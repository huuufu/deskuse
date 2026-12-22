//! Shows a desktop action to the person while it happens: on the overlay and in the console.

use winuse_common::{live_name, ElementNode, LiveAction, LiveCue, RuntimeState};

/// One action, from the moment it is known until it has returned. Whatever way the call ends
/// (done, refused, failed), dropping this says so.
pub(super) struct Shown<'a> {
    runtime: &'a RuntimeState,
    action: LiveAction,
    /// In a window that stays where it is.
    behind: bool,
    ok: bool,
}

impl<'a> Shown<'a> {
    pub fn start(runtime: &'a RuntimeState, action: LiveAction) -> Self {
        Self::start_named(runtime, action, None)
    }

    /// With `behind`, the person keeps the screen, and only the pill says what happens.
    pub fn start_where(runtime: &'a RuntimeState, action: LiveAction, behind: bool) -> Self {
        let shown = Self {
            runtime,
            action,
            behind,
            ok: false,
        };
        shown.send(None, None, None);
        shown
    }

    /// `name` is what the action works on: a program, a window.
    pub fn start_named(runtime: &'a RuntimeState, action: LiveAction, name: Option<&str>) -> Self {
        let shown = Self {
            runtime,
            action,
            behind: false,
            ok: false,
        };
        shown.send(None, None, name);
        shown
    }

    /// The action is about this point and this control. Called again when more is known.
    pub fn aim(&self, point: Option<(i32, i32)>, control: Option<&ElementNode>) {
        let target = control.map(|c| c.rect);
        let name = control.filter(|c| !c.is_password).map(|c| c.name.as_str());
        self.send(point, target, name);
    }

    pub fn done(mut self) {
        self.ok = true;
    }

    fn send(
        &self,
        point: Option<(i32, i32)>,
        target: Option<winuse_common::Rect>,
        name: Option<&str>,
    ) {
        self.runtime.cue(LiveCue::Aim {
            action: self.action,
            point,
            target,
            name: name.and_then(live_name),
            behind: self.behind,
        });
    }
}

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        self.runtime.cue(LiveCue::Done {
            action: self.action,
            ok: self.ok,
        });
    }
}
