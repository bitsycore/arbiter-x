//! A vertical scroll area in design units: what is drawn inside is clipped to its viewport and
//! moved by `offset`, so a row half out of view shows there is more. The wheel eases to its
//! next step, a press and drag (mouse or touch) moves the content with the pointer, and a quick
//! drag flings it on with momentum. A drag longer than a few units is not a click. The bar is
//! held too: a press on its thumb drags it, a press on its track brings the thumb there.
//!
//! Motion is a function of the time since the last event (an ease toward a target, or a fling
//! slowing down), so drawing only reads it: `offset()` takes `&self`, and the host keeps
//! redrawing while `animating()`. The viewport and the content height come from the last draw
//! (`set_extent`), which also clamps everything.

use std::cell::Cell;

use skia_safe::{Canvas, Contains, Point, Rect};

use skia_safe::Color;

use crate::draw as paint;
use crate::time::Instant;

/// How fast an ease or a fling settles: the time constant, in seconds.
const TAU: f32 = 0.09;
/// A fling's own slowdown time constant (longer: it coasts).
const FLING_TAU: f32 = 0.32;
/// A press that moves less than this (design units) is still a click.
const CLICK_SLOP: f32 = 6.0;
/// Content hidden past an edge at which its shade is full (less fades it).
const FADE: f32 = 80.0;
/// Samples older than this give no fling (the pointer stopped before letting go).
const FLING_WINDOW: f32 = 0.08;
/// The fling speed is measured over at least this long (seconds): the older sample is renewed
/// once it is `SAMPLE_GAP` old, from one that is itself at least this old.
const SAMPLE_MIN: f32 = 0.012;
const SAMPLE_GAP: f32 = 0.1;
/// How far beside the bar a press still takes it (the bar is thin).
const BAR_GRAB: f32 = 9.0;
/// The bar's width, and its thumb's least height.
const BAR_W: f32 = 5.0;
const THUMB_MIN: f32 = 24.0;
/// How much of what shows a Page key travels: the last lines stay in view, to read on from.
const PAGE_KEPT: f32 = 0.9;
/// The fastest fling, in design units per second.
const FLING_MAX: f32 = 3500.0;

/// The colors of a scroll area's edges and bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollStyle {
	/// The background the content goes under at an edge (its shade fades into it).
	pub shade: Color,
	/// The bar's track.
	pub track: Color,
	/// The bar's thumb.
	pub thumb: Color,
}

impl Default for ScrollStyle {
	fn default() -> Self {
		crate::theme::scroll()
	}
}

#[derive(Debug, Clone, Copy)]
enum Motion {
	/// At rest at `at`.
	Rest(f32),
	/// Easing from `from` to `to` since `since` (the wheel).
	Ease { from: f32, to: f32, since: Instant },
	/// Coasting from `from` at `speed` units per second since `since` (after a drag).
	Fling {
		from: f32,
		speed: f32,
		since: Instant,
	},
}

#[derive(Debug, Clone, Copy)]
struct Drag {
	/// The pointer's y and the offset when pressed.
	start_y: f32,
	start_offset: f32,
	/// Moved past the click slop: the content follows the pointer.
	moving: bool,
	/// The last sample (y, time) and one taken up to `SAMPLE_GAP` before it, for the fling
	/// speed (a phone sends several moves per frame, handled at nearly the same instant).
	last: (f32, Instant),
	before: (f32, Instant),
	/// A sample between the two, taken at least `SAMPLE_MIN` after the one it replaced: what
	/// `before` is renewed from, so the speed is never measured over a shorter time.
	between: (f32, Instant),
	/// The bar's thumb is held, this far under its top: the content follows the thumb.
	bar: Option<f32>,
}

impl Drag {
	/// Takes the pointer's place at `now`.
	fn sample(&mut self, y: f32, now: Instant) {
		if now.duration_since(self.between.1).as_secs_f32() >= SAMPLE_MIN {
			if now.duration_since(self.before.1).as_secs_f32() > SAMPLE_GAP {
				self.before = self.between;
			}
			self.between = (y, now);
		}
		self.last = (y, now);
	}
}

#[derive(Debug)]
pub struct Scroll {
	motion: Motion,
	drag: Option<Drag>,
	viewport: Cell<Rect>,
	/// The bar's track as last drawn (none: no bar).
	bar: Cell<Option<Rect>>,
	/// Content height minus viewport height (0 when it all fits).
	max: Cell<f32>,
	/// Kept at the end (a log): the stored offset counts from the bottom, so content added
	/// below stays in view.
	from_end: Cell<bool>,
}

impl Default for Scroll {
	fn default() -> Scroll {
		Scroll {
			motion: Motion::Rest(0.0),
			drag: None,
			viewport: Cell::new(Rect::default()),
			bar: Cell::new(None),
			max: Cell::new(0.0),
			from_end: Cell::new(false),
		}
	}
}

impl Scroll {
	/// A scroll kept at the end of its content, as a log is: it starts at the bottom and stays
	/// there as lines are added, unless scrolled back.
	pub fn from_end() -> Scroll {
		Scroll {
			from_end: Cell::new(true),
			..Scroll::default()
		}
	}

	/// Kept at the end of its content from now on ([`Scroll::from_end`]), or at its top.
	pub fn keep_end(&self, on: bool) {
		self.from_end.set(on);
	}

	/// The content moves this way for a positive raw change (down from the top, or up from
	/// the end).
	fn sign(&self) -> f32 {
		if self.from_end.get() { -1.0 } else { 1.0 }
	}

	/// The offset from the top for a stored offset (and back: the same mapping).
	fn shown(&self, raw: f32) -> f32 {
		if self.from_end.get() {
			self.max.get() - raw
		} else {
			raw
		}
	}

	/// Back to the top, still, and no viewport until the next draw (a page without this area
	/// does not take its drags).
	pub fn reset(&mut self) {
		self.motion = Motion::Rest(0.0);
		self.drag = None;
		self.viewport.set(Rect::default());
		self.bar.set(None);
	}

	/// Not drawn this frame: takes no wheel or press until drawn again.
	pub fn hide(&self) {
		self.viewport.set(Rect::default());
		self.bar.set(None);
	}

	/// Where the content is drawn and how tall it is (each draw; clamps the offset).
	pub fn set_extent(&self, viewport: Rect, content: f32) {
		self.bar.set(None);
		self.viewport.set(viewport);
		self.max.set((content - viewport.height()).max(0.0));
	}

	pub fn viewport(&self) -> Rect {
		self.viewport.get()
	}

	/// The content's height as last set (the viewport's when it all fits).
	pub fn content_height(&self) -> f32 {
		self.viewport.get().height() + self.max.get()
	}

	/// How far the content is scrolled now (design units from its top).
	pub fn offset(&self) -> f32 {
		self.shown(self.raw())
	}

	/// Whether the content is scrolled away from where it starts (the top, or the end).
	pub fn moved(&self) -> bool {
		self.raw() > 0.5
	}

	/// The stored offset now; at rest, the clock is not read.
	fn raw(&self) -> f32 {
		match self.motion {
			Motion::Rest(at) => at.clamp(0.0, self.max.get()),
			_ => self.raw_at(Instant::now()),
		}
	}

	/// The stored offset now (from the top, or from the end), clamped.
	fn raw_at(&self, now: Instant) -> f32 {
		let raw = match self.motion {
			Motion::Rest(at) => at,
			Motion::Ease { from, to, since } => {
				let t = now.duration_since(since).as_secs_f32();
				to + (from - to) * (-t / TAU).exp()
			}
			Motion::Fling { from, speed, since } => {
				let t = now.duration_since(since).as_secs_f32();
				from + speed * FLING_TAU * (1.0 - (-t / FLING_TAU).exp())
			}
		};
		raw.clamp(0.0, self.max.get())
	}

	/// Whether the content still moves by itself (the host keeps redrawing).
	pub fn animating(&self) -> bool {
		match self.motion {
			Motion::Rest(_) => false,
			Motion::Ease { from, to, since } => {
				let t = since.elapsed().as_secs_f32();
				(from - to).abs() * (-t / TAU).exp() > 0.3
			}
			Motion::Fling { speed, since, .. } => {
				let t = since.elapsed().as_secs_f32();
				let left = speed.abs() * (-t / FLING_TAU).exp();
				// Stopped by the speed, or by an end it ran into.
				let offset = self.offset();
				left > 4.0 && offset > 0.0 && offset < self.max.get()
			}
		}
	}

	/// Whether there is more than fits.
	pub fn scrolls(&self) -> bool {
		self.max.get() > 0.5
	}

	/// Wheel notches (positive scrolls up; a part of one from a touchpad), `step` units each,
	/// eased. False when it is already at that end: the wheel is for what is around it.
	pub fn wheel(&mut self, notches: f32, step: f32) -> bool {
		let now = Instant::now();
		let current = self.raw_at(now);
		let goal = match self.motion {
			Motion::Ease { to, .. } => to,
			_ => current,
		};
		// The content may be shorter than when that goal was set.
		let goal = goal.clamp(0.0, self.max.get());
		let to = (goal - self.sign() * notches * step).clamp(0.0, self.max.get());
		if to == goal {
			return false;
		}
		self.motion = Motion::Ease {
			from: current,
			to,
			since: now,
		};
		true
	}

	/// A key's travel: `pages` of what shows (negative: up), eased. False at that end.
	pub fn page(&mut self, pages: f32) -> bool {
		let page = self.viewport.get().height() * PAGE_KEPT;
		self.wheel(-pages, page)
	}

	/// To the content's start, or its `end`, eased. False when it is there.
	pub fn jump(&mut self, end: bool) -> bool {
		let up = if end { -1.0 } else { 1.0 };
		self.wheel(up, self.max.get() + 1.0)
	}

	/// Moves to show `top..bottom` of the content (keyboard, or a card picked out of view).
	pub fn reveal(&mut self, top: f32, bottom: f32) {
		let now = Instant::now();
		let current = self.shown(self.raw_at(now));
		let height = self.viewport.get().height();
		let to = if top < current {
			top
		} else if bottom > current + height {
			bottom - height
		} else {
			return;
		};
		self.motion = Motion::Ease {
			from: self.shown(current),
			to: self.shown(to.clamp(0.0, self.max.get())),
			since: now,
		};
	}

	/// Where its motion was taking it, at once: an ease at its goal, a fling where it would
	/// have stopped (motion turned off, a picture, a test).
	pub fn settle(&mut self) {
		let to = match self.motion {
			Motion::Rest(at) => at,
			Motion::Ease { to, .. } => to,
			Motion::Fling { from, speed, .. } => from + speed * FLING_TAU,
		};
		self.motion = Motion::Rest(to.clamp(0.0, self.max.get()));
	}

	/// The bar's track, its thumb's height and the thumb's top now; none without a bar.
	fn thumb(&self) -> Option<(Rect, f32, f32)> {
		let track = self.bar.get().filter(|_| self.scrolls())?;
		let view = self.viewport.get();
		let max = self.max.get();
		let height = (track.height() * view.height() / (view.height() + max))
			.max(THUMB_MIN)
			.min(track.height());
		let top = track.top + (track.height() - height) * self.offset() / max;
		Some((track, height, top))
	}

	/// Whether `point` is on the bar (a press there holds it).
	pub fn on_bar(&self, point: Point) -> bool {
		self.thumb()
			.is_some_and(|(track, _, _)| track.with_outset((BAR_GRAB, 0.0)).contains(point))
	}

	/// Whether the bar's thumb is held.
	pub fn bar_held(&self) -> bool {
		self.drag.is_some_and(|drag| drag.bar.is_some())
	}

	/// Moves the content so that the thumb, held `grab` under its top, is at `y`.
	fn bar_to(&mut self, y: f32, grab: f32) {
		let Some((track, height, _)) = self.thumb() else {
			return;
		};
		let travel = track.height() - height;
		let part = if travel > 0.0 {
			((y - grab - track.top) / travel).clamp(0.0, 1.0)
		} else {
			0.0
		};
		self.motion = Motion::Rest(self.shown(part * self.max.get()));
	}

	/// A press: starts a drag when it is inside the viewport (and stops any motion), or
	/// holds the bar when it is on it (on the track, the thumb comes under the pointer).
	pub fn press(&mut self, point: Point) -> bool {
		let now = Instant::now();
		if self.on_bar(point)
			&& let Some((_, height, top)) = self.thumb()
		{
			let grab = if point.y >= top && point.y <= top + height {
				point.y - top
			} else {
				height / 2.0
			};
			self.drag = Some(Drag {
				start_y: point.y,
				start_offset: 0.0,
				moving: true,
				last: (point.y, now),
				before: (point.y, now),
				between: (point.y, now),
				bar: Some(grab),
			});
			self.bar_to(point.y, grab);
			return true;
		}
		if !self.viewport.get().contains(point) {
			return false;
		}
		let offset = self.raw_at(now);
		self.motion = Motion::Rest(offset);
		self.drag = Some(Drag {
			start_y: point.y,
			start_offset: offset,
			moving: false,
			last: (point.y, now),
			before: (point.y, now),
			between: (point.y, now),
			bar: None,
		});
		true
	}

	/// The pointer moved while pressed: past the click slop, the content follows it. Returns
	/// whether this is a drag (not a click).
	pub fn drag_to(&mut self, point: Point) -> bool {
		if let Some(grab) = self.drag.and_then(|drag| drag.bar) {
			self.bar_to(point.y, grab);
			return true;
		}
		let sign = self.sign();
		let max = self.max.get();
		let Some(drag) = &mut self.drag else {
			return false;
		};
		let now = Instant::now();
		if !drag.moving && (point.y - drag.start_y).abs() > CLICK_SLOP && max > 0.0 {
			drag.moving = true;
		}
		drag.sample(point.y, now);
		if drag.moving {
			let moved = sign * (point.y - drag.start_y);
			let offset = (drag.start_offset - moved).clamp(0.0, max);
			self.motion = Motion::Rest(offset);
		}
		drag.moving
	}

	/// Whether a drag is moving the content (its press is not a click).
	pub fn dragging(&self) -> bool {
		self.drag.is_some_and(|drag| drag.moving)
	}

	/// The press ends: a quick drag flings on. Returns whether it was a drag (no click).
	pub fn release(&mut self) -> bool {
		let Some(drag) = self.drag.take() else {
			return false;
		};
		if !drag.moving {
			return false;
		}
		// The bar let go: the content stays where the thumb left it.
		if drag.bar.is_some() {
			return true;
		}
		let now = Instant::now();
		let (y1, t1) = drag.last;
		let (y0, t0) = drag.before;
		let span = t1.duration_since(t0).as_secs_f32();
		let fresh = now.duration_since(t1).as_secs_f32() < FLING_WINDOW;
		if fresh && span >= SAMPLE_MIN {
			// The content moves against the pointer.
			let speed = -self.sign() * (y1 - y0) / span;
			if speed.abs() > 60.0 {
				self.motion = Motion::Fling {
					from: self.raw_at(now),
					speed: speed.clamp(-FLING_MAX, FLING_MAX),
					since: now,
				};
			}
		}
		true
	}

	/// Starts drawing the content: clips to the viewport and moves the canvas up by the
	/// offset. Pair with `end`.
	pub fn begin(&self, canvas: &Canvas) {
		canvas.save();
		canvas.clip_rect(self.viewport.get(), None, true);
		canvas.translate((0.0, -self.offset()));
	}

	/// Ends the content: restores the canvas, shades the edges that hide more, and draws the
	/// scroll bar at `bar_x`, in `style`'s colors.
	pub fn end(&self, canvas: &Canvas, bar_x: f32, style: &ScrollStyle) {
		canvas.restore();
		if !self.scrolls() {
			return;
		}
		let view = self.viewport.get();
		let offset = self.offset();
		let max = self.max.get();
		let shade = 22.0f32.min(view.height() / 4.0);
		// The shade is the table's own dark, so it reads as the content going under an edge.
		let clear = paint::with_alpha(style.shade, 0.0);
		// Each edge's shade follows how much is hidden past it (as Android's fading edges and
		// Flutter's do), so it fades with the motion instead of vanishing at the end.
		let dark = |hidden: f32| paint::with_alpha(style.shade, 0.85 * edge_alpha(hidden));
		if offset > 0.0 {
			let top = Rect::from_xywh(view.left, view.top, view.width(), shade);
			canvas.draw_rect(top, &paint::vertical(top, dark(offset), clear));
		}
		if offset < max {
			let bottom = Rect::from_xywh(view.left, view.bottom - shade, view.width(), shade);
			canvas.draw_rect(bottom, &paint::vertical(bottom, clear, dark(max - offset)));
		}
		let track = Rect::from_xywh(bar_x, view.top, BAR_W, view.height());
		self.bar.set(Some(track));
		crate::draw::shape(
			canvas,
			paint::rounded(track, BAR_W / 2.0),
			&paint::fill(style.track),
		);
		let Some((_, height, top)) = self.thumb() else {
			return;
		};
		// Held, the thumb is wider and full.
		let (grow, color) = if self.bar_held() {
			(1.5, style.thumb.with_a(255))
		} else {
			(0.0, style.thumb)
		};
		crate::draw::shape(
			canvas,
			paint::rounded(
				Rect::from_xywh(track.left - grow, top, track.width() + grow * 2.0, height),
				BAR_W / 2.0 + grow,
			),
			&paint::fill(color),
		);
	}

	/// The part of a content rect (in content units, before the offset) seen on screen, for hit
	/// boxes; `None` when it is out of view.
	pub fn visible(&self, rect: Rect) -> Option<Rect> {
		let shown = rect.with_offset((0.0, -self.offset()));
		let mut seen = shown;
		seen.intersect(self.viewport.get()).then_some(seen)
	}
}

/// How much an edge's shade shows when `hidden` units of content lie past it: full from
/// `FADE` units, none at the end.
fn edge_alpha(hidden: f32) -> f32 {
	(hidden / FADE).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_drag_moves_the_content_and_is_not_a_click() {
		let mut scroll = Scroll::default();
		scroll.set_extent(Rect::from_xywh(0.0, 100.0, 300.0, 400.0), 1000.0);
		assert!(scroll.press(Point::new(50.0, 300.0)));
		// A small move is still a click.
		assert!(!scroll.drag_to(Point::new(50.0, 297.0)));
		assert_eq!(scroll.offset(), 0.0);
		assert!(scroll.drag_to(Point::new(50.0, 200.0)));
		assert!((scroll.offset() - 100.0).abs() < 0.01);
		// Never past the ends.
		scroll.drag_to(Point::new(50.0, -2000.0));
		assert!((scroll.offset() - 600.0).abs() < 0.01);
		assert!(scroll.release());
		// A press outside the viewport is not the scroll's.
		assert!(!scroll.press(Point::new(50.0, 50.0)));
	}

	#[test]
	fn settling_ends_a_motion_where_it_was_going() {
		let mut scroll = Scroll::default();
		scroll.set_extent(Rect::from_xywh(0.0, 0.0, 300.0, 400.0), 1000.0);
		assert!(scroll.wheel(-2.0, 50.0));
		assert!(scroll.animating());
		scroll.settle();
		assert!(!scroll.animating());
		assert_eq!(scroll.offset(), 100.0);
		scroll.reveal(900.0, 1000.0);
		scroll.settle();
		assert_eq!(scroll.offset(), 600.0);
	}

	/// A press on the bar's thumb drags the content with it; a press on the track brings
	/// the thumb there; neither is a click, and nothing flings after.
	#[test]
	fn the_bar_is_dragged_and_its_track_pressed() {
		let mut scroll = Scroll::default();
		let view = Rect::from_xywh(0.0, 100.0, 300.0, 400.0);
		scroll.set_extent(view, 1600.0);
		assert!(!scroll.on_bar(Point::new(306.0, 150.0)), "no bar drawn yet");
		let mut surface = skia_safe::surfaces::raster_n32_premul((400, 600)).unwrap();
		scroll.begin(surface.canvas());
		scroll.end(surface.canvas(), 304.0, &ScrollStyle::default());
		// The thumb is a quarter of the track (100 of 400): held 10 under its top.
		assert!(scroll.press(Point::new(306.0, 110.0)));
		assert!(scroll.bar_held() && scroll.dragging());
		assert_eq!(scroll.offset(), 0.0);
		// 150 down of the 300 it can travel: half of the 1200 hidden.
		assert!(scroll.drag_to(Point::new(500.0, 260.0)));
		assert!((scroll.offset() - 600.0).abs() < 0.01);
		scroll.drag_to(Point::new(306.0, 5000.0));
		assert!((scroll.offset() - 1200.0).abs() < 0.01);
		assert!(scroll.release());
		assert!(!scroll.animating(), "no fling from the bar");
		// A press on the track above the thumb: its middle comes under the pointer.
		assert!(scroll.press(Point::new(300.0, 250.0)));
		assert!((scroll.offset() - 400.0).abs() < 0.01);
		assert!(scroll.release());
		// Content that all fits has no bar to hold.
		scroll.set_extent(view, 300.0);
		scroll.begin(surface.canvas());
		scroll.end(surface.canvas(), 304.0, &ScrollStyle::default());
		assert!(!scroll.on_bar(Point::new(306.0, 150.0)));
	}

	#[test]
	fn a_part_of_a_notch_moves_and_an_end_hands_the_wheel_on() {
		let goal = |scroll: &Scroll| match scroll.motion {
			Motion::Ease { to, .. } => to,
			_ => panic!("the scroll is not eased"),
		};
		let mut scroll = Scroll::default();
		scroll.set_extent(Rect::from_xywh(0.0, 0.0, 300.0, 400.0), 1400.0);
		// At the top, up is not its own; a quarter of a notch down is.
		assert!(!scroll.wheel(1.0, 60.0));
		assert!(scroll.wheel(-0.25, 60.0));
		assert_eq!(goal(&scroll), 15.0);
		// A page keeps a tenth in view; End and Home go to the ends, once.
		assert!(scroll.page(1.0));
		assert_eq!(goal(&scroll), 15.0 + 360.0);
		assert!(scroll.jump(true));
		assert_eq!(goal(&scroll), 1000.0);
		assert!(!scroll.jump(true) && !scroll.wheel(-1.0, 60.0) && !scroll.page(1.0));
		assert!(scroll.jump(false));
		assert_eq!(goal(&scroll), 0.0);
		// A list kept at its end counts from there: End is where it rests.
		let mut log = Scroll::from_end();
		log.set_extent(Rect::from_xywh(0.0, 0.0, 300.0, 400.0), 1400.0);
		assert!(!log.jump(true) && !log.page(1.0));
		assert!(log.page(-1.0));
	}

	/// Content that got shorter under a scroll at its end: the first notch moves it.
	#[test]
	fn a_notch_moves_from_the_end_of_what_is_there_now() {
		let mut scroll = Scroll::default();
		let view = Rect::from_xywh(0.0, 0.0, 100.0, 100.0);
		scroll.set_extent(view, 1000.0);
		assert!(scroll.wheel(-100.0, 50.0));
		scroll.set_extent(view, 600.0);
		assert!(!scroll.wheel(-1.0, 50.0), "it is at the end");
		assert!(scroll.wheel(1.0, 50.0));
		scroll.settle();
		assert_eq!(scroll.offset(), 450.0);
	}

	#[test]
	fn the_wheel_eases_to_its_step_and_stops_at_the_ends() {
		let mut scroll = Scroll::default();
		scroll.set_extent(Rect::from_xywh(0.0, 0.0, 300.0, 400.0), 500.0);
		scroll.wheel(-1.0, 60.0);
		let Motion::Ease { to, .. } = scroll.motion else {
			panic!("an ease");
		};
		assert_eq!(to, 60.0);
		scroll.wheel(-5.0, 60.0);
		let Motion::Ease { to, .. } = scroll.motion else {
			panic!("an ease");
		};
		assert_eq!(to, 100.0);
		scroll.wheel(10.0, 60.0);
		let Motion::Ease { to, .. } = scroll.motion else {
			panic!("an ease");
		};
		assert_eq!(to, 0.0);
	}

	/// Moves every 8 ms (a 120 Hz screen): whenever the pointer is let go, the speed was
	/// measured over long enough to fling.
	#[test]
	fn a_quick_drag_flings_whenever_it_is_let_go() {
		let step = std::time::Duration::from_millis(8);
		for moves in 2..=30 {
			let mut scroll = Scroll::default();
			scroll.set_extent(Rect::from_xywh(0.0, 0.0, 300.0, 400.0), 5000.0);
			scroll.press(Point::new(50.0, 390.0));
			assert!(scroll.drag_to(Point::new(50.0, 380.0)));
			let drag = scroll.drag.as_mut().unwrap();
			let pressed = drag.last.1;
			for at in 1..=moves {
				drag.sample(380.0 - 10.0 * at as f32, pressed + step * at);
			}
			let span = drag.last.1.duration_since(drag.before.1).as_secs_f32();
			assert!(
				(SAMPLE_MIN..=SAMPLE_GAP + 0.05).contains(&span),
				"{moves} moves: measured over {span} s"
			);
			assert!(scroll.release());
			assert!(
				matches!(scroll.motion, Motion::Fling { speed, .. } if speed > 1000.0),
				"{moves} moves: no fling"
			);
		}
	}

	#[test]
	fn hit_boxes_follow_the_offset_and_the_clip() {
		let mut scroll = Scroll::default();
		scroll.set_extent(Rect::from_xywh(0.0, 100.0, 300.0, 200.0), 600.0);
		scroll.press(Point::new(10.0, 250.0));
		scroll.drag_to(Point::new(10.0, 150.0));
		// Content at 150..250 is now drawn at 150 - 100 = 50..150: only 100..150 is seen.
		let seen = scroll
			.visible(Rect::from_xywh(0.0, 150.0, 50.0, 100.0))
			.unwrap();
		assert_eq!((seen.top, seen.bottom), (100.0, 150.0));
		assert!(
			scroll
				.visible(Rect::from_xywh(0.0, 0.0, 50.0, 40.0))
				.is_none()
		);
	}

	#[test]
	fn a_scroll_from_the_end_stays_at_the_end_as_content_grows() {
		let mut scroll = Scroll::from_end();
		let view = Rect::from_xywh(0.0, 0.0, 300.0, 200.0);
		scroll.set_extent(view, 500.0);
		assert_eq!(scroll.offset(), 300.0);
		assert!(!scroll.moved());
		// More lines: still at the bottom.
		scroll.set_extent(view, 700.0);
		assert_eq!(scroll.offset(), 500.0);
		// Dragging down shows older lines (the offset from the top drops).
		scroll.press(Point::new(10.0, 50.0));
		scroll.drag_to(Point::new(10.0, 150.0));
		assert!((scroll.offset() - 400.0).abs() < 0.01);
		assert!(scroll.moved());
		scroll.release();
		// The wheel up goes back the same way.
		scroll.wheel(1.0, 50.0);
		let Motion::Ease { to, .. } = scroll.motion else {
			panic!("an ease");
		};
		assert!((to - 150.0).abs() < 0.01);
	}

	#[test]
	fn edge_shades_fade_with_the_hidden_content() {
		assert_eq!(edge_alpha(0.0), 0.0);
		assert!((edge_alpha(40.0) - 0.5).abs() < 1e-6);
		assert_eq!(edge_alpha(500.0), 1.0);
	}
}
