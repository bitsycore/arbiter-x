//! Short effects on a table, and when each begins and ends: damage rises from a card as a
//! red number, a card that dies shrinks and fades under a red cross, a card flies from one
//! place to another, an arrow draws itself to a target, a word is stamped across a place,
//! something gained rises over a player's plate. A game keeps its own list of what is
//! showing (a [`Span`] each) and calls these with how far along each is. Cards flying the
//! same way leave one after the other ([`Lanes`]), and what they fly to waits ([`Waits`]).

use std::collections::HashMap;
use std::hash::Hash;
use std::time::Duration;

use arbiter_x_kit::anim::{ease_in, ease_in_out, ease_out};
use arbiter_x_kit::draw::{fade, fill, rounded, shadow, stroke, with_alpha};
use arbiter_x_kit::layout::Area;
use arbiter_x_kit::text::Text;
use arbiter_x_kit::theme;
use arbiter_x_kit::time::Instant;
use skia_safe::{Canvas, Color, Path, Point, Rect};

use crate::looks;

/// How long each effect lasts.
pub const DAMAGE_TIME: Duration = Duration::from_millis(1000);
pub const KILL_TIME: Duration = Duration::from_millis(750);
pub const AIM_TIME: Duration = Duration::from_millis(1300);
pub const FLY_TIME: Duration = Duration::from_millis(560);
pub const STAMP_TIME: Duration = Duration::from_millis(1100);
pub const GAIN_TIME: Duration = Duration::from_millis(1500);
/// Between two cards flying the same way (three draws leave one after the other).
pub const FLY_STAGGER: Duration = Duration::from_millis(110);

/// When an effect runs: from `delay` after `start`, for `time`.
#[derive(Debug, Clone, Copy)]
pub struct Span {
	pub start: Instant,
	pub delay: Duration,
	pub time: Duration,
}

impl Span {
	/// An effect that begins now.
	pub fn now(time: Duration) -> Span {
		Span::after(Duration::ZERO, time)
	}

	/// An effect that begins `delay` from now.
	pub fn after(delay: Duration, time: Duration) -> Span {
		Span {
			start: Instant::now(),
			delay,
			time,
		}
	}

	pub fn done(&self) -> bool {
		self.start.elapsed() >= self.delay + self.time
	}

	/// Whether it has not begun yet.
	pub fn waiting(&self) -> bool {
		self.start.elapsed() < self.delay
	}

	/// How long until it is over.
	pub fn left(&self) -> Duration {
		(self.delay + self.time).saturating_sub(self.start.elapsed())
	}

	/// How far along it is (0 to 1), or none before it begins or once it is over.
	pub fn progress(&self) -> Option<f32> {
		let elapsed = self.start.elapsed().checked_sub(self.delay)?;
		let t = elapsed.as_secs_f32() / self.time.as_secs_f32();
		(t < 1.0).then_some(t)
	}
}

/// One short effect of a table. `F` is what a game needs to draw a card's face (its kind, its
/// name; an `Option` when it may be a back).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect<F> {
	/// A number rising from a card.
	Damage(u32),
	/// A card that dies where it stood.
	Kill(F),
	/// An arrow from this point to the effect's place (or from what the effect comes from,
	/// where that is now: [`Effects::add_from`]).
	Aim(Point),
	/// A card flying from this rect to the effect's place (or from the middle of what the
	/// effect comes from, where that is now, at this rect's size: [`Effects::add_between`]).
	Fly(Rect, F),
	/// A word across a place.
	Stamp(&'static str),
	/// So much gained at a plate, why, and where it flies from (as an arrow's start).
	Gain(u32, &'static str, Option<Point>),
}

impl<F> Effect<F> {
	pub fn time(&self) -> Duration {
		match self {
			Effect::Damage(_) => DAMAGE_TIME,
			Effect::Kill(_) => KILL_TIME,
			Effect::Aim(_) => AIM_TIME,
			Effect::Fly(..) => FLY_TIME,
			Effect::Stamp(_) => STAMP_TIME,
			Effect::Gain(..) => GAIN_TIME,
		}
	}

	/// Its kind in a word (a stamp: its word), for a test to name.
	pub fn name(&self) -> &'static str {
		match self {
			Effect::Damage(_) => "damage",
			Effect::Kill(_) => "kill",
			Effect::Aim(_) => "aim",
			Effect::Fly(..) => "fly",
			Effect::Stamp(word) => word,
			Effect::Gain(..) => "gain",
		}
	}
}

/// An effect playing: what, where, when.
pub struct Playing<F, K = ()> {
	pub effect: Effect<F>,
	/// Where it was when it was added.
	pub rect: Rect,
	pub span: Span,
	/// What it is on, when it follows it (`Effects::draw`).
	pub on: Option<K>,
	/// What it comes from, when its start follows that (an arrow, a gain, a flight).
	pub from: Option<K>,
	/// Its text, written once.
	words: String,
}

/// The effects playing on a table. A game adds them from its events, prunes them at its
/// tick and draws them with its own card faces. `K` names what an effect may follow (a
/// card of the table), for a game that has its effects move with their cards.
pub struct Effects<F, K = ()> {
	list: Vec<Playing<F, K>>,
}

impl<F, K> Default for Effects<F, K> {
	fn default() -> Self {
		Effects { list: Vec::new() }
	}
}

impl<F, K> Effects<F, K> {
	/// `effect` at `rect`, from now.
	pub fn add(&mut self, effect: Effect<F>, rect: Rect) {
		self.add_on(None, Duration::ZERO, effect, rect);
	}

	/// `effect` on `on`, `delay` from now: it is drawn where `on` is then
	/// ([`Effects::draw`]), or at `rect` when it is no longer on the table.
	pub fn add_on(&mut self, on: Option<K>, delay: Duration, effect: Effect<F>, rect: Rect) {
		self.add_between(None, on, delay, effect, rect);
	}

	/// `effect` on `on` from now, its start (an arrow's, a gain's) at the middle of `from`
	/// wherever that is drawn then; the point the effect holds is where it starts once
	/// `from` has left the table.
	pub fn add_from(&mut self, from: Option<K>, on: Option<K>, effect: Effect<F>, rect: Rect) {
		self.add_between(from, on, Duration::ZERO, effect, rect);
	}

	/// `effect` on `on`, `delay` from now, its start (an arrow's, a gain's, a flight's) at
	/// the middle of `from` wherever that is drawn then.
	pub fn add_between(
		&mut self,
		from: Option<K>,
		on: Option<K>,
		delay: Duration,
		effect: Effect<F>,
		rect: Rect,
	) {
		let span = Span::after(delay, effect.time());
		let words = match &effect {
			Effect::Damage(amount) => damage_text(*amount),
			Effect::Stamp(word) => word.to_uppercase(),
			Effect::Gain(amount, word, _) => gain_text(*amount, word),
			Effect::Kill(_) | Effect::Aim(_) | Effect::Fly(..) => String::new(),
		};
		self.list.push(Playing {
			effect,
			rect,
			span,
			on,
			from,
			words,
		});
	}

	/// A word across `rect`. A place still stamped (a showdown, then its fight) shows this
	/// one once the one playing has ended; it takes the place of one that still waited, so a
	/// place never has more than one stamp to come.
	pub fn stamp(&mut self, word: &'static str, rect: Rect)
	where
		K: PartialEq,
	{
		self.stamp_on(None, word, rect);
	}

	/// [`Effects::stamp`] on the place `on`, which the word follows: the same place is the
	/// same `on`, wherever it is drawn (without one, the same `rect`).
	pub fn stamp_on(&mut self, on: Option<K>, word: &'static str, rect: Rect)
	where
		K: PartialEq,
	{
		let here = |playing: &Playing<F, K>| {
			matches!(playing.effect, Effect::Stamp(_))
				&& match &on {
					Some(_) => playing.on == on,
					None => playing.on.is_none() && playing.rect == rect,
				}
		};
		self.list
			.retain(|playing| !(here(playing) && playing.span.waiting()));
		let delay = self
			.list
			.iter()
			.filter(|playing| here(playing))
			.map(|playing| playing.span.left())
			.max()
			.unwrap_or(Duration::ZERO);
		self.add_on(on, delay, Effect::Stamp(word), rect);
	}

	/// Whether one is still to play or playing.
	pub fn playing(&self) -> bool {
		self.list.iter().any(|playing| !playing.span.done())
	}

	pub fn is_empty(&self) -> bool {
		self.list.is_empty()
	}

	/// Forgets those that are over.
	pub fn prune(&mut self) {
		self.list.retain(|playing| !playing.span.done());
	}

	pub fn clear(&mut self) {
		self.list.clear();
	}

	pub fn iter(&self) -> impl Iterator<Item = &Playing<F, K>> {
		self.list.iter()
	}

	/// As if `by` had passed (tests).
	pub fn age(&mut self, by: Duration) {
		for playing in &mut self.list {
			playing.span.start -= by;
		}
	}

	/// Draws those playing now; `face` draws a card of the game in a rect. An effect added
	/// on something is drawn where that is now: `place` gives its rect, or none once it has
	/// left the table (the effect then stays where it was added). What it comes from is
	/// found the same way.
	pub fn draw(
		&self,
		text: &Text,
		canvas: &Canvas,
		place: impl Fn(&K) -> Option<Rect>,
		mut face: impl FnMut(&Canvas, Rect, &F),
	) {
		for playing in &self.list {
			let Some(t) = playing.span.progress() else {
				continue;
			};
			let rect = playing.on.as_ref().and_then(&place).unwrap_or(playing.rect);
			let words = playing.words.as_str();
			let start = playing
				.from
				.as_ref()
				.and_then(&place)
				.map(|rect| rect.center());
			match &playing.effect {
				Effect::Damage(_) => damage_pill(text, canvas, rect, words, t),
				Effect::Kill(card) => {
					kill(canvas, rect, t, |canvas, rect| face(canvas, rect, card))
				}
				Effect::Aim(from) => aim(canvas, start.unwrap_or(*from), rect, t),
				Effect::Fly(from, card) => {
					let from = start.map_or(*from, |middle| {
						Rect::from_xywh(
							middle.x - from.width() / 2.0,
							middle.y - from.height() / 2.0,
							from.width(),
							from.height(),
						)
					});
					fly(canvas, from, rect, t, |canvas, rect| {
						face(canvas, rect, card)
					})
				}
				Effect::Stamp(_) => stamp_band(text, canvas, rect, words, t),
				Effect::Gain(_, _, from) => {
					gain_pill(text, canvas, rect, words, start.or(*from), t)
				}
			}
		}
	}
}

fn damage_text(amount: u32) -> String {
	format!("−{amount}")
}

fn gain_text(amount: u32, word: &str) -> String {
	if word.is_empty() {
		format!("+{amount}")
	} else {
		format!("+{amount}  {}", word.to_uppercase())
	}
}

/// Damage dealt to the card at `rect`: "−N" in a red pill that pops, rises and fades.
fn damage_pill(text: &Text, canvas: &Canvas, rect: Rect, words: &str, t: f32) {
	let rise = 34.0 * ease_out(t);
	let alpha = 1.0 - ease_in(t);
	let pop = 1.0 + 0.35 * (1.0 - (t * 6.0).min(1.0));
	let size = 22.0 * pop;
	let center = Point::new(rect.center_x(), rect.center_y() - rise);
	let width = text.width(words, size, arbiter_x_kit::text::Face::Bold) + 16.0;
	let pill = Rect::from_xywh(
		center.x - width / 2.0,
		center.y - size * 0.75,
		width,
		size * 1.5,
	);
	fade(canvas, pill.with_outset((4.0, 4.0)), alpha);
	arbiter_x_kit::draw::shape(
		canvas,
		rounded(pill, pill.height() / 2.0),
		&fill(theme::damage()),
	);
	text.draw(canvas, words, pill, looks::damage().size(size));
	canvas.restore();
}

/// A card that died where it stood (`rect`): `face` draws it, shrinking and fading, tinted
/// red, under a cross.
fn kill(canvas: &Canvas, rect: Rect, t: f32, face: impl FnOnce(&Canvas, Rect)) {
	let scale = 1.0 - 0.35 * ease_in(t);
	let alpha = 1.0 - t;
	let rect = Rect::from_xywh(
		rect.center_x() - rect.width() * scale / 2.0,
		rect.center_y() - rect.height() * scale / 2.0 + 10.0 * t,
		rect.width() * scale,
		rect.height() * scale,
	);
	fade(canvas, rect.with_outset((12.0, 12.0)), alpha);
	face(canvas, rect);
	arbiter_x_kit::draw::shape(
		canvas,
		rounded(rect, 6.0),
		&fill(with_alpha(theme::damage(), 0.45)),
	);
	let arm = rect.width().min(rect.height()) * 0.32 * (0.6 + 0.4 * (t * 4.0).min(1.0));
	let c = rect.center();
	for stroke in [
		stroke(with_alpha(theme::rail(), 0.85), 9.0),
		stroke(theme::damage(), 5.0),
	] {
		canvas.draw_line((c.x - arm, c.y - arm), (c.x + arm, c.y + arm), &stroke);
		canvas.draw_line((c.x + arm, c.y - arm), (c.x - arm, c.y + arm), &stroke);
	}
	canvas.restore();
}

/// A card flying from `from` to `to` along a low arc, fading in and out at the ends: `face`
/// draws it where it is now.
fn fly(canvas: &Canvas, from: Rect, to: Rect, t: f32, face: impl FnOnce(&Canvas, Rect)) {
	let e = ease_in_out(t);
	let lift = -26.0 * (std::f32::consts::PI * t).sin();
	let lerp = |a: f32, b: f32| a + (b - a) * e;
	let rect = Rect::from_xywh(
		lerp(from.left, to.left),
		lerp(from.top, to.top) + lift,
		lerp(from.width(), to.width()),
		lerp(from.height(), to.height()),
	);
	let alpha = (t * 6.0).min(1.0).min((1.0 - t) * 5.0).clamp(0.0, 1.0);
	fade(canvas, rect.with_outset((24.0, 24.0)), alpha);
	shadow(canvas, rounded(rect, 3.0), 6.0, 3.0, 0.45);
	face(canvas, rect);
	canvas.restore();
}

fn curve(from: Point, control: Point, to: Point) -> impl Fn(f32) -> Point {
	move |t: f32| {
		let u = 1.0 - t;
		Point::new(
			u * u * from.x + 2.0 * u * t * control.x + t * t * to.x,
			u * u * from.y + 2.0 * u * t * control.y + t * t * to.y,
		)
	}
}

fn head(tip: Point, back: Point, size: f32) -> Path {
	let (dx, dy) = (tip.x - back.x, tip.y - back.y);
	let length = dx.hypot(dy).max(0.001);
	let (ux, uy) = (dx / length, dy / length);
	Path::polygon(
		&[
			tip,
			Point::new(
				tip.x - ux * size - uy * size * 0.6,
				tip.y - uy * size + ux * size * 0.6,
			),
			Point::new(
				tip.x - ux * size + uy * size * 0.6,
				tip.y - uy * size - ux * size * 0.6,
			),
		],
		true,
		None,
		None,
	)
}

/// What happened to a target: an arrow draws itself from `from` to the target at `rect`,
/// which a ring then circles; it fades at the end.
fn aim(canvas: &Canvas, from: Point, rect: Rect, t: f32) {
	let alpha = if t < 0.75 {
		1.0
	} else {
		1.0 - (t - 0.75) / 0.25
	};
	let reach = ease_out((t / 0.35).min(1.0));
	let to = rect.center();
	let (dx, dy) = (to.x - from.x, to.y - from.y);
	let length = (dx * dx + dy * dy).sqrt().max(1.0);
	// A gentle bow to one side, like a thrown line.
	let bow = Point::new(-dy / length, dx / length) * (length * 0.18);
	let control = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0) + bow;
	let at = curve(from, control, to);
	const STEPS: usize = 24;
	let points: [Point; STEPS + 1] =
		std::array::from_fn(|step| at(reach * step as f32 / STEPS as f32));
	let path = Path::polygon(&points, false, None, None);
	// The line, its head and the ring around the target.
	let mut bounds = *path.bounds();
	bounds.join(rect.with_outset((16.0, 16.0)));
	fade(canvas, bounds.with_outset((24.0, 24.0)), alpha);
	let mut glow = stroke(with_alpha(theme::rail(), 0.8), 8.0);
	glow.set_stroke_cap(skia_safe::paint::Cap::Round);
	canvas.draw_path(&path, &glow);
	let mut line = stroke(theme::ink(), 3.0);
	line.set_stroke_cap(skia_safe::paint::Cap::Round);
	canvas.draw_path(&path, &line);
	// The head, along the curve's last stretch.
	let head = head(at(reach), at((reach - 0.04).max(0.0)), theme::TEXT_BODY);
	canvas.draw_path(&head, &stroke(with_alpha(theme::rail(), 0.8), 4.0));
	canvas.draw_path(&head, &fill(theme::ink()));
	if t > 0.3 {
		let ring = ((t - 0.3) / 0.7).min(1.0);
		let grow = 4.0 + 8.0 * ease_out(ring);
		arbiter_x_kit::draw::shape(
			canvas,
			rounded(rect.with_outset((grow, grow)), 8.0 + grow),
			&stroke(with_alpha(theme::ink(), 1.0 - ring), 3.0),
		);
	}
	canvas.restore();
}

/// How far along [`aim`] an arrow that stays is drawn: whole, its ring around the target.
const AIM_HELD: f32 = 0.5;

/// An arrow from `from` to the target at `rect` that stays as long as it is drawn (what a
/// row pointed at aims at): [`aim`] stopped where it is whole.
pub fn aim_held(canvas: &Canvas, from: Point, rect: Rect) {
	aim(canvas, from, rect, AIM_HELD);
}

/// How large the head of a held card's arrow is.
const ARROW_HEAD: f32 = 18.0;
/// Half the shaft's width where it leaves the card and where it meets the head.
const ARROW_THIN: f32 = 1.5;
const ARROW_WIDE: f32 = 5.0;

/// The arrow a held card aims with: one ribbon along a high curve from `from` to `to`,
/// thin and faint where it leaves the card, wide and full at its head, with a dark rim so
/// it reads over any card.
pub fn arrow(canvas: &Canvas, from: Point, to: Point, color: Color) {
	let control = Point::new(
		(from.x + to.x) / 2.0,
		from.y.min(to.y) - 60.0 - (from.x - to.x).abs() * 0.1,
	);
	let at = curve(from, control, to);
	// The shaft ends inside the head, however long the curve is.
	let reach = (control.x - to.x).hypot(control.y - to.y).max(1.0) * 2.0;
	let shaft_end = (1.0 - ARROW_HEAD * 0.8 / reach).clamp(0.5, 0.98);
	let steps = 24;
	let mut left = Vec::with_capacity(steps + 1);
	let mut right = Vec::with_capacity(steps + 1);
	for step in 0..=steps {
		let t = shaft_end * step as f32 / steps as f32;
		let (here, ahead, behind) = (at(t), at(t + 0.01), at((t - 0.01).max(0.0)));
		let (dx, dy) = (ahead.x - behind.x, ahead.y - behind.y);
		let length = dx.hypot(dy).max(0.001);
		let half = ARROW_THIN + (ARROW_WIDE - ARROW_THIN) * t / shaft_end;
		let (nx, ny) = (-dy / length * half, dx / length * half);
		left.push(Point::new(here.x + nx, here.y + ny));
		right.push(Point::new(here.x - nx, here.y - ny));
	}
	left.extend(right.into_iter().rev());
	let shaft = Path::polygon(&left, true, None, None);
	let tip = head(to, at(shaft_end), ARROW_HEAD);
	let mut rim = stroke(with_alpha(theme::rail(), 0.85), 4.0);
	rim.set_stroke_join(skia_safe::paint::Join::Round);
	canvas.draw_path(&shaft, &rim);
	canvas.draw_path(&tip, &rim);
	let mut body = fill(color);
	body.set_shader(arbiter_x_kit::draw::linear(
		from,
		to,
		&[with_alpha(color, 0.25), color],
		None,
	));
	canvas.draw_path(&shaft, &body);
	canvas.draw_path(&tip, &fill(color));
	canvas.draw_circle(from, 5.0, &fill(with_alpha(theme::rail(), 0.85)));
	canvas.draw_circle(from, 3.0, &fill(color));
}

/// [`arrow`] to a card or a place at `rect`: it stops at the edge, on the side it comes
/// from, so the head never stands on the card's face.
pub fn arrow_to(canvas: &Canvas, from: Point, rect: Rect, color: Color) {
	let center = rect.center();
	let (dx, dy) = (from.x - center.x, from.y - center.y);
	let reach = (rect.width() / 2.0 / dx.abs().max(0.001))
		.min(rect.height() / 2.0 / dy.abs().max(0.001))
		.min(1.0);
	arrow(
		canvas,
		from,
		Point::new(center.x + dx * reach, center.y + dy * reach),
		color,
	);
}

/// The mark of the target a held card aims at: four corners locked around `rect`, with a
/// dark rim, so the card inside stays whole and readable.
pub fn lock(canvas: &Canvas, rect: Rect, color: Color) {
	let rect = rect.with_outset((8.0, 8.0));
	let arm = (rect.width().min(rect.height()) * 0.24).clamp(10.0, 34.0);
	let radius = (crate::sizes::RADIUS_CARD_SMALL + 6.0).min(arm);
	let mut path = skia_safe::PathBuilder::new();
	for (x, y, sx, sy) in [
		(rect.left, rect.top, 1.0, 1.0),
		(rect.right, rect.top, -1.0, 1.0),
		(rect.right, rect.bottom, -1.0, -1.0),
		(rect.left, rect.bottom, 1.0, -1.0),
	] {
		path.move_to((x, y + sy * arm));
		path.line_to((x, y + sy * radius));
		path.quad_to((x, y), (x + sx * radius, y));
		path.line_to((x + sx * arm, y));
	}
	let path = path.detach();
	for (color, width) in [(with_alpha(theme::rail(), 0.85), 7.0), (color, 3.5)] {
		let mut line = stroke(color, width);
		line.set_stroke_cap(skia_safe::paint::Cap::Round);
		line.set_stroke_join(skia_safe::paint::Join::Round);
		canvas.draw_path(&path, &line);
	}
}

/// A word stamped across a place (`rect`) as something begins there ("FIGHT", "YOUR TURN"):
/// a ring pulses out of the place and the word lands on a band across it.
fn stamp_band(text: &Text, canvas: &Canvas, rect: Rect, word: &str, t: f32) {
	let alpha = if t < 0.7 { 1.0 } else { 1.0 - (t - 0.7) / 0.3 };
	let grow = 14.0 * ease_out(t);
	let land = 1.0 + 0.6 * (1.0 - (t * 5.0).min(1.0));
	let size = 34.0 * land;
	let band = Rect::from_xywh(
		rect.left,
		rect.center_y() - size * 0.8,
		rect.width(),
		size * 1.6,
	);
	let mut bounds = rect.with_outset((grow + 4.0, grow + 4.0));
	bounds.join(band);
	fade(canvas, bounds.with_outset((4.0, 4.0)), alpha);
	arbiter_x_kit::draw::shape(
		canvas,
		rounded(rect.with_outset((grow, grow)), theme::RADIUS_PANEL + grow),
		&stroke(with_alpha(theme::accent(), 1.0 - t), 3.0),
	);
	canvas.draw_rect(band, &fill(with_alpha(theme::panel(), 0.7)));
	text.draw(canvas, word, band, looks::stamp().size(size));
	canvas.restore();
}

fn diamond(center: Point, half: f32) -> Path {
	Path::polygon(
		&[
			Point::new(center.x, center.y - half),
			Point::new(center.x + half * 0.8, center.y),
			Point::new(center.x, center.y + half),
			Point::new(center.x - half * 0.8, center.y),
		],
		true,
		None,
		None,
	)
}

/// Something gained by a player, at its plate (`rect`): a diamond flies there from `from`
/// when there is one, then the plate rings and "+N WORD" rises over it in an accent pill.
fn gain_pill(text: &Text, canvas: &Canvas, rect: Rect, words: &str, from: Option<Point>, t: f32) {
	let flight = if from.is_some() { 0.35 } else { 0.0 };
	let to = rect.center();
	if let Some(from) = from
		&& t < flight
	{
		let e = ease_in_out(t / flight);
		let lift = -40.0 * (std::f32::consts::PI * e).sin();
		let at = Point::new(
			from.x + (to.x - from.x) * e,
			from.y + (to.y - from.y) * e + lift,
		);
		let shape = diamond(at, 13.0);
		canvas.draw_path(&shape, &stroke(with_alpha(theme::rail(), 0.8), 5.0));
		canvas.draw_path(&shape, &fill(theme::accent()));
		return;
	}
	let u = ((t - flight) / (1.0 - flight)).clamp(0.0, 1.0);
	let alpha = if u < 0.75 {
		1.0
	} else {
		1.0 - (u - 0.75) / 0.25
	};
	let grow = 4.0 + 12.0 * ease_out(u);
	let pop = 1.0 + 0.4 * (1.0 - (u * 5.0).min(1.0));
	let size = 20.0 * pop;
	let rise = 28.0 * ease_out(u);
	let width = text.width(words, size, arbiter_x_kit::text::Face::Bold) + size * 1.6 + 16.0;
	// Inside the plate, so it is on screen at the window's edge.
	let pill = Rect::from_xywh(
		to.x - width / 2.0,
		to.y - size * 0.75 - rise,
		width,
		size * 1.5,
	);
	let mut bounds = rect.with_outset((grow + 4.0, grow + 4.0));
	bounds.join(pill);
	fade(canvas, bounds.with_outset((4.0, 4.0)), alpha);
	arbiter_x_kit::draw::shape(
		canvas,
		rounded(rect.with_outset((grow, grow)), 10.0 + grow),
		&stroke(with_alpha(theme::accent(), 1.0 - u), 3.0),
	);
	arbiter_x_kit::draw::shape(
		canvas,
		rounded(pill, pill.height() / 2.0),
		&fill(theme::accent()),
	);
	let mark = Point::new(pill.left + size * 0.9, pill.center_y());
	canvas.draw_path(&diamond(mark, size * 0.42), &fill(theme::on_accent()));
	text.draw(
		canvas,
		words,
		pill.trim(size * 1.5, 0.0, 8.0, 0.0),
		looks::gain().size(size),
	);
	canvas.restore();
}

// ==================
// MARK: Flights
// ==================

/// Cards flying the same way leave one after the other: each flight asks for its delay.
/// `P` names where a flight goes: a rect, or a place of the game that takes many cards (a
/// hand, whatever the card's own place in it).
pub struct Lanes<P = Rect> {
	lanes: Vec<(Rect, P, u32)>,
}

impl<P> Default for Lanes<P> {
	fn default() -> Self {
		Lanes { lanes: Vec::new() }
	}
}

impl<P: PartialEq> Lanes<P> {
	/// How long after the first card this one leaves, flying from `from` to `to`.
	pub fn delay(&mut self, from: Rect, to: P) -> Duration {
		let order = match self
			.lanes
			.iter_mut()
			.find(|lane| lane.0 == from && lane.1 == to)
		{
			Some(lane) => {
				lane.2 += 1;
				lane.2
			}
			None => {
				self.lanes.push((from, to, 0));
				0
			}
		};
		FLY_STAGGER * order
	}
}

/// What waits for cards in flight, by key: a card not drawn until the one flying to it
/// lands (`V` is `()`), or a pile's count shown as it was until then (`V`, what it showed).
pub struct Waits<K, V = ()> {
	held: HashMap<K, (V, Instant, Duration)>,
}

impl<K, V> Default for Waits<K, V> {
	fn default() -> Self {
		Waits {
			held: HashMap::new(),
		}
	}
}

impl<K: Eq + Hash, V> Waits<K, V> {
	/// `key` waits `lands` from now. Already waiting, it keeps what it showed and waits for
	/// the last card to land.
	pub fn wait(&mut self, key: K, was: V, lands: Duration) {
		let now = Instant::now();
		if let Some((_, start, until)) = self.held.get_mut(&key)
			&& start.elapsed() < *until
		{
			// Measured from when it began waiting.
			*until = (*until).max(now.duration_since(*start) + lands);
			return;
		}
		self.held.insert(key, (was, now, lands));
	}

	/// What `key` showed before, while it waits.
	pub fn shown(&self, key: &K) -> Option<&V> {
		self.held
			.get(key)
			.filter(|(_, start, until)| start.elapsed() < *until)
			.map(|(was, ..)| was)
	}

	pub fn waiting(&self, key: &K) -> bool {
		self.shown(key).is_some()
	}

	/// Forgets what has landed.
	pub fn prune(&mut self) {
		self.held
			.retain(|_, (_, start, until)| start.elapsed() < *until);
	}

	pub fn is_empty(&self) -> bool {
		self.held.is_empty()
	}

	pub fn clear(&mut self) {
		self.held.clear();
	}

	/// Moves every wait `by` further along (tests take pictures mid-way).
	pub fn age(&mut self, by: Duration) {
		for (_, start, _) in self.held.values_mut() {
			*start -= by;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cards_flying_the_same_way_leave_in_turn() {
		let (deck, hand, trash) = (
			Rect::from_xywh(0.0, 0.0, 10.0, 10.0),
			Rect::from_xywh(50.0, 0.0, 10.0, 10.0),
			Rect::from_xywh(90.0, 0.0, 10.0, 10.0),
		);
		let mut lanes = Lanes::default();
		assert_eq!(lanes.delay(deck, hand), Duration::ZERO);
		assert_eq!(lanes.delay(deck, hand), FLY_STAGGER);
		assert_eq!(lanes.delay(deck, trash), Duration::ZERO);
		assert_eq!(lanes.delay(deck, hand), FLY_STAGGER * 2);
	}

	#[test]
	fn what_waits_shows_what_it_was_until_the_last_card_lands() {
		let mut waits: Waits<u8, u32> = Waits::default();
		waits.wait(1, 12, Duration::from_millis(500));
		waits.wait(1, 13, Duration::from_millis(900));
		assert_eq!(waits.shown(&1), Some(&12), "the first count is kept");
		assert!(!waits.waiting(&2));
		waits.age(Duration::from_millis(600));
		assert!(waits.waiting(&1), "the second card has not landed");
		waits.age(Duration::from_millis(400));
		assert!(!waits.waiting(&1));
		waits.prune();
		assert!(waits.is_empty());
	}

	#[test]
	fn a_wait_that_ended_is_replaced() {
		let mut waits: Waits<u8, u32> = Waits::default();
		waits.wait(1, 12, Duration::from_millis(500));
		waits.age(Duration::from_millis(600));
		waits.wait(1, 13, Duration::from_millis(500));
		assert_eq!(waits.shown(&1), Some(&13), "what it shows now, not then");
		waits.age(Duration::from_millis(400));
		assert!(waits.waiting(&1), "counted from the second wait");
	}

	#[test]
	fn cards_to_one_place_leave_in_turn_whatever_their_own_spot() {
		let deck = Rect::from_xywh(0.0, 0.0, 10.0, 10.0);
		let mut lanes: Lanes<&str> = Lanes::default();
		assert_eq!(lanes.delay(deck, "hand"), Duration::ZERO);
		assert_eq!(lanes.delay(deck, "hand"), FLY_STAGGER);
		assert_eq!(lanes.delay(deck, "trash"), Duration::ZERO);
	}

	#[test]
	fn a_stamp_that_waited_gives_way_to_a_newer_one() {
		let place = Rect::from_xywh(0.0, 0.0, 100.0, 50.0);
		let mut effects: Effects<()> = Effects::default();
		effects.stamp("Showdown", place);
		effects.stamp("Fight", place);
		effects.stamp("End", place);
		let names: Vec<_> = effects
			.iter()
			.map(|playing| playing.effect.name())
			.collect();
		assert_eq!(names, ["Showdown", "End"]);
		effects.age(STAMP_TIME * 2);
		assert!(
			!effects.playing(),
			"two stamps at most: one playing, one to come"
		);
	}

	#[test]
	fn an_effect_follows_what_it_is_on() {
		let (then, now) = (
			Rect::from_xywh(0.0, 0.0, 10.0, 10.0),
			Rect::from_xywh(50.0, 0.0, 10.0, 10.0),
		);
		let mut effects: Effects<(), u8> = Effects::default();
		effects.add_on(Some(1), Duration::ZERO, Effect::Kill(()), then);
		effects.add_on(Some(2), Duration::ZERO, Effect::Kill(()), then);
		effects.add(Effect::Kill(()), then);
		let mut surface = skia_safe::surfaces::raster_n32_premul((64, 16)).expect("a surface");
		let mut drawn = Vec::new();
		effects.draw(
			&Text::new(),
			surface.canvas(),
			|key| (*key == 1).then_some(now),
			|_, rect, _| drawn.push(rect.center_x().round()),
		);
		assert_eq!(drawn, [55.0, 5.0, 5.0], "the first where its card is now");
	}

	#[test]
	fn a_stamp_follows_its_place_and_waits_for_the_one_before() {
		let (then, now) = (
			Rect::from_xywh(0.0, 0.0, 100.0, 50.0),
			Rect::from_xywh(0.0, 30.0, 100.0, 50.0),
		);
		let mut effects: Effects<(), u8> = Effects::default();
		effects.stamp_on(Some(1), "Showdown", then);
		// The same place, drawn elsewhere by now: its stamp still waits for the first.
		effects.stamp_on(Some(1), "Fight", now);
		effects.stamp_on(Some(2), "Fight", then);
		let waiting = |effects: &Effects<(), u8>| {
			effects
				.iter()
				.filter(|playing| playing.span.waiting())
				.count()
		};
		assert_eq!(waiting(&effects), 1, "one place, one stamp at a time");
		effects.stamp_on(Some(1), "End", now);
		assert_eq!(effects.iter().count(), 3, "the one that waited gave way");
		assert_eq!(waiting(&effects), 1);
	}

	#[test]
	fn an_arrow_starts_where_its_source_is_now() {
		let (source, target) = (
			Rect::from_xywh(40.0, 0.0, 10.0, 10.0),
			Rect::from_xywh(0.0, 0.0, 10.0, 10.0),
		);
		let mut effects: Effects<(), u8> = Effects::default();
		effects.add_from(Some(1), Some(2), Effect::Aim(Point::new(5.0, 5.0)), target);
		assert_eq!(effects.iter().next().and_then(|aim| aim.from), Some(1));
		let mut surface = skia_safe::surfaces::raster_n32_premul((64, 16)).expect("a surface");
		effects.age(AIM_TIME / 2);
		// The arrow's start is at the target itself: drawn from there, nothing would show.
		effects.draw(
			&Text::new(),
			surface.canvas(),
			|key| Some(if *key == 1 { source } else { target }),
			|_, _, _| {},
		);
		let pixmap = surface.peek_pixels().expect("pixels");
		assert!(
			(0..16).any(|y| pixmap.get_color((30, y)) != Color::TRANSPARENT),
			"the line runs from the source's place"
		);
	}

	#[test]
	fn a_place_shows_one_stamp_at_a_time() {
		let place = Rect::from_xywh(0.0, 0.0, 100.0, 50.0);
		let mut effects: Effects<()> = Effects::default();
		effects.stamp("Showdown", place);
		effects.stamp("Fight", place);
		effects.add(Effect::Damage(2), place);
		let showing = |effects: &Effects<()>| {
			effects
				.iter()
				.filter(|playing| playing.span.progress().is_some())
				.map(|playing| playing.effect.name())
				.collect::<Vec<_>>()
		};
		assert_eq!(showing(&effects), ["Showdown", "damage"]);
		effects.age(STAMP_TIME);
		assert_eq!(showing(&effects), ["Fight"]);
		effects.age(STAMP_TIME);
		assert!(!effects.playing());
		effects.prune();
		assert!(effects.is_empty());
	}

	#[test]
	fn a_span_begins_after_its_delay() {
		let mut span = Span::after(Duration::from_millis(200), Duration::from_millis(400));
		assert!(span.progress().is_none() && !span.done());
		span.start -= Duration::from_millis(400);
		assert!(span.progress().is_some_and(|t| (0.4..0.7).contains(&t)));
		span.start -= Duration::from_millis(300);
		assert!(span.done());
	}
}
