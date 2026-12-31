//! What a card table adds to the kit's theme (`arbiter_x_kit::theme`): the colors of mats
//! and trays, of a card's ground and shadows, of keyword tags. Those that lie on the table are made
//! of the theme in use. A card's sizes are in `sizes`.

use arbiter_x_kit::draw::mix;
use arbiter_x_kit::theme;
use skia_safe::Color;

/// A mat (a place cards sit on): the ink at 3.5%.
pub fn mat() -> Color {
	theme::ink().with_a(9)
}

/// Mat borders: the ink at 10%.
pub fn line_mat() -> Color {
	theme::ink().with_a(26)
}

/// A tray's fill, over a table with a ground: the rails'.
pub fn tray_fill() -> Color {
	theme::rail().with_a(105)
}

/// Keyword tag fill: the ink at 9%.
pub fn tag_fill() -> Color {
	theme::ink().with_a(23)
}

/// Text inside keyword tags: a little under the ink.
pub fn ink_tag() -> Color {
	mix(theme::ink(), theme::ink_muted(), 0.3)
}

/// The shape behind the letter of a card without art and without a color of its own: a
/// touch lighter than the card body, so its type's shape still shows.
pub const CARD_GROUND_NEUTRAL: Color = Color::from_rgb(39, 48, 68);
/// Keyword tags by kind: timing, conditions, trigger labels; a fill and a lighter edge, muted
/// to sit on the card body.
pub const TAG_TIMING: Color = Color::from_rgb(30, 86, 92);
pub const TAG_TIMING_EDGE: Color = Color::from_rgb(70, 150, 156);
pub const TAG_CONDITION: Color = Color::from_rgb(52, 86, 44);
pub const TAG_CONDITION_EDGE: Color = Color::from_rgb(110, 160, 92);
pub const TAG_TRIGGER: Color = Color::from_rgb(74, 50, 98);
pub const TAG_TRIGGER_EDGE: Color = Color::from_rgb(146, 110, 186);
/// The black shade under a held card.
pub const SHADE_HELD: Color = Color::from_argb(90, 0, 0, 0);
/// Card shadow at rest (offset 0, 6; blur 14) and hovered (offset 0, 22; blur 40), in px at 1080.
pub const SHADOW_REST: Color = Color::from_argb(89, 0, 0, 0);
pub const SHADOW_HOVER: Color = Color::from_argb(140, 0, 0, 0);
