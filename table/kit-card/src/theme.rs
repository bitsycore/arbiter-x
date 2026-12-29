//! What a card table adds to the kit's theme (`arbiter_x_kit::theme`): the colors of mats
//! and trays, of a card's ground and shadows, of keyword tags. A card's sizes are in `sizes`.

use skia_safe::Color;

/// A mat (a place cards sit on): ivory at 3.5%.
pub const MAT: Color = Color::from_argb(9, 252, 242, 224);
/// Mat borders: ivory at 10%.
pub const LINE_MAT: Color = Color::from_argb(26, 237, 231, 220);
/// A tray's fill, over a table with a ground.
pub const TRAY_FILL: Color = Color::from_argb(105, 10, 13, 19);
/// The shape behind the letter of a card without art and without a color of its own: a
/// touch lighter than the card body, so its type's shape still shows.
pub const CARD_GROUND_NEUTRAL: Color = Color::from_rgb(39, 48, 68);
/// Keyword tag fill: ivory at 9%.
pub const TAG_FILL: Color = Color::from_argb(23, 255, 240, 220);
/// Keyword tags by kind: timing, conditions, trigger labels; a fill and a lighter edge, muted
/// to sit on the card body.
pub const TAG_TIMING: Color = Color::from_rgb(30, 86, 92);
pub const TAG_TIMING_EDGE: Color = Color::from_rgb(70, 150, 156);
pub const TAG_CONDITION: Color = Color::from_rgb(52, 86, 44);
pub const TAG_CONDITION_EDGE: Color = Color::from_rgb(110, 160, 92);
pub const TAG_TRIGGER: Color = Color::from_rgb(74, 50, 98);
pub const TAG_TRIGGER_EDGE: Color = Color::from_rgb(146, 110, 186);
/// Text inside keyword tags.
pub const INK_TAG: Color = Color::from_rgb(214, 208, 195);
/// The black shade under a held card.
pub const SHADE_HELD: Color = Color::from_argb(90, 0, 0, 0);
/// Card shadow at rest (offset 0, 6; blur 14) and hovered (offset 0, 22; blur 40), in px at 1080.
pub const SHADOW_REST: Color = Color::from_argb(89, 0, 0, 0);
pub const SHADOW_HOVER: Color = Color::from_argb(140, 0, 0, 0);
