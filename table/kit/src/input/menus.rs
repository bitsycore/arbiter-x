//! What a screen's input lays over or under its widgets: the open list of choices, toasts,
//! the scroll areas, the tooltip, and every hit's box when asked.

use super::*;

impl<H: Clone + PartialEq> Input<H> {
	/// Opens the menu named `hit` at `at` (a right click): its `Ui::menu` draws it there.
	pub fn open_menu(&mut self, hit: H, at: Point) {
		self.chosen = None;
		self.menu_at.set(0.0);
		self.open_begun.set(false);
		*self.open.get_mut() = Some((hit, at));
	}

	/// Whether `hit` is drawn, enabled and not under a dialog: what a key may press.
	pub(super) fn live(&self, hit: &H) -> bool {
		let drawn = self.drawn.borrow();
		drawn
			.seen
			.iter()
			.any(|seen| seen.enabled && seen.at >= drawn.floor && self.is_at(seen.at, hit))
	}

	/// Brings `hit` into view when it is out of its scroll area's.
	pub(super) fn show(&mut self, hit: &H) {
		let found = {
			let drawn = self.drawn.borrow();
			drawn
				.hidden
				.iter()
				.find(|(at, ..)| self.is_at(*at, hit))
				.and_then(|(_, area, top, bottom)| {
					Some((drawn.scrolls.get(*area)?.0.clone(), *top, *bottom))
				})
		};
		if let Some((area, top, bottom)) = found {
			self.reveal(&area, top, bottom);
		}
	}

	/// Closes the open list of choices, if one is: what it was.
	pub(super) fn close_menu(&mut self) -> Option<(H, Point)> {
		self.chosen = None;
		self.menu_at.set(0.0);
		self.open.get_mut().take()
	}

	/// A Page, Home or End key: the scroll area under the pointer takes it, or the topmost
	/// one that scrolls when the pointer is on none. True when one moved.
	pub(super) fn page_key(&mut self, key: Key) -> bool {
		let drawn = self.drawn.borrow();
		let scrolls = self.scrolls.get_mut();
		let mut pick = None;
		for (hit, at) in drawn.scrolls.iter().rev() {
			if *at < drawn.floor {
				continue;
			}
			let Some(index) = scrolls.iter().position(|(named, _)| named == hit) else {
				continue;
			};
			let scroll = &scrolls[index].1;
			if !scroll.scrolls() {
				continue;
			}
			if scroll.viewport().contains(self.pointer) {
				pick = Some(index);
				break;
			}
			pick.get_or_insert(index);
		}
		let Some(scroll) = pick.and_then(|index| Rc::get_mut(&mut scrolls[index].1)) else {
			return false;
		};
		match key {
			Key::PageUp => scroll.page(-1.0),
			Key::PageDown => scroll.page(1.0),
			Key::Home => scroll.jump(false),
			_ => scroll.jump(true),
		}
	}

	/// Whether a list of choices is open.
	pub fn menu_open(&self) -> bool {
		self.open.borrow().is_some()
	}

	/// Whether a dialog was drawn: the page under it takes nothing.
	pub fn modal(&self) -> bool {
		self.drawn.borrow().floor > 0
	}

	/// Says `text` for a moment, at the bottom of the screen. Said again while it shows, it
	/// stays that much longer and is not said twice.
	pub fn toast(&mut self, text: impl Into<String>) {
		let text = text.into();
		self.toasts.retain(|(said, _)| *said != text);
		self.toasts.push((text, Instant::now()));
	}

	/// What was said last, while it shows.
	pub fn said(&self) -> Option<&str> {
		self.toasts.last().map(|(said, _)| said.as_str())
	}

	/// Nothing is being said any more.
	pub fn hush(&mut self) {
		self.toasts.clear();
	}

	/// The scroll area named `hit`, to read (where it is, how far it went); one never drawn
	/// reads as at its top, and is not kept. Not to keep: the input moves it only while
	/// nobody else holds it.
	pub fn scroll_of(&self, hit: &H) -> Rc<Scroll> {
		self.scrolls
			.borrow()
			.iter()
			.find(|(named, _)| named == hit)
			.map(|(_, scroll)| scroll.clone())
			.unwrap_or_default()
	}

	/// The scroll area named `hit` back at its top (a page that changes what it lists).
	pub fn scroll_reset(&mut self, hit: &H) {
		if let Some((_, scroll)) = self
			.scrolls
			.get_mut()
			.iter_mut()
			.find(|(named, _)| named == hit)
			&& let Some(scroll) = Rc::get_mut(scroll)
		{
			scroll.reset();
		}
	}

	/// The scroll area named `hit` moved to show `top..bottom` of its content.
	pub fn reveal(&mut self, hit: &H, top: f32, bottom: f32) {
		if let Some((_, scroll)) = self
			.scrolls
			.get_mut()
			.iter_mut()
			.find(|(named, _)| named == hit)
			&& let Some(scroll) = Rc::get_mut(scroll)
		{
			scroll.reveal(top, bottom);
		}
	}

	pub(super) fn tip(&self) -> Option<(String, Rect)> {
		if self.touch || self.pressed.is_some() || self.menu_open() {
			return None;
		}
		let hit = self.hover()?;
		let drawn = self.drawn.borrow();
		Some((drawn.tip.clone()?, self.rect_of(hit)?))
	}

	pub(super) fn draw_toasts(&self, canvas: &Canvas, text: &Text, bounds: Rect) {
		let from = self.toasts.len().saturating_sub(TOASTS_SHOWN);
		let mut bottom = bounds.bottom - 28.0;
		for (said, since) in self.toasts[from..].iter().rev() {
			let age = since.elapsed().as_secs_f32();
			let left = TOAST.as_secs_f32() - age;
			let shown = if self.motion {
				(age / TOAST_FADE).min(left / TOAST_FADE).clamp(0.0, 1.0)
			} else {
				1.0
			};
			let width = (text.width(said, theme::TEXT_LEAD, crate::text::Face::Bold) + 56.0)
				.min(bounds.width() - 24.0);
			let rect = Rect::from_xywh(
				bounds.center_x() - width / 2.0,
				bottom - 40.0 + (1.0 - anim::ease_out(shown)) * 10.0,
				width,
				40.0,
			);
			paint::fade(canvas, rect.with_outset((16.0, 16.0)), shown);
			ui::banner(text, canvas, rect, said, theme::TEXT_LEAD);
			canvas.restore();
			bottom -= 48.0;
		}
	}

	/// Every hit's box, and the size of the one under the pointer.
	pub(super) fn draw_debug(&self, canvas: &Canvas, text: &Text, bounds: Rect) {
		let drawn = self.drawn.borrow();
		let mut at = 0;
		self.hits.each(|rect, hit| {
			let seen = drawn.seen.iter().find(|seen| seen.at == at);
			let color = match (hit, seen) {
				(None, _) => theme::ink_muted(),
				(Some(_), Some(seen)) if !seen.enabled => theme::damage(),
				(Some(_), _) => theme::good(),
			};
			canvas.draw_rect(rect, &paint::stroke(paint::with_alpha(color, 0.7), 1.0));
			at += 1;
		});
		let hover = self.hover().and_then(|hit| self.rect_of(hit));
		let note = match hover {
			Some(rect) => {
				canvas.draw_rect(rect, &paint::stroke(theme::ink(), 2.0));
				format!(
					"{} hits   {:.0} x {:.0} at {:.0}, {:.0}",
					self.hits.len(),
					rect.width(),
					rect.height(),
					rect.left,
					rect.top
				)
			}
			None => format!(
				"{} hits   pointer {:.0}, {:.0}",
				self.hits.len(),
				self.pointer.x,
				self.pointer.y
			),
		};
		let width = text.width(&note, theme::TEXT_S, crate::text::Face::Bold) + 20.0;
		let plate = Rect::from_xywh(bounds.left + 8.0, bounds.bottom - 32.0, width, 24.0);
		crate::draw::shape(
			canvas,
			paint::rounded(plate, 5.0),
			&paint::fill(theme::glass()),
		);
		text.draw(
			canvas,
			&note,
			plate,
			Look::new(theme::TEXT_S, theme::ink()).bold().center(),
		);
	}
}
