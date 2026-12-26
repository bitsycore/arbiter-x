//! The "Midnight gold" theme (docs/gui/DESIGN.md section 1): the design tokens of the graphical
//! client.
//!
//! Colors, radii, line widths, layout sizes and type sizes. Sizes are in design
//! units (the client's 900-unit-high design space): the mockups were drawn at 1080 px high, so
//! every px value was multiplied by 0.8333 and rounded to 0.5.

use skia_safe::Color;

// ==================
// MARK: Surfaces
// ==================

/// The table: the board's ground and every screen's background.
pub const TABLE: Color = Color::from_rgb(12, 15, 24);
/// The lit center of the table (radial gradient: TABLE_LIGHT at 0%, TABLE_MID at 60%, TABLE at 100%).
pub const TABLE_LIGHT: Color = Color::from_rgb(22, 30, 50);
pub const TABLE_MID: Color = Color::from_rgb(14, 19, 30);
/// A side rail's ground.
pub const RAIL: Color = Color::from_rgb(10, 13, 19);
/// Panels: a plate, a list's ground, a bar.
pub const PANEL: Color = Color::from_rgb(16, 21, 32);
/// Card bodies and secondary buttons.
pub const CARD_BODY: Color = Color::from_rgb(19, 26, 41);
/// Overlays of ivory on any surface: a hovered row or control, a pressed one, a round control
/// at rest (filter toggles).
pub const HOVER_FILL: Color = Color::from_argb(26, 237, 231, 220);
/// A press ripple's ivory (`crate::anim::ripple`), faint.
pub const RIPPLE: Color = Color::from_argb(46, 237, 231, 220);
pub const PRESS_FILL: Color = Color::from_argb(46, 237, 231, 220);
/// A chip's ground while it is not selected: a little darker than the page under it.
pub const CHIP_FILL: Color = Color::from_argb(70, 6, 8, 14);
pub const CONTROL_FILL: Color = Color::from_argb(30, 237, 231, 220);
/// Dark glass over art: chips (origin, partial, status), counts and the text strips of
/// full-bleed cards.
pub const GLASS: Color = Color::from_argb(235, 12, 15, 23);
pub const STRIP: Color = Color::from_argb(225, 10, 13, 19);
/// The page dimmed under a modal sheet.
pub const SCRIM: Color = Color::from_argb(175, 5, 7, 12);
/// What is complete, or better than it was (a count, a number).
pub const GOOD: Color = Color::from_rgb(120, 186, 128);

// ==================
// MARK: Materials
// ==================

/// Depth on raised surfaces (panels, buttons, sheets): the light caught inside a top edge
/// and the shade inside a bottom one.
pub const EDGE_LIGHT: Color = Color::from_argb(40, 251, 240, 218);
pub const EDGE_SHADE: Color = Color::from_argb(90, 0, 0, 0);
/// How much lighter a raised surface is at its top, and darker at its bottom, than its color.
pub const RAISE_LIGHT: f32 = 0.05;
pub const RAISE_SHADE: f32 = 0.16;
/// A frame's metal (floating panels, sheets, a table's places): old bronze, duller and darker
/// than the accent, which stays the one sign of "you can act here"; and the dark line
/// that sets the frame off what is under it.
pub const FRAME: Color = Color::from_argb(150, 176, 148, 92);
/// The metal where the light catches it, and where it is deepest (a frame with a sheen).
pub const FRAME_LIGHT: Color = Color::from_rgb(248, 226, 166);
pub const FRAME_DEEP: Color = Color::from_rgb(118, 94, 54);
/// A tile of art's frame: how much of each corner is cut, how far its band reaches over
/// the picture, and the band's dark.
pub const ART_FRAME_CUT: f32 = 14.0;
pub const ART_FRAME_LINE: f32 = 3.0;
pub const ART_FRAME_BAND: f32 = 8.0;
pub const ART_FRAME_MAT: Color = Color::from_argb(235, 6, 8, 13);
pub const FRAME_UNDER: Color = Color::from_argb(170, 3, 5, 9);
/// A panel's small label ("Turn 4", a sheet's sections): the frame's metal, light
/// enough to read.
pub const INK_LABEL: Color = Color::from_rgb(198, 172, 118);
/// A plaque's second line, inside its frame: how far in, and how much of the metal shows.
pub const PLAQUE_INSET: f32 = 5.0;
pub const PLAQUE_LINE: f32 = 0.38;
/// The frame of a panel that stands on the page (one that floats wears the whole metal).
pub const FRAME_QUIET: f32 = 0.6;
/// A button's thickness, in units: the lip under its face, gone while it is pressed.
pub const BUTTON_LIP: f32 = 2.5;
/// Embers over a menu's background: how many on a wide screen, and their two colors (a
/// spark is somewhere between them).
pub const EMBERS: usize = 34;
pub const EMBER_GOLD: Color = Color::from_rgb(255, 214, 130);
pub const EMBER_FIRE: Color = Color::from_rgb(255, 138, 58);
/// The table's grain (noise over the lit table) and the dark of its corners.
pub const TABLE_GRAIN: f32 = 0.10;
pub const TABLE_VIGNETTE: Color = Color::from_argb(120, 2, 4, 7);

// ==================
// MARK: Text
// ==================

/// Main text, and what is drawn in its color (discs, pips, marks).
pub const INK: Color = Color::from_rgb(237, 231, 220);
/// Labels, the log, secondary numbers.
pub const INK_MUTED: Color = Color::from_rgb(160, 154, 140);
/// Rules text on cards.
pub const INK_CARD: Color = Color::from_rgb(204, 198, 184);
/// Disabled buttons, the card back mark.
pub const INK_DISABLED: Color = Color::from_rgb(138, 131, 118);
/// Numbers on an ivory disc.
pub const INK_ON_IVORY: Color = TABLE;

// ==================
// MARK: Accent and state
// ==================

/// A warning sign: something works only in part.
pub const WARNING: Color = Color::from_rgb(232, 128, 52);

/// The single accent: "you can act here". What can be played or picked, the main button. Nothing else.
pub const ACCENT: Color = Color::from_rgb(236, 190, 92);
/// Text on the accent.
pub const ON_ACCENT: Color = Color::from_rgb(26, 19, 10);
/// Damage chips.
pub const DAMAGE: Color = Color::from_rgb(184, 64, 44);
/// Text on damage chips.
pub const ON_DAMAGE: Color = Color::from_rgb(255, 255, 255);
/// Text of a button that undoes or gives up (`ui::Style::Danger`).
pub const DANGER_INK: Color = Color::from_rgb(232, 150, 132);
/// The dark outline of drawn icons.
pub const ICON_OUTLINE: Color = Color::from_rgb(20, 20, 20);
/// Black shades: under a slider's knob, under a disc, over a deck that can't be played, and
/// the bottom of a banner's fade.
pub const SHADE_KNOB: Color = Color::from_argb(120, 0, 0, 0);
pub const SHADE_DISC: Color = Color::from_argb(110, 0, 0, 0);
pub const SHADE_UNPLAYABLE: Color = Color::from_argb(150, 0, 0, 0);
pub const SHADE_FADE: Color = Color::from_argb(220, 0, 0, 0);
pub const CLEAR: Color = Color::from_argb(0, 0, 0, 0);

// ==================
// MARK: Lines
// ==================

/// Rails and dividers: ivory at 7%.
pub const LINE_HAIR: Color = Color::from_argb(18, 237, 231, 220);
/// Ghost buttons, card backs, inputs: ivory at 14 to 16%.
pub const LINE_SOFT: Color = Color::from_argb(38, 237, 231, 220);
/// A scroll area's edges and bar (`crate::scroll`): the table's dark under the edges.
pub const SCROLL: crate::scroll::ScrollStyle = crate::scroll::ScrollStyle {
	shade: TABLE,
	track: LINE_SOFT,
	thumb: Color::from_argb(204, 160, 154, 140),
};
/// A filled button's outline: strong enough to hold its shape over card art.
pub const LINE_BUTTON: Color = Color::from_argb(70, 237, 231, 220);
pub const LINE_HAIR_W: f32 = 1.0;
/// How far the playable glow reaches out of a card's edge.
pub const ACT_GLOW: f32 = 9.0;
/// A place something may go to: dashed ACCENT.
pub const TARGET_DASH: [f32; 2] = [6.0, 4.0];

// ==================
// MARK: Radii
// ==================

pub const RADIUS_BUTTON: f32 = 8.0;
pub const RADIUS_BUTTON_SMALL: f32 = 6.5;
pub const RADIUS_PANEL: f32 = 8.0;

// ==================
// MARK: Layout
// ==================

pub const BUTTON_PRIMARY_H: f32 = 50.0;
pub const BUTTON_H: f32 = 40.0;
pub const BUTTON_SECONDARY_H: f32 = 36.5;
pub const BUTTON_SMALL_H: f32 = 30.0;

// Spacing: the gaps between things and the padding inside them, by name.
/// Between a label and its control, or two marks of one thing.
pub const GAP_XS: f32 = 4.0;
/// Between controls of one group (chips, buttons side by side).
pub const GAP_S: f32 = 8.0;
/// Between rows of a form.
pub const GAP_M: f32 = 12.0;
/// Between groups, and between panels.
pub const GAP_L: f32 = 20.0;
/// Inside a panel, from its edge to its contents.
pub const PAD_PANEL: f32 = 20.0;
/// Inside a dialog's sheet.
pub const PAD_SHEET: f32 = 24.0;
/// From a page's edge to its contents.
pub const PAD_PAGE: f32 = 24.0;
/// A form row's height: a field, a dropdown.
pub const ROW_H: f32 = 40.0;
/// A list row's height.
pub const LIST_ROW_H: f32 = 36.0;

// ==================
// MARK: Type
// ==================

/// Display face for titles, place names and card names (Fraunces, OFL).
pub const FACE_DISPLAY: &str = "Fraunces";
/// Text face for everything else (Inter, OFL).
pub const FACE_TEXT: &str = "Inter";
pub const TYPE_DISPLAY: f32 = 31.5;
pub const TYPE_TITLE: f32 = 18.5;
pub const TYPE_BUTTON_PRIMARY: f32 = 15.0;
pub const TYPE_BUTTON: f32 = 12.5;
pub const TYPE_BODY: f32 = 11.0;
pub const TYPE_STAT: f32 = 15.0;
/// Upper-case labels ("THEIR BASE", "LOG"): letter spacing +8%.
pub const TYPE_LABEL: f32 = 9.0;
pub const LABEL_TRACKING: f32 = 0.08;
pub const LINE_HEIGHT_BODY: f32 = 1.38;

/// The type scale of screens, panels and popups: every text size outside a card face is one
/// of these.
pub const TEXT_XS: f32 = 10.0;
/// Small print: counts, dates, notes under a row.
pub const TEXT_S: f32 = 11.0;
/// A row's help line, a chip's caption.
pub const TEXT_HELP: f32 = 12.0;
pub const TEXT_NOTE: f32 = 13.0;
/// Most text in panels and lists.
pub const TEXT_BODY: f32 = 14.0;
/// Buttons, list rows, a label that matters.
pub const TEXT_STRONG: f32 = 15.0;
pub const TEXT_LEAD: f32 = 16.0;
pub const TEXT_SUBHEAD: f32 = 17.0;
/// A panel's heading.
pub const TEXT_HEAD: f32 = 18.0;
pub const TEXT_HEAD_LARGE: f32 = 19.0;
/// A setting's or section's title.
pub const TEXT_HEADING: f32 = 20.0;
pub const TEXT_TITLE: f32 = 22.0;
/// A popup's or page's title.
pub const TEXT_DISPLAY: f32 = 30.0;
pub const TEXT_HERO: f32 = 44.0;
/// Sizes used once, kept by their role: a panel title, a card sheet's name, a hub's title, a
/// game's result, the "?" of a random deck.
pub const TEXT_HEADING_PLUS: f32 = 21.0;
pub const TEXT_PANEL_TITLE: f32 = 26.0;
pub const TEXT_SHEET_TITLE: f32 = 32.0;
pub const TEXT_RESULT: f32 = 46.0;
pub const TEXT_PLACEHOLDER: f32 = 90.0;

/// The looks of text by name: a size of the scale with its color and face. A screen takes one
/// and changes what differs (`look::BODY.center()`, `look::NOTE.color(DANGER_INK)`); all of
/// it is settled when the program is built.
pub mod look {
	use super::*;
	use crate::text::Look;

	/// Small print: counts, dates.
	pub const SMALL: Look = Look::new(TEXT_S, INK_MUTED);
	/// A row's help line.
	pub const HELP: Look = Look::new(TEXT_HELP, INK_MUTED);
	/// A note under or beside something.
	pub const NOTE: Look = Look::new(TEXT_NOTE, INK_MUTED);
	/// Most text in panels and lists.
	pub const BODY: Look = Look::new(TEXT_BODY, INK);
	/// A label that matters, a list row.
	pub const STRONG: Look = Look::new(TEXT_STRONG, INK).bold();
	pub const LEAD: Look = Look::new(TEXT_LEAD, INK);
	/// A panel's heading.
	pub const HEAD: Look = Look::new(TEXT_HEAD, INK).bold();
	/// A setting's or section's title.
	pub const HEADING: Look = Look::new(TEXT_HEADING, INK).display();
	pub const TITLE: Look = Look::new(TEXT_TITLE, INK).display();
	/// A popup's or page's title.
	pub const DISPLAY: Look = Look::new(TEXT_DISPLAY, INK).display();
}
