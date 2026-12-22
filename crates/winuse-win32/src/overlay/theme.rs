//! Colours of the overlay, from `assets/brand/tokens.css`. Amber means one thing in DeskUse:
//! the AI is in control. Nothing here is amber while the person is.

use super::canvas::Rgba;

pub(crate) const AMBER: Rgba = Rgba::hex(0xf59e0b);
pub(crate) const AMBER_LIGHT: Rgba = Rgba::hex(0xfbbf24);
pub(crate) const AMBER_PALE: Rgba = Rgba::hex(0xfde68a);
pub(crate) const AMBER_DEEP: Rgba = Rgba::hex(0xd97706);
pub(crate) const INK: Rgba = Rgba::hex(0x0b1220);
pub(crate) const INK_RAISED: Rgba = Rgba::hex(0x18233c);
pub(crate) const PAPER: Rgba = Rgba::hex(0xf8fafc);
pub(crate) const MUTED: Rgba = Rgba::hex(0x94a3b8);
pub(crate) const SLATE: Rgba = Rgba::hex(0x64748b);
pub(crate) const DANGER: Rgba = Rgba::hex(0xdc2626);
pub(crate) const DANGER_LIGHT: Rgba = Rgba::hex(0xf87171);
pub(crate) const WHITE: Rgba = Rgba::hex(0xffffff);
pub(crate) const BLACK: Rgba = Rgba::hex(0x000000);

/// `--gwu-dur-pulse`: the breathing of everything that says "the AI is in control".
pub(crate) const PULSE_MS: f64 = 1600.0;
