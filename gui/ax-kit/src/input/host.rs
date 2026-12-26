//! An `Input` as the `Host` of a `Ui`: what each widget asks while it is drawn.

use super::*;

impl<H: Clone + PartialEq> Host<H> for Input<H> {
	fn add(&self, rect: Rect, hit: Option<H>, kind: Kind, enabled: bool) {
		let at = self.hits.len();
		if hit.is_some() {
			self.drawn
				.borrow_mut()
				.seen
				.push(Seen { kind, enabled, at });
		}
		self.hits.add(rect, hit);
	}

	fn state(&self, hit: &H) -> State {
		let hover = self.hover() == Some(hit);
		State {
			hover,
			pressed: hover && self.pressed.as_ref() == Some(hit),
			disabled: false,
		}
	}

	fn focused(&self, hit: &H) -> bool {
		// A text shows its caret however the keyboard came, a row is the one chosen; a
		// button's ring is for the keyboard, not for the press that just clicked it.
		self.focus_is(hit)
			&& (self.by_key
				|| self
					.focus_kind()
					.is_some_and(|kind| kind.text() || kind == Kind::Row))
	}

	fn ripple(&self, hit: &H) -> Option<(Point, f32)> {
		if self.pressed.as_ref() != Some(hit) || self.hover() != Some(hit) {
			return None;
		}
		let (at, since) = self.press_at?;
		Some((
			at,
			if self.motion {
				since.elapsed().as_secs_f32()
			} else {
				anim::RIPPLE_TIME
			},
		))
	}

	fn edit(&self, hit: &H, text: &str) -> Option<(Edit, Option<CaretAsk>)> {
		if !self.focus_is(hit) {
			return None;
		}
		Some((self.edit_now(text), self.caret_ask.take()))
	}

	fn set_edit(&self, edit: Edit) {
		self.edit.set(edit);
	}

	fn tip(&self, hit: &H, text: &str) {
		// Only what is under the pointer may show one.
		if self.hover() == Some(hit) {
			self.drawn.borrow_mut().tip = Some(text.to_string());
		}
	}

	fn tip_last(&self, text: &str) {
		let Some(last) = self.hits.len().checked_sub(1) else {
			return;
		};
		if self.hover().is_some_and(|hover| self.is_at(last, hover)) {
			self.drawn.borrow_mut().tip = Some(text.to_string());
		}
	}

	fn animate(&self, key: u64, target: f32) -> f32 {
		let mut values = self.values.borrow_mut();
		if values.len() > 1024 {
			// What rests is found again where it is: only what still moves is kept.
			values.retain(|_, value| {
				value.from != value.to && value.since.elapsed().as_secs_f32() < VALUE_TIME
			});
		}
		let now = Instant::now();
		let value = values.entry(key).or_insert(Moving {
			from: target,
			to: target,
			since: now,
		});
		let at = |value: &Moving| {
			anim::lerp(
				value.from,
				value.to,
				anim::spring(value.since.elapsed().as_secs_f32(), VALUE_TAU),
			)
		};
		if value.to != target {
			*value = Moving {
				from: at(value),
				to: target,
				since: now,
			};
		}
		if self.motion { at(value) } else { target }
	}

	fn held(&self, hit: &H) -> bool {
		self.held.as_ref() == Some(hit)
	}

	fn track(&self, hit: &H, track: Rect) {
		self.drawn.borrow_mut().tracks.push((hit.clone(), track));
	}

	fn open(&self, hit: &H) -> Option<Point> {
		self.open
			.borrow()
			.as_ref()
			.filter(|(open, _)| open == hit)
			.map(|(_, at)| *at)
	}

	fn scroll(&self, hit: &H, draw: &mut dyn FnMut(&Scroll)) {
		// An area is kept from the first time it is drawn.
		let scroll = {
			let mut scrolls = self.scrolls.borrow_mut();
			let found = scrolls
				.iter()
				.find(|(named, _)| named == hit)
				.map(|(_, scroll)| scroll.clone());
			found.unwrap_or_else(|| {
				let scroll = Rc::<Scroll>::default();
				scrolls.push((hit.clone(), scroll.clone()));
				scroll
			})
		};
		let around = {
			let mut drawn = self.drawn.borrow_mut();
			drawn.scrolls.push((hit.clone(), self.hits.len()));
			let area = drawn.scrolls.len() - 1;
			drawn.inside.replace(area)
		};
		draw(&scroll);
		self.drawn.borrow_mut().inside = around;
	}

	fn add_hidden(&self, hit: H, kind: Kind, enabled: bool, top: f32, bottom: f32) {
		let mut drawn = self.drawn.borrow_mut();
		let Some(area) = drawn.inside else {
			return;
		};
		// Kept among the hits with no place: it is named and ordered, and never under the
		// pointer.
		let at = self.hits.len();
		drawn.seen.push(Seen { kind, enabled, at });
		drawn.hidden.push((at, area, top, bottom));
		drop(drawn);
		self.hits.add(Rect::new_empty(), Some(hit));
	}

	fn choices(&self, rows: usize, shown: usize) -> usize {
		let last = rows.saturating_sub(shown);
		let mut first = (self.menu_at.get().round() as usize).min(last);
		// The row the keys are on stays in view.
		if let Some(chosen) = self.chosen {
			first = first.min(chosen).max((chosen + 1).saturating_sub(shown));
		}
		if first as f32 != self.menu_at.get().round() {
			self.menu_at.set(first as f32);
		}
		self.drawn.borrow_mut().choices = Some((self.hits.len(), rows, first));
		first
	}

	fn chosen(&self, index: usize) -> bool {
		self.chosen == Some(index)
	}

	fn keys(&self, confirm: Option<H>, cancel: Option<H>) {
		let mut drawn = self.drawn.borrow_mut();
		// Over a dialog, the first to name its keys is the dialog: a page that names its own
		// after drawing it is under it.
		if drawn.floor > 0 && std::mem::replace(&mut drawn.keyed, true) {
			return;
		}
		drawn.confirm = confirm;
		drawn.cancel = cancel;
	}

	fn modal(&self) {
		let floor = self.hits.len();
		let mut drawn = self.drawn.borrow_mut();
		drawn.floor = floor;
		// The keys of what is under a dialog are not its own.
		drawn.confirm = None;
		drawn.cancel = None;
		drawn.keyed = false;
		drop(drawn);
		// Nor is the pointer that rests on it: it is no longer lit, and shows no tooltip.
		let under = self
			.hover
			.as_ref()
			.is_some_and(|hover| (0..floor).any(|at| self.is_at(at, hover)));
		if under && !self.covered.replace(true) {
			self.redraw.set(true);
		}
	}

	fn seconds(&self) -> f32 {
		if self.motion {
			self.born.elapsed().as_secs_f32()
		} else {
			0.0
		}
	}

	fn overlay(&self, canvas: &Canvas, text: &Text, bounds: Rect) {
		self.draw_toasts(canvas, text, bounds);
		if self
			.hover_since
			.is_some_and(|since| since.elapsed() >= ui::TIP_REST)
			&& let Some((tip, rect)) = self.tip()
		{
			ui::tip(text, canvas, rect, &tip, bounds);
		}
		if self.debug {
			self.draw_debug(canvas, text, bounds);
		}
	}
}
