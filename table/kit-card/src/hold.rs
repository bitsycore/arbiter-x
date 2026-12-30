//! A card held by the pointer and the places it may be dropped. The game makes a [`Hold`]
//! on a press with the drops its rules allow, each carrying what the drop means to it (`T`);
//! this keeps where the card is, says which drop is under the pointer, and draws the lot:
//! the drops' borders, the places that refuse the card, the aiming arrow, the words beside
//! the pointer. The card's face is the game's to draw, at [`Hold::rect`].

use arbiter_x_kit::draw::{fill, round, rounded, stroke, with_alpha};
use arbiter_x_kit::text::Text;
use arbiter_x_kit::{theme, ui};
use skia_safe::{Canvas, Contains, Point, Rect};

use crate::fx::{arrow, lock};
use crate::looks;

/// How far the pointer moves before a press becomes a drag.
pub const DRAG_START: f32 = 6.0;
/// How far a card picked up by a tap stands above its place (`Hold::tapped`).
pub const TAP_LIFT: f32 = 18.0;

/// How far a card that aims stands above its place in the hand, and how much larger: little,
/// so it does not stand on the table's cards just above the hand.
const AIM_LIFT: f32 = 14.0;
const AIM_GROWN: f32 = 1.08;

/// How much of an aiming card shows where it stands on its target.
const SEEN_THROUGH: f32 = 0.3;

/// A place a held card may be dropped.
#[derive(Debug, Clone)]
pub struct Drop<T> {
	pub rect: Rect,
	/// Where the card will stand once there.
	pub ghost: Option<Rect>,
	/// The place is a card: its mark has a card's round corners.
	pub card: bool,
	/// What dropping it there means to the game.
	pub what: T,
}

impl<T> Drop<T> {
	/// A drop at `rect` that means `what`.
	pub const fn on(rect: Rect, what: T) -> Drop<T> {
		Drop {
			rect,
			ghost: None,
			card: false,
			what,
		}
	}

	/// The place is a card itself.
	pub const fn on_card(rect: Rect, what: T) -> Drop<T> {
		Drop {
			rect,
			ghost: None,
			card: true,
			what,
		}
	}

	/// Where the card will stand once there (none: no ghost is shown).
	pub fn ghost(mut self, ghost: Option<Rect>) -> Drop<T> {
		self.ghost = ghost;
		self
	}
}

/// A card held by the pointer.
#[derive(Debug, Clone)]
pub struct Hold<T> {
	/// Where the card was picked up from.
	pub home: Rect,
	grab: Point,
	start: Point,
	pub at: Point,
	/// The pointer has moved far enough: the card follows it.
	pub active: bool,
	/// A targeted play: the card waits above the hand and an arrow aims.
	pub aim: bool,
	pub targets: Vec<Drop<T>>,
	/// Places that refuse the card, and why in a few words ("No units here").
	pub refused: Vec<(Rect, String)>,
	/// Above this line a targeted play stops following the pointer (the hand's top).
	pub hand_top: f32,
	/// Picked up by a tap: it waits lifted in its place, its drops lit, until a tap on one
	/// puts it there or a tap elsewhere puts it back.
	pub tapped: bool,
	/// Picked up by a tap, and the pointer has not moved since: it is over nothing yet.
	parked: bool,
}

impl<T> Hold<T> {
	/// A card at `home` pressed at `point`; it follows the pointer once that has moved.
	pub fn new(home: Rect, point: Point, targets: Vec<Drop<T>>) -> Hold<T> {
		Hold {
			home,
			grab: Point::new(point.x - home.left, point.y - home.top),
			start: point,
			at: point,
			active: false,
			aim: false,
			targets,
			refused: Vec::new(),
			hand_top: f32::MAX,
			tapped: false,
			parked: false,
		}
	}

	/// A targeted play (`aim`): the card waits above the hand and an arrow aims.
	pub fn aimed(mut self, aim: bool) -> Hold<T> {
		self.aim = aim;
		self
	}

	/// The places that refuse the card, each with why in a few words.
	pub fn refusing(mut self, refused: Vec<(Rect, String)>) -> Hold<T> {
		self.refused = refused;
		self
	}

	/// The line above which a targeted play stops following the pointer (the hand's top).
	pub fn above(mut self, hand_top: f32) -> Hold<T> {
		self.hand_top = hand_top;
		self
	}

	/// The pointer moved. True when this move made the press a drag.
	pub fn move_to(&mut self, point: Point) -> bool {
		self.parked &= point == self.at;
		self.at = point;
		let moved = (point.x - self.start.x).hypot(point.y - self.start.y);
		let started = moved > DRAG_START && !self.active;
		self.active |= started;
		started
	}

	/// Picked up by a tap instead of a drag: lifted in its place, its drops lit.
	pub fn tap(&mut self) {
		self.active = true;
		self.tapped = true;
		self.at = self.start;
		self.parked = true;
	}

	/// Where the pointer is, once it is somewhere: a card just picked up by a tap stands on
	/// its own place, which is not the pointer choosing it.
	fn pointer(&self) -> Option<Point> {
		(!self.parked).then_some(self.at)
	}

	/// The target under the point: the smallest one (a unit inside a place wins).
	pub fn target_at(&self, point: Point) -> Option<&Drop<T>> {
		self.targets
			.iter()
			.filter(|target| target.rect.contains(point))
			.min_by(|a, b| {
				(a.rect.width() * a.rect.height()).total_cmp(&(b.rect.width() * b.rect.height()))
			})
	}

	/// The target under the pointer (none for a card picked up by a tap until the pointer
	/// moves).
	pub fn over(&self) -> Option<&Drop<T>> {
		self.target_at(self.pointer()?)
	}

	/// Why the place under the pointer refuses the card, when no target is there.
	pub fn refusal(&self) -> Option<&str> {
		let at = self.pointer()?;
		if self.over().is_some() {
			return None;
		}
		self.refused
			.iter()
			.find(|(rect, _)| rect.contains(at))
			.map(|(_, why)| why.as_str())
	}

	/// A targeted play held above the hand: the card waits and an arrow aims.
	pub fn aiming(&self) -> bool {
		self.aim && !self.tapped && self.at.y < self.hand_top
	}

	/// Where the held card is drawn.
	pub fn rect(&self) -> Rect {
		if self.tapped {
			return self.home.with_offset((0.0, -TAP_LIFT));
		}
		if self.aiming() {
			let lifted = self.home.with_offset((0.0, -AIM_LIFT));
			let (w, h) = (lifted.width() * AIM_GROWN, lifted.height() * AIM_GROWN);
			return Rect::from_xywh(
				lifted.center_x() - w / 2.0,
				lifted.center_y() - h / 2.0,
				w,
				h,
			);
		}
		Rect::from_xywh(
			self.at.x - self.grab.x,
			self.at.y - self.grab.y,
			self.home.width(),
			self.home.height(),
		)
	}

	// ==================
	// MARK: Drawing
	// ==================

	/// Where the card can go and where it cannot: a dashed accent border on each drop, solid
	/// under the pointer; a red one on each place that refuses it.
	pub fn draw_drops(&self, canvas: &Canvas) {
		let over = self.over();
		let refusing = self.refusal().is_some();
		for target in &self.targets {
			let hovered = over.is_some_and(|over| std::ptr::eq(over, target));
			let shape = rounded(
				target.rect.with_outset((3.0, 3.0)),
				crate::sizes::RADIUS_MAT,
			);
			let mark = || {
				if hovered {
					let light = fill(with_alpha(theme::accent(), 0.08));
					arbiter_x_kit::draw::shape(canvas, shape, &light);
					arbiter_x_kit::draw::shape(canvas, shape, &stroke(theme::accent(), 2.5));
				} else {
					arbiter_x_kit::draw::shape(canvas, shape, &ui::dashed(theme::accent(), 1.5));
				}
			};
			if target.card { round(mark) } else { mark() }
		}
		for (rect, _) in &self.refused {
			let shape = rounded(rect.with_outset((3.0, 3.0)), crate::sizes::RADIUS_MAT);
			if refusing && rect.contains(self.at) {
				arbiter_x_kit::draw::shape(canvas, shape, &fill(with_alpha(theme::damage(), 0.10)));
				arbiter_x_kit::draw::shape(canvas, shape, &stroke(theme::damage(), 2.5));
			} else {
				arbiter_x_kit::draw::shape(canvas, shape, &ui::dashed(theme::damage(), 1.5));
			}
		}
	}

	/// The card as it will stand in the drop under the pointer: `face` draws it there, faint,
	/// inside a dashed frame.
	pub fn draw_ghost(&self, canvas: &Canvas, face: impl FnOnce(&Canvas, Rect)) {
		let Some(ghost) = self.over().and_then(|target| target.ghost) else {
			return;
		};
		canvas.save_layer_alpha_f(ghost.with_outset((20.0, 20.0)), 0.55);
		face(canvas, ghost);
		canvas.restore();
		let frame = rounded(
			ghost.with_outset((3.0, 3.0)),
			crate::sizes::RADIUS_CARD_SMALL + 3.0,
		);
		let line = ui::dashed(theme::accent(), 2.0);
		round(|| arbiter_x_kit::draw::shape(canvas, frame, &line));
	}

	/// A card that waits while it aims lets the table show through it where it stands on
	/// what it aims at, or under the pointer.
	fn in_the_way(&self) -> bool {
		let card = self.rect();
		self.aiming()
			&& (card.contains(self.at)
				|| self
					.over()
					.is_some_and(|target| target.rect.intersects(card)))
	}

	/// The held card: its shadow, then `face` draws the card at [`Hold::rect`], then the
	/// aiming arrow over it and the lock around its target. An aiming card that stands on
	/// its target is drawn faint.
	pub fn draw_card(&self, canvas: &Canvas, face: impl FnOnce(&Canvas, Rect)) {
		let over = self.over();
		let card = self.rect();
		let faint = self.in_the_way();
		if faint {
			canvas.save_layer_alpha_f(card.with_outset((16.0, 16.0)), SEEN_THROUGH);
		}
		let shade = rounded(card.with_offset((6.0, 8.0)), 8.0);
		round(|| arbiter_x_kit::draw::shape(canvas, shade, &fill(crate::theme::SHADE_HELD)));
		face(canvas, card);
		if faint {
			canvas.restore();
		}
		if self.aiming() {
			let from = Point::new(card.center_x(), card.top + 6.0);
			let color = if over.is_some() {
				theme::accent()
			} else {
				with_alpha(theme::accent(), 0.6)
			};
			if let Some(target) = over {
				lock(canvas, target.rect, color);
			}
			arrow(canvas, from, self.at, color);
		}
	}

	/// What the drop under the pointer does (`label` says it), or why the place refuses the
	/// card, in a chip beside the card; the table is `width` wide.
	pub fn draw_label<S: AsRef<str>>(
		&self,
		text: &Text,
		canvas: &Canvas,
		width: f32,
		label: impl FnOnce(&Drop<T>) -> S,
	) {
		let over = self.over();
		let said;
		let words = match (over, self.refusal()) {
			(Some(target), _) => {
				said = label(target);
				said.as_ref()
			}
			(None, Some(why)) => why,
			(None, None) => return,
		};
		let card = self.rect();
		let chip = text.look_width(words, looks::drop().size(theme::TEXT_STRONG)) + 24.0;
		let (anchor, top) = match over.filter(|_| self.aiming()) {
			Some(target) => (target.rect.center_x(), target.rect.top - 36.0),
			None => (card.center_x(), card.top - 36.0),
		};
		// Kept on the table, even where the chip is wider than it.
		let left = (anchor - chip / 2.0).min(width - chip - 8.0).max(8.0);
		let at = Rect::from_xywh(left, top.max(4.0), chip, 28.0);
		let look = if over.is_some() {
			looks::drop()
		} else {
			looks::refusal()
		};
		ui::label_box(text, canvas, at, words, look);
		let edge = if over.is_some() {
			theme::accent()
		} else {
			theme::damage()
		};
		arbiter_x_kit::draw::shape(
			canvas,
			rounded(at, theme::RADIUS_BUTTON_SMALL),
			&stroke(with_alpha(edge, 0.8), 1.5),
		);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn hold() -> Hold<&'static str> {
		let place = Drop {
			rect: Rect::from_xywh(0.0, 0.0, 400.0, 200.0),
			ghost: None,
			card: false,
			what: "place",
		};
		let unit = Drop {
			rect: Rect::from_xywh(100.0, 50.0, 80.0, 110.0),
			ghost: None,
			card: false,
			what: "unit",
		};
		let home = Rect::from_xywh(200.0, 700.0, 100.0, 140.0);
		Hold::new(home, Point::new(210.0, 720.0), vec![place, unit])
	}

	#[test]
	fn a_press_becomes_a_drag_once_it_moves() {
		let mut hold = hold();
		assert!(!hold.move_to(Point::new(212.0, 721.0)));
		assert!(!hold.active);
		assert_eq!(hold.rect(), hold.home.with_offset((2.0, 1.0)));
		assert!(hold.move_to(Point::new(230.0, 700.0)));
		assert!(!hold.move_to(Point::new(240.0, 690.0)), "it starts once");
		assert!(hold.active);
	}

	#[test]
	fn the_smallest_target_wins() {
		let hold = hold();
		let what = |x, y| hold.target_at(Point::new(x, y)).map(|target| target.what);
		assert_eq!(what(120.0, 60.0), Some("unit"));
		assert_eq!(what(20.0, 20.0), Some("place"));
		assert_eq!(what(500.0, 500.0), None);
	}

	#[test]
	fn an_aimed_card_waits_above_the_hand() {
		let mut hold = hold();
		hold.aim = true;
		hold.hand_top = 600.0;
		hold.move_to(Point::new(210.0, 650.0));
		assert!(!hold.aiming(), "still over the hand");
		hold.move_to(Point::new(120.0, 100.0));
		assert!(hold.aiming());
		assert!(hold.rect().center_y() > 600.0, "the card stays by the hand");
		assert!(!hold.in_the_way());
		hold.targets
			.push(Drop::on(Rect::from_xywh(190.0, 580.0, 80.0, 110.0), "near"));
		hold.move_to(Point::new(200.0, 590.0));
		assert!(hold.in_the_way(), "it stands on what it aims at");
		hold.refused
			.push((Rect::from_xywh(450.0, 0.0, 100.0, 100.0), "No".into()));
		hold.move_to(Point::new(460.0, 10.0));
		assert_eq!(hold.refusal(), Some("No"));
	}

	#[test]
	fn a_tapped_card_is_lifted_in_place() {
		let mut hold = hold();
		hold.tap();
		assert!(hold.active && !hold.aiming());
		assert_eq!(hold.rect(), hold.home.with_offset((0.0, -TAP_LIFT)));
	}

	#[test]
	fn a_tapped_card_is_over_nothing_until_the_pointer_moves() {
		let mut hold = hold();
		// A drop that covers the card's own place.
		hold.targets.push(Drop::on(hold.home, "home"));
		hold.tap();
		assert!(hold.over().is_none());
		hold.move_to(Point::new(210.0, 720.0));
		assert!(hold.over().is_none(), "the pointer is where it was");
		hold.move_to(Point::new(211.0, 720.0));
		assert_eq!(hold.over().map(|target| target.what), Some("home"));
		assert!(
			hold.target_at(hold.at).is_some(),
			"a press there still drops it"
		);
	}
}
