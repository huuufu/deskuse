//! The live overlay: shows on the desktop what the AI is doing while it does it.
//!
//! * A pointer of its own flies to where the AI acts, with a soft light around it and the
//!   words "Controlling the pointer"; clicks, drags, scrolling, typing and key chords each
//!   have their own sign.
//! * The edges of the screens are lit while the AI is in control.
//! * A pill at the top of the screen says what is happening, and who is in control.
//!
//! The overlay only draws. It gets [`winuse_common::LiveCue`]s, decides nothing, and no
//! action ever waits for it. Its windows let every click through, never take the focus, and
//! are left out of screen captures, so the AI does not see them in its screenshots.

mod canvas;
#[cfg(windows)]
mod host;
mod motion;
mod paint;
mod pill;
pub mod preview;
mod scene;
mod sign;
mod stage;
mod text;
mod theme;
#[cfg(windows)]
mod window;
mod wording;

#[cfg(windows)]
pub use host::{covered_rects, start_live_overlay, step_aside, StepAside};
pub use sign::{icon_pixels, Sign};
