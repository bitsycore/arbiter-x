//! What is pressed: buttons, chips, segments, tabs.

use super::*;

/// The corner radius `button` gives a rect (large buttons rounder): for effects drawn on it.
pub fn button_radius(rect: Rect) -> f32 {
	if rect.height() >= theme::BUTTON_PRIMARY_H - 4.0 {
		theme::RADIUS_BUTTON
	} else {
		(rect.height() * 0.25).min(theme::RADIUS_BUTTON)
	}
}

/// A button's fill (none for a ghost), its line and its label's ink.
fn button_colors(style: Style) -> (Option<Color>, Option<Color>, Color) {
	match style {
		Style::Primary => (Some(theme::accent()), None, theme::on_accent()),
		Style::Normal => (
			Some(theme::card_body()),
			Some(theme::line_button()),
			theme::ink(),
		),
		Style::Danger => (
			Some(theme::card_body()),
			Some(theme::line_button()),
			theme::danger_ink(),
		),
		Style::Ghost => (None, Some(theme::line_soft()), theme::ink()),
		Style::Stop => (Some(theme::damage()), None, theme::on_damage()),
	}
}

/// A filled button has a thickness: its face stands on a lip, and sinks onto it when
/// pressed (small ones are thinner).
fn button_lip(rect: Rect, style: Style, state: State) -> f32 {
	if button_colors(style).0.is_some() && !state.disabled {
		let most = theme::material().lip;
		(rect.height() * 0.07).max(1.0).min(most)
	} else {
		0.0
	}
}

/// How far down `button` draws its face and its label: onto its lip while pressed. What a
/// screen draws on a button (an icon) moves down with them.
pub fn button_sink(rect: Rect, style: Style, state: State) -> f32 {
	if state.pressed {
		button_lip(rect, style, state)
	} else {
		0.0
	}
}

/// The ink of a button's label, for what a screen draws on it.
pub fn button_ink(style: Style, state: State) -> Color {
	if state.disabled {
		theme::ink_disabled()
	} else {
		button_colors(style).2
	}
}

pub fn button(
	painter: &Text,
	canvas: &Canvas,
	rect: Rect,
	label: &str,
	style: Style,
	state: State,
) {
	let (base, line, _) = button_colors(style);
	let radius = button_radius(rect);
	let lip = button_lip(rect, style, state);
	let rect = if state.pressed {
		rect.with_offset((0.0, lip))
	} else {
		rect
	};
	let shape = paint::rounded(rect, radius);
	if state.disabled {
		crate::draw::shape(
			canvas,
			shape,
			&paint::stroke(theme::line_hair(), theme::LINE_HAIR_W),
		);
	} else {
		match base {
			Some(base) => {
				if !state.pressed {
					crate::draw::shape(
						canvas,
						shape.with_offset((0.0, lip)),
						&paint::fill(darker(base, 0.5)),
					);
				}
				let face = if state.pressed {
					darker(base, 0.1)
				} else if state.hover {
					lighter(base, 0.08)
				} else {
					base
				};
				raised(canvas, rect, radius, face);
			}
			None if state.pressed => {
				crate::draw::shape(canvas, shape, &paint::fill(theme::press_fill()));
			}
			None if state.hover => {
				crate::draw::shape(canvas, shape, &paint::fill(theme::hover_fill()));
			}
			None => {}
		}
		if let Some(line) = line {
			crate::draw::shape(canvas, shape, &paint::stroke(line, theme::LINE_HAIR_W));
		}
	}
	let size = if matches!(style, Style::Primary | Style::Stop) {
		(rect.height() * 0.3).clamp(12.0, theme::TYPE_BUTTON_PRIMARY + 2.0)
	} else {
		(rect.height() * 0.32).clamp(11.0, theme::TYPE_BUTTON + 2.0)
	};
	painter.draw(
		canvas,
		label,
		rect.with_inset((8.0, 0.0)),
		Look::new(size, button_ink(style, state)).bold().center(),
	);
}

/// A toggle chip (filters, options): sunk a little into the page with a hairline, a raised
/// ivory face when selected (selection is not the accent). With a `color` (a domain), the
/// outline is that color.
pub fn chip(
	painter: &Text,
	canvas: &Canvas,
	rect: Rect,
	label: &str,
	selected: bool,
	hover: bool,
	color: Option<Color>,
) {
	let radius = rect.height() / 2.0;
	let shape = paint::rounded(rect, radius);
	let ink = if selected {
		theme::table()
	} else {
		theme::ink()
	};
	if selected {
		selected_face(canvas, rect, radius);
	} else {
		crate::draw::shape(
			canvas,
			shape,
			&paint::fill(if hover {
				theme::hover_fill()
			} else {
				theme::chip_fill()
			}),
		);
		crate::draw::shape(
			canvas,
			shape,
			&paint::stroke(
				color.map_or(theme::line_soft(), |color| paint::with_alpha(color, 0.8)),
				1.0,
			),
		);
	}
	painter.draw(
		canvas,
		label,
		rect.with_inset((8.0, 0.0)),
		Look::new((rect.height() * 0.42).min(14.0), ink)
			.bold()
			.center(),
	);
}

/// The raised ivory face of what is selected (a chip, a segment): lighter at its top, on a
/// thin dark lip.
pub(crate) fn selected_face(canvas: &Canvas, rect: Rect, radius: f32) {
	let shape = paint::rounded(rect, radius);
	crate::draw::shape(
		canvas,
		shape.with_offset((0.0, 1.5)),
		&paint::fill(theme::shade_knob()),
	);
	crate::draw::shape(
		canvas,
		shape,
		&paint::vertical(rect, theme::ink(), darker(theme::ink(), 0.14)),
	);
}

/// The track of a row of segments (one choice among a few): one sunk well they share.
pub fn segment_track(canvas: &Canvas, rect: Rect) {
	let radius = (rect.height() / 2.0).min(theme::RADIUS_BUTTON + 2.0);
	let shape = paint::rounded(rect, radius);
	crate::draw::shape(canvas, shape, &paint::fill(theme::rail()));
	let reach = (rect.height() * 0.4).min(9.0);
	let shade = Rect::from_ltrb(rect.left, rect.top, rect.right, rect.top + reach);
	canvas.save();
	crate::draw::clip(canvas, shape);
	canvas.draw_rect(
		shade,
		&paint::vertical(shade, theme::edge_shade(), theme::edge_shade().with_a(0)),
	);
	canvas.restore();
	crate::draw::shape(
		canvas,
		shape,
		&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
	);
}

/// One segment in its cell of a `segment_track`: the raised ivory face when selected, its
/// label alone otherwise (lit under the pointer).
pub fn segment(
	painter: &Text,
	canvas: &Canvas,
	cell: Rect,
	label: &str,
	selected: bool,
	hover: bool,
) {
	let face = cell.with_inset((3.0, 3.0));
	let radius = (face.height() / 2.0).min(theme::RADIUS_BUTTON);
	if selected {
		selected_face(canvas, face, radius);
	} else if hover {
		crate::draw::shape(
			canvas,
			paint::rounded(face, radius),
			&paint::fill(theme::hover_fill()),
		);
	}
	painter.draw(
		canvas,
		label,
		face.with_inset((4.0, 0.0)),
		Look::new(
			(cell.height() * 0.38).min(14.0),
			if selected {
				theme::table()
			} else if hover {
				theme::ink()
			} else {
				theme::ink_card()
			},
		)
		.bold()
		.center(),
	);
}

/// A page's tab: its label, and under the one selected a bar of the frame's metal.
pub fn tab(painter: &Text, canvas: &Canvas, rect: Rect, label: &str, selected: bool, hover: bool) {
	if hover && !selected {
		crate::draw::shape(
			canvas,
			paint::rounded(rect.with_inset((2.0, 4.0)), theme::RADIUS_BUTTON_SMALL),
			&paint::fill(theme::hover_fill()),
		);
	}
	painter.draw(
		canvas,
		label,
		rect,
		Look::new(
			(rect.height() * 0.4).min(16.0),
			if selected || hover {
				theme::ink()
			} else {
				theme::ink_muted()
			},
		)
		.bold()
		.center(),
	);
	if selected {
		let bar = Rect::from_xywh(
			rect.left + 10.0,
			rect.bottom - 3.0,
			rect.width() - 20.0,
			3.0,
		);
		crate::draw::shape(
			canvas,
			paint::rounded(bar, 1.5),
			&paint::fill(theme::frame().with_a(255)),
		);
	}
}

/// The line a row of tabs stands on.
pub fn tab_rail(canvas: &Canvas, rect: Rect) {
	canvas.draw_line(
		(rect.left, rect.bottom - 0.5),
		(rect.right, rect.bottom - 0.5),
		&paint::stroke(theme::line_soft(), theme::LINE_HAIR_W),
	);
}

/// A label chip over art: dark glass with upper-case text, anchored at its left (or, with
/// `right`, its right) top corner, at `scale` times its size; returns its rect.
#[allow(clippy::too_many_arguments)]
pub fn glass_chip(
	painter: &Text,
	canvas: &Canvas,
	text: &str,
	at: Point,
	right: bool,
	ink: Color,
	scale: f32,
) -> Rect {
	let size = 10.5 * scale;
	let width = glass_chip_width(painter, text, scale);
	let left = if right { at.x - width } else { at.x };
	let pill = Rect::from_xywh(left, at.y, width, 20.0 * scale);
	crate::draw::shape(
		canvas,
		paint::rounded(pill, 10.0 * scale),
		&paint::fill(theme::glass()),
	);
	painter.label(
		canvas,
		text,
		pill.left + 8.0 * scale,
		pill.center_y() + 4.0 * scale,
		size,
		ink,
	);
	pill
}

/// A [`glass_chip`] centered under `top` (a word on the edge of a card).
pub fn glass_chip_centered(
	painter: &Text,
	canvas: &Canvas,
	text: &str,
	top: Point,
	ink: Color,
	scale: f32,
) -> Rect {
	let left = top.x - glass_chip_width(painter, text, scale) / 2.0;
	let at = Point::new(left, top.y);
	glass_chip(painter, canvas, text, at, false, ink, scale)
}

/// The width `glass_chip` takes for `text` at `scale`.
pub fn glass_chip_width(painter: &Text, text: &str, scale: f32) -> f32 {
	painter.label_width(text, 10.5 * scale) + 16.0 * scale
}

/// A count on dark glass ("3" copies in a deck list), centered in `rect`.
pub fn count_pill(painter: &Text, canvas: &Canvas, rect: Rect, text: &str) {
	crate::draw::shape(
		canvas,
		paint::rounded(rect, 5.0),
		&paint::fill(theme::glass()),
	);
	painter.draw(
		canvas,
		text,
		rect,
		Look::new(theme::TEXT_BODY, theme::ink()).bold().center(),
	);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_centered_chip_is_as_far_from_both_sides() {
		let text = Text::new();
		let mut surface = skia_safe::surfaces::raster_n32_premul((200, 60)).expect("a surface");
		let (top, ink) = (Point::new(100.0, 10.0), Color::WHITE);
		for (words, scale) in [("Lag", 0.9), ("Taken back", 1.0)] {
			let chip = glass_chip_centered(&text, surface.canvas(), words, top, ink, scale);
			assert!((chip.center_x() - top.x).abs() < 0.01 && chip.top == top.y);
			assert_eq!(chip.width(), glass_chip_width(&text, words, scale));
		}
	}
}
