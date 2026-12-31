//! What moves on a table, kept together: the cards gliding to their places ([`Moves`]), those
//! that strike another and come back ([`Stage::strike`]), the
//! effects playing ([`Effects`]) and the cards not drawn until the one flying to each lands
//! ([`Waits`]). A table gives a change to [`Stage::change`] with where its cards were drawn
//! ([`Stage::drawn`]) and where they stand now, starts each flight with [`Stage::fly`], and
//! calls [`Stage::tick`] at its own tick.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::Duration;

use arbiter_x_kit::text::Text;
use skia_safe::{Canvas, Point, Rect};

use crate::fx::{Effect, Effects, FLY_TIME, Lanes, Span, Waits};
use crate::moves::Moves;

/// How long a card takes to strike another and come back, and how much of the way it goes.
pub const STRIKE_TIME: Duration = Duration::from_millis(460);
const STRIKE_REACH: f32 = 0.55;

/// `K` names a card of the table, `F` is what the game needs to draw a card's face.
pub struct Stage<K, F> {
	pub moves: Moves<K>,
	/// An effect on a card follows it where it goes.
	pub fx: Effects<F, K>,
	waits: Waits<K>,
	/// The cards that strike, each toward the middle of what it strikes.
	strikes: HashMap<K, (Span, Point)>,
}

impl<K, F> Default for Stage<K, F> {
	fn default() -> Self {
		Stage {
			moves: Moves::default(),
			fx: Effects::default(),
			waits: Waits::default(),
			strikes: HashMap::new(),
		}
	}
}

impl<K: Copy + Eq + Hash, F> Stage<K, F> {
	/// Where each card is drawn now, from where it stands, a strike left out (it is an offset
	/// that ends by itself): what [`Stage::change`] takes as the table before a change.
	pub fn drawn<C>(
		&self,
		places: impl IntoIterator<Item = (K, Rect, Option<C>)>,
	) -> HashMap<K, (Rect, Option<C>)> {
		places
			.into_iter()
			.map(|(key, rect, card)| (key, (self.moves.rect(key, rect), card)))
			.collect()
	}

	/// The glides of a change ([`Moves::follow`]).
	pub fn change<C: PartialEq>(
		&mut self,
		before: &HashMap<K, (Rect, Option<C>)>,
		after: &[(K, Rect, Option<C>)],
		dropped: Option<(C, Rect)>,
	) {
		self.moves.follow(before, after, dropped);
	}

	/// A card flies from `from` to `to`, in its turn among the flights `lanes` has seen from
	/// there to `lane`. With `key`, it flies to that card of the table: the card is not drawn
	/// until the flight lands, and does not glide or fade in meanwhile. With `source` (a
	/// pile's spot), it leaves from the middle of where that is drawn when it does, at the
	/// size of `from`. Returns how long from now it lands.
	#[allow(
		clippy::too_many_arguments,
		reason = "a flight is its two ends, each with what it follows, its lane and its card"
	)]
	pub fn fly<P: PartialEq>(
		&mut self,
		lanes: &mut Lanes<P>,
		key: Option<K>,
		source: Option<K>,
		from: Rect,
		lane: P,
		to: Rect,
		face: F,
	) -> Duration {
		let delay = lanes.delay(from, lane);
		let lands = delay + FLY_TIME;
		if let Some(key) = key {
			self.waits.wait(key, (), lands);
			self.moves.rest(key);
		}
		self.fx
			.add_between(source, key, delay, Effect::Fly(from, face), to);
		lands
	}

	/// The card strikes what is at `target` and comes back to its place.
	pub fn strike(&mut self, key: K, target: Rect) {
		(self.strikes).insert(key, (Span::now(STRIKE_TIME), target.center()));
	}

	/// Forgets what has arrived, ended or landed.
	pub fn tick(&mut self) {
		self.strikes.retain(|_, (span, _)| !span.done());
		self.moves.prune();
		self.fx.prune();
		self.waits.prune();
	}

	/// True while a card glides or an effect is playing or to play.
	pub fn animating(&self) -> bool {
		let striking = self.strikes.values().any(|(span, _)| !span.done());
		self.moves.animating() || self.fx.playing() || striking
	}

	/// Where the card is drawn now, `rest` being its place.
	pub fn rect(&self, key: K, rest: Rect) -> Rect {
		let rect = self.moves.rect(key, rest);
		let strike = self.strikes.get(&key);
		let Some((t, at)) = strike.and_then(|(span, at)| Some((span.progress()?, *at))) else {
			return rect;
		};
		// Fast there, slower back.
		let out = if t < 0.35 {
			(t / 0.35).powi(2)
		} else {
			(1.0 - (t - 0.35) / 0.65).powi(2)
		};
		let way = (at - rect.center()) * (out * STRIKE_REACH);
		rect.with_offset(way)
	}

	/// The card's opacity: less than 1 while it fades in.
	pub fn alpha(&self, key: K) -> f32 {
		self.moves.alpha(key)
	}

	/// The card flying to this one has not landed: it is not drawn yet.
	pub fn waiting(&self, key: K) -> bool {
		self.waits.waiting(&key)
	}

	pub fn clear(&mut self) {
		self.moves.clear();
		self.fx.clear();
		self.waits.clear();
		self.strikes.clear();
	}

	/// As if `by` had passed for the effects and what waits for them (tests).
	pub fn age(&mut self, by: Duration) {
		self.fx.age(by);
		self.waits.age(by);
		for (span, _) in self.strikes.values_mut() {
			span.start -= by;
		}
	}

	/// Draws the effects playing ([`Effects::draw`]). `place` gives where a card stands, or
	/// none once it has left the table: an effect on it plays where it is drawn now.
	pub fn draw(
		&self,
		text: &Text,
		canvas: &Canvas,
		place: impl Fn(&K) -> Option<Rect>,
		face: impl FnMut(&Canvas, Rect, &F),
	) {
		let drawn = |key: &K| place(key).map(|rect| self.rect(*key, rect));
		self.fx.draw(text, canvas, drawn, face);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::fx::FLY_STAGGER;

	fn at(x: f32) -> Rect {
		Rect::from_xywh(x, 0.0, 10.0, 10.0)
	}

	#[test]
	fn flights_leave_in_turn_and_their_cards_wait_for_them() {
		let mut stage: Stage<u8, ()> = Stage::default();
		let mut lanes = Lanes::default();
		let deck = at(0.0);
		assert_eq!(
			stage.fly(&mut lanes, Some(1), None, deck, "hand", at(50.0), ()),
			FLY_TIME
		);
		assert_eq!(
			stage.fly(&mut lanes, Some(2), None, deck, "hand", at(60.0), ()),
			FLY_STAGGER + FLY_TIME
		);
		assert_eq!(
			stage.fly(&mut lanes, None, None, deck, "trash", at(90.0), ()),
			FLY_TIME,
			"another way: no turn to wait"
		);
		assert_eq!(stage.fx.iter().count(), 3);
		assert!(stage.waiting(1) && stage.waiting(2) && !stage.waiting(3));
		stage.age(FLY_TIME);
		assert!(!stage.waiting(1), "the first has landed");
		assert!(stage.waiting(2), "the second left after it");
		stage.age(FLY_STAGGER);
		assert!(!stage.waiting(2));
	}

	#[test]
	fn a_card_flown_to_does_not_glide_or_fade_in() {
		let mut stage: Stage<u8, ()> = Stage::default();
		let before = stage.drawn([(1, at(0.0), Some("scout"))]);
		let after = [
			(1, at(40.0), Some("scout")),
			(2, at(80.0), Some("giant")),
			(3, at(120.0), Some("spark")),
		];
		stage.change(&before, &after, None);
		assert!(stage.rect(1, at(40.0)).left < 40.0, "it glides");
		assert!(
			stage.alpha(2) < 1.0 && stage.alpha(3) < 1.0,
			"new: they fade in"
		);
		stage.fly(
			&mut Lanes::default(),
			Some(2),
			None,
			at(0.0),
			(),
			at(80.0),
			(),
		);
		assert_eq!(stage.alpha(2), 1.0, "the flight is how it comes");
		assert!(stage.moves.progress(2).is_none());
		assert!(stage.alpha(3) < 1.0);
		// What was drawn mid-glide is where the next change starts from.
		let drawn = stage.drawn([(1, at(40.0), None::<&str>)]);
		assert!(drawn[&1].0.left < 40.0);
	}

	#[test]
	fn a_card_strikes_and_comes_back() {
		let mut stage: Stage<u8, ()> = Stage::default();
		stage.strike(1, at(100.0));
		assert!(stage.animating());
		stage.age(STRIKE_TIME.mul_f32(0.35));
		let most = stage.rect(1, at(0.0)).left;
		assert!((40.0..60.0).contains(&most), "most of the way: {most}");
		stage.age(STRIKE_TIME.mul_f32(0.4));
		assert!(stage.rect(1, at(0.0)).left < most, "on its way back");
		stage.age(STRIKE_TIME);
		assert_eq!(stage.rect(1, at(0.0)), at(0.0));
		assert!(!stage.animating());
		stage.tick();
		assert!(stage.strikes.is_empty());
	}

	/// A card that stays where it is while another change comes goes on with its strike: it
	/// neither jumps nor glides.
	#[test]
	fn a_change_in_the_middle_of_a_strike_moves_nothing() {
		let mut stage: Stage<u8, ()> = Stage::default();
		let places = [(1, at(0.0), Some("scout"))];
		stage.strike(1, at(100.0));
		stage.age(STRIKE_TIME.mul_f32(0.35));
		let before = stage.drawn(places);
		stage.change(&before, &places, None);
		assert!(!stage.moves.animating(), "it has nowhere to go");
		let now = stage.rect(1, at(0.0)).left;
		assert!((40.0..56.0).contains(&now), "where the strike is: {now}");
	}

	#[test]
	fn a_tick_forgets_what_is_over() {
		let mut stage: Stage<u8, ()> = Stage::default();
		stage.fly(
			&mut Lanes::default(),
			Some(1),
			None,
			at(0.0),
			(),
			at(50.0),
			(),
		);
		stage.fx.add(Effect::Damage(2), at(50.0));
		stage.tick();
		assert!(stage.animating() && stage.waiting(1), "nothing is over yet");
		assert_eq!(stage.fx.iter().count(), 2);
		stage.age(Duration::from_secs(5));
		assert!(!stage.animating());
		stage.tick();
		assert!(stage.fx.is_empty() && stage.waits.is_empty());
		stage.moves.glide(1, at(0.0));
		assert!(stage.animating(), "a glide alone moves the table");
		stage.clear();
		assert!(!stage.animating());
	}
}
