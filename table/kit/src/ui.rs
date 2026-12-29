//! The UI kit: the widgets every screen draws with, in the theme's look (panels, buttons
//! with hover and press states, chips, text fields, tooltips, banners). What was drawn
//! is found again under the pointer by `hits`, and a screen draws through `widgets::Ui`.
//!
//! Surfaces have depth, drawn in code: a raised one (`raised`: panels, buttons, sheets) is
//! lighter at its top, catches a line of light inside its top edge and a shade inside its
//! bottom one; a sunk one (`well`) is shaded under its top edge. The light comes from above,
//! everywhere.

pub use crate::draw::{shadow, vertical};
pub use crate::hits::Hits;

use crate::text::Look;
use skia_safe::{Canvas, Color, Paint, Point, RRect, Rect};

use crate::draw as paint;
use crate::draw::with_alpha;

use crate::edit::Edit;
use crate::text::Text;
use crate::theme;

mod buttons;
mod controls;
mod fields;
mod icons;
mod surface;
mod words;

pub use buttons::*;
pub use controls::*;
pub use fields::*;
pub use icons::*;
pub use surface::*;
pub use words::*;

/// How a widget is being touched.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
	pub hover: bool,
	pub pressed: bool,
	pub disabled: bool,
}

impl State {
	pub fn hover(hover: bool) -> State {
		State {
			hover,
			..State::default()
		}
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
	/// The one main action of a screen: the accent.
	Primary,
	/// A secondary action on a card body (End turn, React).
	Normal,
	/// A secondary action that loses something (Delete, Quit a game).
	Danger,
	/// A hairline outline, no fill until hovered.
	Ghost,
	/// Filled red: the action that hands the turn over (End turn), set apart from the rest.
	Stop,
}
