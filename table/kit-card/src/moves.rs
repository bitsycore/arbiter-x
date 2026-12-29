//! Cards gliding to their new places. After a change, a table gives [`Moves::follow`] where
//! each card was and where each one is now: a card that moved glides there, a card that
//! changed zones (a new key for the same card) glides from where it left, and a new card
//! fades in. While it lasts, [`Moves::rect`] and [`Moves::alpha`] say how a card is drawn.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::Duration;

use arbiter_x_kit::time::Instant;
use skia_safe::Rect;

/// How long a card takes to reach its place.
pub const TIME: Duration = Duration::from_millis(260);

struct Tween {
	from: Rect,
	start: Instant,
	fade: bool,
}

/// The cards on their way, by the key a table gives each of its elements.
pub struct Moves<K> {
	tweens: HashMap<K, Tween>,
}

impl<K> Default for Moves<K> {
	fn default() -> Self {
		Moves {
			tweens: HashMap::new(),
		}
	}
}

impl<K: Copy + Eq + Hash> Moves<K> {
	pub fn clear(&mut self) {
		self.tweens.clear();
	}

	/// The element glides to its place from `from`.
	pub fn glide(&mut self, key: K, from: Rect) {
		self.start(key, from, false);
	}

	/// The element is at its place, with nothing on its way (something else shows it coming:
	/// a card flying to where it lands).
	pub fn rest(&mut self, key: K) {
		self.tweens.remove(&key);
	}

	/// The element fades in where it is.
	pub fn fade_in(&mut self, key: K) {
		self.start(key, Rect::new_empty(), true);
	}

	/// Forgets what has arrived.
	pub fn prune(&mut self) {
		self.tweens.retain(|_, tween| tween.start.elapsed() < TIME);
	}

	fn start(&mut self, key: K, from: Rect, fade: bool) {
		// The list holds only what is on its way.
		self.prune();
		self.tweens.insert(
			key,
			Tween {
				from,
				start: Instant::now(),
				fade,
			},
		);
	}

	/// Starts what a change asks for. `old`: each element before it, where it was drawn and
	/// its card (`C`, what tells a card from another: none for a card not seen). `new`: each
	/// element after it, in its place. `dropped`: a card the player just let go and where,
	/// which glides from there.
	pub fn follow<C: PartialEq>(
		&mut self,
		old: &HashMap<K, (Rect, Option<C>)>,
		new: &[(K, Rect, Option<C>)],
		dropped: Option<(C, Rect)>,
	) {
		let mut vanished: Vec<(Rect, &C)> = old
			.iter()
			.filter(|(key, _)| !new.iter().any(|(other, ..)| other == *key))
			.filter_map(|(_, (rect, card))| card.as_ref().map(|card| (*rect, card)))
			.collect();
		for (key, rect, card) in new {
			if let Some((held, from)) = &dropped
				&& card.as_ref() == Some(held)
				&& !old.contains_key(key)
			{
				self.glide(*key, *from);
				continue;
			}
			if let Some((before, _)) = old.get(key) {
				if before != rect {
					self.glide(*key, *before);
				}
				continue;
			}
			// A card that changed zones is a new element: the same card, from where it left
			// (of two alike that left, the nearest one).
			let far = |from: &Rect| {
				(from.center_x() - rect.center_x()).hypot(from.center_y() - rect.center_y())
			};
			let left = card.as_ref().and_then(|card| {
				vanished
					.iter()
					.enumerate()
					.filter(|(_, (_, gone))| *gone == card)
					.min_by(|(_, (a, _)), (_, (b, _))| {
						far(a)
							.total_cmp(&far(b))
							.then(a.left.total_cmp(&b.left))
							.then(a.top.total_cmp(&b.top))
					})
					.map(|(position, _)| position)
			});
			match left {
				Some(position) => {
					let (from, _) = vanished.remove(position);
					self.glide(*key, from);
				}
				None => self.fade_in(*key),
			}
		}
	}

	/// How far along the element is (0 to 1, eased) and whether it fades in; none at rest.
	pub fn progress(&self, key: K) -> Option<(f32, bool)> {
		let tween = self.tweens.get(&key)?;
		let t = tween.start.elapsed().as_secs_f32() / TIME.as_secs_f32();
		(t < 1.0).then(|| (1.0 - (1.0 - t).powi(3), tween.fade))
	}

	/// Where the element is drawn now, `rest` being its place.
	pub fn rect(&self, key: K, rest: Rect) -> Rect {
		let Some(tween) = self.tweens.get(&key).filter(|tween| !tween.fade) else {
			return rest;
		};
		match self.progress(key) {
			Some((t, _)) => Rect::from_ltrb(
				tween.from.left + (rest.left - tween.from.left) * t,
				tween.from.top + (rest.top - tween.from.top) * t,
				tween.from.right + (rest.right - tween.from.right) * t,
				tween.from.bottom + (rest.bottom - tween.from.bottom) * t,
			),
			None => rest,
		}
	}

	/// The element's opacity: less than 1 while it fades in.
	pub fn alpha(&self, key: K) -> f32 {
		match self.progress(key) {
			Some((t, true)) => t,
			_ => 1.0,
		}
	}

	/// True while a card is on its way.
	pub fn animating(&self) -> bool {
		self.tweens
			.values()
			.any(|tween| tween.start.elapsed() < TIME)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cards_glide_follow_their_card_or_fade_in() {
		let at = |x: f32| Rect::from_xywh(x, 0.0, 10.0, 10.0);
		let old = HashMap::from([
			(1, (at(0.0), Some("scout"))),
			(2, (at(100.0), Some("giant"))),
			(3, (at(200.0), Some("spark"))),
		]);
		let new = [
			(1, at(0.0), Some("scout")),
			(2, at(150.0), Some("giant")),
			(7, at(400.0), Some("spark")),
			(8, at(500.0), Some("rider")),
			(9, at(600.0), Some("insight")),
		];
		let mut moves = Moves::default();
		moves.follow(&old, &new, Some(("insight", at(900.0))));
		assert!(moves.progress(1).is_none(), "it did not move");
		assert_eq!(moves.progress(2).map(|(_, fade)| fade), Some(false));
		assert!(moves.rect(2, at(150.0)).left < 150.0, "on its way from 100");
		assert!(
			moves.rect(7, at(400.0)).left < 400.0,
			"the same card, from 200"
		);
		assert_eq!(moves.progress(8).map(|(_, fade)| fade), Some(true));
		assert!(moves.alpha(8) < 1.0);
		assert_eq!(moves.rect(8, at(500.0)), at(500.0), "a fade stays in place");
		moves.rest(7);
		assert!(moves.progress(7).is_none(), "shown another way: no glide");
		assert_eq!(moves.rect(7, at(400.0)), at(400.0));
		assert!(
			moves.rect(9, at(600.0)).left > 600.0,
			"from where it was dropped"
		);
		assert!(moves.animating());
	}

	#[test]
	fn of_two_cards_alike_that_left_the_nearest_is_followed() {
		let at = |x: f32| Rect::from_xywh(x, 0.0, 10.0, 10.0);
		let new = [(7, at(900.0), Some("scout")), (8, at(100.0), Some("scout"))];
		// Each map keeps its entries in an order of its own.
		for _ in 0..8 {
			let old = HashMap::from([
				(1, (at(0.0), Some("scout"))),
				(2, (at(1000.0), Some("scout"))),
			]);
			let mut moves = Moves::default();
			moves.follow(&old, &new, None);
			assert!(moves.rect(7, at(900.0)).left > 900.0, "from 1000");
			assert!(moves.rect(8, at(100.0)).left < 100.0, "from 0");
		}
	}
}
