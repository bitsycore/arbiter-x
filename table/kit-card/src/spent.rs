//! Cards on their side, as spent ones lie on a real table: the place one takes in a row, and a
//! card drawn into it. A card that turns glides from one shape of place to the other, and how
//! far it is turned is read from that shape: nothing else says so. A card's `ratio` is its
//! width over its height, upright.

use arbiter_x_kit::draw;
use skia_safe::{Canvas, Rect};

/// What a card of `card` (width, height) takes in a row: its long side across once spent.
pub fn size(card: (f32, f32), spent: bool) -> (f32, f32) {
	if spent { (card.1, card.0) } else { card }
}

/// A card's place in its slot of a row: from the slot's left edge, on its middle.
pub fn place(slot: Rect, card: (f32, f32), spent: bool) -> Rect {
	let (width, height) = size(card, spent);
	Rect::from_xywh(slot.left, slot.center_y() - height / 2.0, width, height)
}

/// How far a card drawn into `rect` is turned: 0 upright, 1 on its side.
pub fn turn(rect: Rect, ratio: f32) -> f32 {
	let shape = rect.width() / rect.height().max(0.01);
	((shape - ratio) / (1.0 / ratio - ratio)).clamp(0.0, 1.0)
}

/// The card that fills `rect` once turned, before it is turned.
fn upright(rect: Rect, ratio: f32) -> Rect {
	let long = rect.width().max(rect.height());
	Rect::from_xywh(
		rect.center_x() - long * ratio / 2.0,
		rect.center_y() - long / 2.0,
		long * ratio,
		long,
	)
}

/// Draws a card into `rect`, turned clockwise as far as its shape says: `face` draws it in the
/// upright rect it is given.
pub fn draw(canvas: &Canvas, rect: Rect, ratio: f32, face: impl FnOnce(Rect)) {
	let turn = turn(rect, ratio);
	if turn < 0.01 {
		face(rect);
		return;
	}
	canvas.save();
	canvas.rotate(90.0 * turn, Some(rect.center()));
	face(upright(rect, ratio));
	canvas.restore();
}

/// For the marks of a card drawn into `rect` (its ring, its chips): while it is partway through
/// its turn, turns `canvas` as the card is and gives its upright rect, so they ride the card.
/// Upright or fully on its side, `rect` as it is: the ring goes round the card and a chip's text
/// stays level. The caller saves and restores `canvas`.
pub fn marks(canvas: &Canvas, rect: Rect, ratio: f32) -> Rect {
	let turn = turn(rect, ratio);
	if !(0.01..0.99).contains(&turn) {
		return rect;
	}
	canvas.rotate(90.0 * turn, Some(rect.center()));
	upright(rect, ratio)
}

/// Shades a card drawn into `rect` with `shade`, its corners of `radius`: a spent card is
/// darker, not see-through, or what is under it would show in it.
pub fn shade(canvas: &Canvas, rect: Rect, ratio: f32, radius: f32, shade: skia_safe::Color) {
	canvas.save();
	let place = marks(canvas, rect, ratio);
	draw::round(|| draw::shape(canvas, draw::rounded(place, radius), &draw::fill(shade)));
	canvas.restore();
}

#[cfg(test)]
mod tests {
	use super::*;

	const CARD: (f32, f32) = (70.0, 100.0);

	#[test]
	fn a_card_turns_as_its_place_does() {
		let slot = Rect::from_xywh(10.0, 20.0, 100.0, 100.0);
		let (up, lying) = (place(slot, CARD, false), place(slot, CARD, true));
		assert_eq!((up.width(), up.height()), CARD);
		assert_eq!((lying.width(), lying.height()), (100.0, 70.0));
		assert_eq!((lying.left, lying.center_y()), (10.0, slot.center_y()));
		assert_eq!(turn(up, 0.7), 0.0);
		assert_eq!(turn(lying, 0.7), 1.0);
		let half = Rect::from_xywh(0.0, 0.0, 85.0, 85.0);
		assert!((0.3..0.7).contains(&turn(half, 0.7)));
		let mut surface = skia_safe::surfaces::raster_n32_premul((200, 200)).unwrap();
		let canvas = surface.canvas();
		// The face is always drawn upright, at the card's own shape, and the canvas is left as
		// it was.
		for rect in [up, half, lying] {
			let before = canvas.local_to_device_as_3x3();
			draw(canvas, rect, 0.7, |face| {
				assert!((face.width() / face.height() - 0.7).abs() < 0.001);
				assert!((face.center_x() - rect.center_x()).abs() < 0.001);
			});
			assert_eq!(canvas.local_to_device_as_3x3(), before);
		}
		// At rest its marks keep its place; on its way they ride it.
		assert_eq!(marks(canvas, lying, 0.7), lying);
		assert!(marks(canvas, half, 0.7).height() > half.width() - 0.01);
	}
}
