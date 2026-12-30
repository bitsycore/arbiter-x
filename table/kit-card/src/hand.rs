//! A hand of cards on a wide table: a gentle fan, and the card under the pointer lifted out
//! of it, straight and a little larger. A table turns the canvas with [`turn`] before it
//! draws each hand card in its plain rect; presses keep using the plain rects. [`Hand`] says
//! how each card stands, which is drawn last and which is faint; [`row`] lines cards up.

use arbiter_x_kit::draw::{round, rounded, shadow};
use skia_safe::{Canvas, Rect};

/// How a hand card stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pose {
	/// In the fan: its place among `count` cards.
	Fan { index: usize, count: usize },
	/// Under the pointer: out of the fan, straight and larger. Draw it last, over the others.
	Lifted,
	/// As its rect says (a narrow window, a hand a card is being dragged over).
	Flat,
}

/// How faint a card held by the pointer is where it was picked up.
pub const HELD_ALPHA: f32 = 0.3;

/// How a table's hand is drawn this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hand<K> {
	/// The hand is a fan (a wide window, nothing held).
	pub fan: bool,
	/// The hand card under the pointer, out of the fan.
	pub lifted: Option<K>,
	/// The card the pointer drags, from the hand or anywhere on the table: faint in its place.
	pub held: Option<K>,
}

impl<K: Copy + PartialEq> Hand<K> {
	/// How the hand card `key` stands, the `index`th of `count`.
	pub fn pose(&self, key: K, index: usize, count: usize) -> Pose {
		if self.lifted == Some(key) {
			Pose::Lifted
		} else if self.fan {
			Pose::Fan { index, count }
		} else {
			Pose::Flat
		}
	}

	/// What a table draws, in its order, but the lifted card last: over its neighbors.
	pub fn order<'a, T>(
		&self,
		items: &'a [T],
		key: impl Fn(&T) -> K,
	) -> impl Iterator<Item = &'a T> {
		let lifted = self.lifted;
		let last = items.iter().find(|item| Some(key(item)) == lifted);
		items
			.iter()
			.filter(move |item| Some(key(item)) != lifted)
			.chain(last)
	}

	/// A card's opacity: `fading` while it fades in (`Moves::alpha`), faint when held.
	pub fn alpha(&self, key: K, fading: f32) -> f32 {
		if fading < 1.0 {
			fading
		} else if self.held == Some(key) {
			HELD_ALPHA
		} else {
			1.0
		}
	}
}

/// Slots of the given widths in a row centered in `area`, a `gap` apart, overlapping where
/// they do not fit.
pub fn row(area: Rect, widths: &[f32], height: f32, gap: f32) -> Vec<Rect> {
	let Some(&last) = widths.last() else {
		return Vec::new();
	};
	let needed: f32 = widths.iter().sum::<f32>() + gap * (widths.len() - 1) as f32;
	let squeeze = if needed <= area.width() || widths.len() == 1 {
		1.0
	} else {
		((area.width() - last) / (needed - last)).max(0.1)
	};
	let total = (needed - last) * squeeze + last;
	let mut left = area.center_x() - total.min(needed) / 2.0;
	let top = area.center_y() - height / 2.0;
	widths
		.iter()
		.map(|width| {
			let rect = Rect::from_xywh(left, top, *width, height);
			left += (width + gap) * squeeze;
			rect
		})
		.collect()
}

/// The least gap between the cards of a [`fit_row`].
const TIGHT_GAP: f32 = 4.0;

/// How a [`row`] fits in `width` with no card over another: its height, from `height` down to
/// `least`, and its gap. The gap closes first, then the cards shrink; `widths_at` gives their
/// widths at a height. At `least` they may still overlap.
pub fn fit_row(
	width: f32,
	height: f32,
	least: f32,
	gap: f32,
	widths_at: impl Fn(f32) -> Vec<f32>,
) -> (f32, f32) {
	let mut fit = height;
	loop {
		let widths = widths_at(fit);
		let gaps = widths.len().saturating_sub(1) as f32;
		let free = width - widths.iter().sum::<f32>();
		if free >= gaps * TIGHT_GAP {
			return (fit, gap.min(free / gaps.max(1.0)));
		}
		if fit <= least {
			return (fit, TIGHT_GAP);
		}
		fit = (fit - 1.0).max(least);
	}
}

/// `count` slots of one size in a [`row`].
pub fn even_row(area: Rect, count: usize, width: f32, height: f32, gap: f32) -> Vec<Rect> {
	row(area, &vec![width; count], height, gap)
}

/// A card's place in the fan: how far it drops and how much it turns (degrees), from the
/// theme's five-card fan, spread over any number of cards; fewer than five open it less.
pub fn fan_slot(index: usize, count: usize) -> (f32, f32) {
	if count < 2 {
		return (0.0, 0.0);
	}
	let open = count.min(5) as f32 / 5.0;
	// From -2 (leftmost) to 2 (rightmost), as the theme's five positions.
	let t = ((index as f32 / (count - 1) as f32) * 4.0 - 2.0) * open;
	let offset = 0.75 * t * t + 2.75 * t.abs();
	let degrees = crate::sizes::HAND_FAN_MAX_DEG / 2.0 * t;
	(offset, degrees)
}

/// Turns the canvas for a hand card drawn at `rect`. The caller saves and restores it.
pub fn turn(canvas: &Canvas, rect: Rect, pose: Pose) {
	match pose {
		Pose::Lifted => {
			let center = rect.center();
			canvas.translate((0.0, -crate::sizes::HOVER_LIFT));
			canvas.scale((crate::sizes::HOVER_SCALE, crate::sizes::HOVER_SCALE));
			canvas.translate((
				center.x / crate::sizes::HOVER_SCALE - center.x,
				center.y / crate::sizes::HOVER_SCALE - center.y,
			));
		}
		Pose::Fan { index, count } => {
			let (offset, degrees) = fan_slot(index, count);
			canvas.translate((0.0, offset));
			canvas.rotate(degrees, Some(rect.center()));
		}
		Pose::Flat => {}
	}
}

/// The shadow under a lifted card (after [`turn`], before the card).
pub fn lifted_shadow(canvas: &Canvas, rect: Rect) {
	let shape = rounded(rect, crate::sizes::RADIUS_CARD_HAND);
	let alpha = crate::theme::SHADOW_HOVER.a() as f32 / 255.0;
	round(|| shadow(canvas, shape, 22.0, 16.0, alpha));
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_fan_is_even_and_its_middle_stands_straight() {
		assert_eq!(fan_slot(0, 1), (0.0, 0.0));
		assert_eq!(fan_slot(2, 5), (0.0, 0.0));
		let (left, right) = (fan_slot(0, 7), fan_slot(6, 7));
		assert_eq!(left.0, right.0);
		assert_eq!(left.1, -right.1);
		assert!(
			left.1 < 0.0 && left.0 > 0.0,
			"the ends drop and lean outward"
		);
	}

	#[test]
	fn a_hand_card_is_lifted_in_the_fan_or_flat() {
		let hand = Hand {
			fan: true,
			lifted: Some(7),
			held: None,
		};
		assert_eq!(hand.pose(7, 1, 3), Pose::Lifted);
		assert_eq!(hand.pose(8, 2, 3), Pose::Fan { index: 2, count: 3 });
		let flat = Hand { fan: false, ..hand };
		assert_eq!(flat.pose(8, 2, 3), Pose::Flat);
		assert_eq!(flat.pose(7, 1, 3), Pose::Lifted);
	}

	#[test]
	fn the_lifted_card_is_drawn_last_and_once() {
		let mut hand = Hand {
			fan: true,
			lifted: Some(2),
			held: None,
		};
		let order = |hand: &Hand<u8>| -> Vec<u8> {
			hand.order(&[1, 2, 3, 2], |key| *key).copied().collect()
		};
		assert_eq!(order(&hand), [1, 3, 2]);
		hand.lifted = Some(9);
		assert_eq!(order(&hand), [1, 2, 3, 2], "not on the table: as given");
		hand.lifted = None;
		assert_eq!(order(&hand), [1, 2, 3, 2]);
	}

	#[test]
	fn a_held_card_is_faint_unless_it_still_fades_in() {
		let hand = Hand {
			fan: false,
			lifted: None,
			held: Some(4),
		};
		assert_eq!(hand.alpha(4, 1.0), HELD_ALPHA);
		assert_eq!(hand.alpha(4, 0.1), 0.1);
		assert_eq!(hand.alpha(5, 1.0), 1.0);
		assert_eq!(hand.alpha(5, 0.6), 0.6);
	}

	#[test]
	fn a_row_is_centered_and_overlaps_where_it_does_not_fit() {
		let area = Rect::from_xywh(100.0, 20.0, 400.0, 60.0);
		assert!(row(area, &[], 50.0, 10.0).is_empty());
		let fits = even_row(area, 3, 50.0, 50.0, 10.0);
		assert_eq!(fits[0], Rect::from_xywh(215.0, 25.0, 50.0, 50.0));
		assert_eq!(fits[1].left, 275.0);
		assert_eq!(fits[2].right, 385.0);
		let tight = even_row(area, 11, 50.0, 50.0, 10.0);
		assert_eq!(tight[0].left, 100.0);
		assert!((tight[10].right - 500.0).abs() < 0.01);
		assert!((tight[1].left - 135.0).abs() < 0.01, "each a step of 35");
		let mixed = row(area, &[100.0, 50.0], 50.0, 10.0);
		assert_eq!((mixed[0].left, mixed[1].left), (220.0, 330.0));
		// Far too many: they overlap by nine tenths at most, and run past the area.
		let crowd = even_row(area, 200, 50.0, 50.0, 10.0);
		assert!((crowd[1].left - crowd[0].left - 6.0).abs() < 0.01);
	}

	#[test]
	fn a_crowded_row_closes_its_gap_then_shrinks() {
		let fit = |count: usize, width: f32| {
			fit_row(width, 100.0, 60.0, 10.0, |height| vec![height * 0.5; count])
		};
		assert_eq!(fit(0, 100.0), (100.0, 10.0));
		assert_eq!(fit(3, 170.0), (100.0, 10.0), "as it is");
		assert_eq!(fit(3, 160.0), (100.0, 5.0), "a smaller gap");
		let (height, gap) = fit(3, 140.0);
		assert!(height < 100.0 && 3.0 * height * 0.5 + 2.0 * gap <= 140.0);
		assert_eq!(fit(9, 140.0), (60.0, 4.0), "the least size: they overlap");
	}

	#[test]
	fn a_few_cards_fan_less() {
		let (two, three, five) = (fan_slot(1, 2), fan_slot(2, 3), fan_slot(4, 5));
		assert!(two.1 > 0.0 && two.1 < three.1 && three.1 < five.1);
		assert!(two.0 < three.0 && three.0 < five.0);
		assert_eq!(fan_slot(6, 7), five, "five and more open it whole");
	}
}
