//! The "Midnight gold" theme (docs/table/DESIGN.md section 1): the design tokens of the graphical
//! client.
//!
//! Colors, radii, line widths, layout sizes and type sizes. Sizes are in design
//! units (the client's 900-unit-high design space): the mockups were drawn at 1080 px high, so
//! every px value was multiplied by 0.8333 and rounded to 0.5.

use std::cell::Cell;

use skia_safe::Color;

/// A theme's colors and decoration: what a game changes to have a look of its own. Every
/// value is settled when the program is built (a theme is a constant); which one the screen
/// reads is chosen when a game opens (`set`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
	pub name: &'static str,
	/// The table: the board's ground and every screen's background.
	pub table: Color,
	/// The lit center of the table (radial gradient: TABLE_LIGHT at 0%, TABLE_MID at 60%, TABLE at 100%).
	pub table_light: Color,
	pub table_mid: Color,
	/// A side rail's ground.
	pub rail: Color,
	/// Panels: a plate, a list's ground, a bar.
	pub panel: Color,
	/// Card bodies and secondary buttons.
	pub card_body: Color,
	/// Overlays of ivory on any surface: a hovered row or control, a pressed one, a round control
	/// at rest (filter toggles).
	pub hover_fill: Color,
	/// A press ripple's ivory (`crate::anim::ripple`), faint.
	pub ripple: Color,
	pub press_fill: Color,
	/// A chip's ground while it is not selected: a little darker than the page under it.
	pub chip_fill: Color,
	pub control_fill: Color,
	/// Dark glass over art: chips (origin, partial, status), counts and the text strips of
	/// full-bleed cards.
	pub glass: Color,
	pub strip: Color,
	/// The page dimmed under a modal sheet.
	pub scrim: Color,
	/// What is complete, or better than it was (a count, a number).
	pub good: Color,
	/// Depth on raised surfaces (panels, buttons, sheets): the light caught inside a top edge
	/// and the shade inside a bottom one.
	pub edge_light: Color,
	pub edge_shade: Color,
	/// A frame's metal (floating panels, sheets, a table's places): old bronze, duller and darker
	/// than the accent, which stays the one sign of "you can act here"; and the dark line
	/// that sets the frame off what is under it.
	pub frame: Color,
	/// The metal where the light catches it, and where it is deepest (a frame with a sheen).
	pub frame_light: Color,
	pub frame_deep: Color,
	pub art_frame_mat: Color,
	pub frame_under: Color,
	/// A panel's small label ("Turn 4", a sheet's sections): the frame's metal, light
	/// enough to read.
	pub ink_label: Color,
	/// Embers over a menu's background: how many on a wide screen, and their two colors (a
	/// spark is somewhere between them).
	pub embers: usize,
	pub ember_gold: Color,
	pub ember_fire: Color,
	pub table_vignette: Color,
	/// Main text, and what is drawn in its color (discs, pips, marks).
	pub ink: Color,
	/// Labels, the log, secondary numbers.
	pub ink_muted: Color,
	/// Rules text on cards.
	pub ink_card: Color,
	/// Disabled buttons, the card back mark.
	pub ink_disabled: Color,
	/// Numbers on an ivory disc.
	pub ink_on_ivory: Color,
	/// A warning sign: something works only in part.
	pub warning: Color,
	/// The single accent: "you can act here". What can be played or picked, the main button. Nothing else.
	pub accent: Color,
	/// Text on the accent.
	pub on_accent: Color,
	/// Damage chips.
	pub damage: Color,
	/// Text on damage chips.
	pub on_damage: Color,
	/// Text of a button that undoes or gives up (`ui::Style::Danger`).
	pub danger_ink: Color,
	/// The dark outline of drawn icons.
	pub icon_outline: Color,
	/// Black shades: under a slider's knob, under a disc, over a deck that can't be played, and
	/// the bottom of a banner's fade.
	pub shade_knob: Color,
	pub shade_disc: Color,
	pub shade_unplayable: Color,
	pub shade_fade: Color,
	pub clear: Color,
	/// Rails and dividers: ivory at 7%.
	pub line_hair: Color,
	/// Ghost buttons, card backs, inputs: ivory at 14 to 16%.
	pub line_soft: Color,
	/// A filled button's outline: strong enough to hold its shape over card art.
	pub line_button: Color,
	/// What it is made of: the shapes, the frames, the light, the ground's effects.
	pub material: Material,
}

/// What a theme is made of, beside its colors. Everything the toolkit draws reads it, so a game
/// changes the look of every screen, button and mark from its theme alone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
	/// The corners of every panel, button, field and mark.
	pub corners: Corners,
	/// A panel's border.
	pub border: Border,
	/// How much lighter a raised surface is at its top, and darker at its bottom, than its
	/// color; the light and shade along its edges, 0 to 1. All 0: flat surfaces.
	pub raise_light: f32,
	pub raise_shade: f32,
	pub bevel: f32,
	/// A button's thickness, in units: the lip under its face, gone while it is pressed.
	pub lip: f32,
	/// How far the halo of "you can act here" reaches, in units.
	pub glow: f32,
	/// The table's grain (noise over the lit table), 0 for none.
	pub grain: f32,
	/// A grid of lines over the table.
	pub grid: Option<Grid>,
	/// Dark lines across the table, one every other unit: their strength, 0 for none.
	pub scanlines: f32,
	/// A shader of its own over the table, in Skia's language (SkSL). It is given
	/// `uniform float2 size`, and `uniform half4 ground, light, accent` (the theme's colors),
	/// and returns a premultiplied color. Drawn once for a window's size and kept: it does
	/// not move. One that does not compile is left out (`ui::ground_shader`: a theme's test).
	pub shader: Option<&'static str>,
	/// The face of titles and names.
	pub display: Display,
}

/// The corners of a theme's shapes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Corners {
	Round,
	/// Cut at an angle: which ones (clockwise from the top left), and how much of each edge a
	/// cut takes for a radius of 1.
	Cut {
		which: [bool; 4],
		scale: f32,
	},
}

/// A panel's border.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Border {
	/// The frame's metal, and a second, fainter line inside it.
	Plaque,
	/// A thin line, with a thick mark of the frame's light color in the corners.
	Brackets,
}

/// A grid of lines over a theme's table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
	pub step: f32,
	pub color: Color,
}

/// The face of a theme's titles and names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
	/// The display face (`FACE_DISPLAY`).
	Serif,
	/// The text face, bold and a little narrow, in capitals.
	Capitals,
}

/// Midnight gold's material: rounded plaques of old metal, soft light, a grain.
pub const PLAQUE: Material = Material {
	corners: Corners::Round,
	border: Border::Plaque,
	raise_light: 0.05,
	raise_shade: 0.16,
	bevel: 1.0,
	lip: 2.5,
	glow: ACT_GLOW,
	grain: 0.10,
	grid: None,
	scanlines: 0.0,
	shader: None,
	display: Display::Serif,
};

/// Midnight gold: a dark blue table, ivory ink, one gold accent, old bronze frames.
pub const MIDNIGHT_GOLD: Theme = Theme {
	name: "Midnight gold",
	table: Color::from_rgb(12, 15, 24),
	table_light: Color::from_rgb(22, 30, 50),
	table_mid: Color::from_rgb(14, 19, 30),
	rail: Color::from_rgb(10, 13, 19),
	panel: Color::from_rgb(16, 21, 32),
	card_body: Color::from_rgb(19, 26, 41),
	hover_fill: Color::from_argb(26, 237, 231, 220),
	ripple: Color::from_argb(46, 237, 231, 220),
	press_fill: Color::from_argb(46, 237, 231, 220),
	chip_fill: Color::from_argb(70, 6, 8, 14),
	control_fill: Color::from_argb(30, 237, 231, 220),
	glass: Color::from_argb(235, 12, 15, 23),
	strip: Color::from_argb(225, 10, 13, 19),
	scrim: Color::from_argb(175, 5, 7, 12),
	good: Color::from_rgb(120, 186, 128),
	edge_light: Color::from_argb(40, 251, 240, 218),
	edge_shade: Color::from_argb(90, 0, 0, 0),
	frame: Color::from_argb(150, 176, 148, 92),
	frame_light: Color::from_rgb(248, 226, 166),
	frame_deep: Color::from_rgb(118, 94, 54),
	art_frame_mat: Color::from_argb(235, 6, 8, 13),
	frame_under: Color::from_argb(170, 3, 5, 9),
	ink_label: Color::from_rgb(198, 172, 118),
	embers: 34,
	ember_gold: Color::from_rgb(255, 214, 130),
	ember_fire: Color::from_rgb(255, 138, 58),
	table_vignette: Color::from_argb(120, 2, 4, 7),
	ink: Color::from_rgb(237, 231, 220),
	ink_muted: Color::from_rgb(160, 154, 140),
	ink_card: Color::from_rgb(204, 198, 184),
	ink_disabled: Color::from_rgb(138, 131, 118),
	ink_on_ivory: Color::from_rgb(12, 15, 24),
	warning: Color::from_rgb(232, 128, 52),
	accent: Color::from_rgb(236, 190, 92),
	on_accent: Color::from_rgb(26, 19, 10),
	damage: Color::from_rgb(184, 64, 44),
	on_damage: Color::from_rgb(255, 255, 255),
	danger_ink: Color::from_rgb(232, 150, 132),
	icon_outline: Color::from_rgb(20, 20, 20),
	shade_knob: Color::from_argb(120, 0, 0, 0),
	shade_disc: Color::from_argb(110, 0, 0, 0),
	shade_unplayable: Color::from_argb(150, 0, 0, 0),
	shade_fade: Color::from_argb(220, 0, 0, 0),
	clear: Color::from_argb(0, 0, 0, 0),
	line_hair: Color::from_argb(18, 237, 231, 220),
	line_soft: Color::from_argb(38, 237, 231, 220),
	line_button: Color::from_argb(70, 237, 231, 220),
	material: PLAQUE,
};

thread_local! {
	static CURRENT: Cell<&'static Theme> = const { Cell::new(&MIDNIGHT_GOLD) };
}

/// Makes `theme` the one every screen of this thread reads from now on: a game sets its own
/// as it opens, before its first frame. Pictures kept under the old one are let go.
pub fn set(theme: &'static Theme) {
	if CURRENT.replace(theme) != theme {
		crate::cache::forget_thread();
	}
}

/// The theme in use.
#[inline]
pub fn current() -> &'static Theme {
	CURRENT.get()
}

// ==================
// MARK: The theme in use, value by value
// ==================

#[inline]
pub fn table() -> Color {
	current().table
}
#[inline]
pub fn table_light() -> Color {
	current().table_light
}
#[inline]
pub fn table_mid() -> Color {
	current().table_mid
}
#[inline]
pub fn rail() -> Color {
	current().rail
}
#[inline]
pub fn panel() -> Color {
	current().panel
}
#[inline]
pub fn card_body() -> Color {
	current().card_body
}
#[inline]
pub fn hover_fill() -> Color {
	current().hover_fill
}
#[inline]
pub fn ripple() -> Color {
	current().ripple
}
#[inline]
pub fn press_fill() -> Color {
	current().press_fill
}
#[inline]
pub fn chip_fill() -> Color {
	current().chip_fill
}
#[inline]
pub fn control_fill() -> Color {
	current().control_fill
}
#[inline]
pub fn glass() -> Color {
	current().glass
}
#[inline]
pub fn strip() -> Color {
	current().strip
}
#[inline]
pub fn scrim() -> Color {
	current().scrim
}
#[inline]
pub fn good() -> Color {
	current().good
}
#[inline]
pub fn edge_light() -> Color {
	current().edge_light
}
#[inline]
pub fn edge_shade() -> Color {
	current().edge_shade
}
#[inline]
pub fn frame() -> Color {
	current().frame
}
#[inline]
pub fn frame_light() -> Color {
	current().frame_light
}
#[inline]
pub fn frame_deep() -> Color {
	current().frame_deep
}
#[inline]
pub fn art_frame_mat() -> Color {
	current().art_frame_mat
}
#[inline]
pub fn frame_under() -> Color {
	current().frame_under
}
#[inline]
pub fn ink_label() -> Color {
	current().ink_label
}
#[inline]
pub fn embers() -> usize {
	current().embers
}
#[inline]
pub fn ember_gold() -> Color {
	current().ember_gold
}
#[inline]
pub fn ember_fire() -> Color {
	current().ember_fire
}
#[inline]
pub fn table_vignette() -> Color {
	current().table_vignette
}
#[inline]
pub fn ink() -> Color {
	current().ink
}
#[inline]
pub fn ink_muted() -> Color {
	current().ink_muted
}
#[inline]
pub fn ink_card() -> Color {
	current().ink_card
}
#[inline]
pub fn ink_disabled() -> Color {
	current().ink_disabled
}
#[inline]
pub fn ink_on_ivory() -> Color {
	current().ink_on_ivory
}
#[inline]
pub fn warning() -> Color {
	current().warning
}
#[inline]
pub fn accent() -> Color {
	current().accent
}
#[inline]
pub fn on_accent() -> Color {
	current().on_accent
}
#[inline]
pub fn damage() -> Color {
	current().damage
}
#[inline]
pub fn on_damage() -> Color {
	current().on_damage
}
#[inline]
pub fn danger_ink() -> Color {
	current().danger_ink
}
#[inline]
pub fn icon_outline() -> Color {
	current().icon_outline
}
#[inline]
pub fn shade_knob() -> Color {
	current().shade_knob
}
#[inline]
pub fn shade_disc() -> Color {
	current().shade_disc
}
#[inline]
pub fn shade_unplayable() -> Color {
	current().shade_unplayable
}
#[inline]
pub fn shade_fade() -> Color {
	current().shade_fade
}
#[inline]
pub fn clear() -> Color {
	current().clear
}
#[inline]
pub fn line_hair() -> Color {
	current().line_hair
}
#[inline]
pub fn line_soft() -> Color {
	current().line_soft
}
#[inline]
pub fn line_button() -> Color {
	current().line_button
}
#[inline]
pub fn material() -> &'static Material {
	&current().material
}

// ==================
// MARK: Surfaces
// ==================

// ==================
// MARK: Materials
// ==================

/// A tile of art's frame: how much of each corner is cut, how far its band reaches over
/// the picture, and the band's dark.
pub const ART_FRAME_CUT: f32 = 14.0;
pub const ART_FRAME_LINE: f32 = 3.0;
pub const ART_FRAME_BAND: f32 = 8.0;
/// A plaque's second line, inside its frame: how far in, and how much of the metal shows.
pub const PLAQUE_INSET: f32 = 5.0;
pub const PLAQUE_LINE: f32 = 0.38;
/// The frame of a panel that stands on the page (one that floats wears the whole metal).
pub const FRAME_QUIET: f32 = 0.6;

// ==================
// MARK: Text
// ==================

// ==================
// MARK: Accent and state
// ==================

// ==================
// MARK: Lines
// ==================

/// A scroll area's edges and bar (`crate::scroll`): the table's dark under the edges.
pub fn scroll() -> crate::scroll::ScrollStyle {
	crate::scroll::ScrollStyle {
		shade: table(),
		track: line_soft(),
		thumb: Color::from_argb(204, 160, 154, 140),
	}
}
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
/// The strip right of what scrolls, past its content, where the bar is.
pub const BAR_STRIP: f32 = 11.0;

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

/// The looks of text by name: a size of the scale with its color and face, in the theme in
/// use. A screen takes one and changes what differs (`look::body().center()`,
/// `look::note().color(theme::danger_ink())`).
pub mod look {
	use super::*;
	use crate::text::Look;

	/// Small print: counts, dates.
	pub fn small() -> Look {
		Look::new(TEXT_S, ink_muted())
	}
	/// A row's help line.
	pub fn help() -> Look {
		Look::new(TEXT_HELP, ink_muted())
	}
	/// A note under or beside something.
	pub fn note() -> Look {
		Look::new(TEXT_NOTE, ink_muted())
	}
	/// Most text in panels and lists.
	pub fn body() -> Look {
		Look::new(TEXT_BODY, ink())
	}
	/// A label that matters, a list row.
	pub fn strong() -> Look {
		Look::new(TEXT_STRONG, ink()).bold()
	}
	pub fn lead() -> Look {
		Look::new(TEXT_LEAD, ink())
	}
	/// A panel's heading.
	pub fn head() -> Look {
		Look::new(TEXT_HEAD, ink()).bold()
	}
	/// A setting's or section's title.
	pub fn heading() -> Look {
		Look::new(TEXT_HEADING, ink()).display()
	}
	pub fn title() -> Look {
		Look::new(TEXT_TITLE, ink()).display()
	}
	/// A popup's or page's title.
	pub fn display() -> Look {
		Look::new(TEXT_DISPLAY, ink()).display()
	}
}
