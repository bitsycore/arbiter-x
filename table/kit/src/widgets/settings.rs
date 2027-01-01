//! A page's list of settings: a row each, with its choices or a slider beside its help or
//! under it, scrolled where the page is too short.

use std::borrow::Cow;

use super::*;

/// How a setting is chosen.
pub enum Pick<'a, H> {
	/// One choice among a few: its words, whether it is the one in use, its hit.
	Choices(Vec<(Cow<'a, str>, bool, H)>),
	/// A slider at `t` (0 to 1), its value in words beside it.
	Slider { t: f32, value: Cow<'a, str>, hit: H },
}

/// A setting: its title, a line of help and how it is chosen.
pub struct Setting<'a, H> {
	pub title: &'a str,
	pub help: &'a str,
	pub pick: Pick<'a, H>,
}

/// What comes after the rows of a list: its height, and what draws it.
pub type Foot<'a> = (f32, &'a dyn Fn(Rect));

/// The width of a slider with its value: beside the help, and under it at most.
const SLIDER_W: f32 = 276.0;
const SLIDER_STACKED_W: f32 = 280.0;
/// A wide row's height; closer to each other when there are more than `FEW`.
const ROW_H: f32 = 66.0;
const ROW_CLOSE_H: f32 = 60.0;
const FEW: usize = 8;
/// A list as wide keeps the choices beside the help, whatever its rows say.
const WIDE: f32 = 835.0;

impl<'a, H> Setting<'a, H> {
	pub fn new(title: &'a str, help: &'a str, pick: Pick<'a, H>) -> Setting<'a, H> {
		Setting { title, help, pick }
	}

	/// On or Off: whether it is `on`, and the hit of each.
	pub fn switch(title: &'a str, help: &'a str, on: bool, hits: [H; 2]) -> Setting<'a, H> {
		let [yes, no] = hits;
		let choices = vec![("On".into(), on, yes), ("Off".into(), !on, no)];
		Setting::new(title, help, Pick::Choices(choices))
	}
}

impl<H: Clone + PartialEq> Ui<'_, H> {
	/// Whether every row of a list `width` wide has room for its choices beside its help.
	pub fn settings_beside(&self, rows: &[Setting<H>], width: f32) -> bool {
		width > WIDE
			|| rows.iter().all(|row| {
				let help = self.text.look_width(row.help, look::body());
				help + self.pick_width(&row.pick) + 8.0 <= width
			})
	}

	fn pick_width(&self, pick: &Pick<H>) -> f32 {
		match pick {
			Pick::Choices(choices) => {
				let labels = choices.iter().map(|(label, ..)| label.as_ref());
				self.choice_width(labels) * choices.len() as f32
			}
			Pick::Slider { .. } => SLIDER_W,
		}
	}

	/// The rows in `view`, scrolled as `list` where they pass it, then the foot. `stacked`: the
	/// choices under the help (a narrow page), else beside it ([`Ui::settings_beside`]). The bar
	/// is drawn past the view's right edge.
	pub fn settings(
		&self,
		view: Rect,
		list: H,
		rows: Vec<Setting<H>>,
		stacked: bool,
		(foot_h, foot): Foot,
	) {
		let width = view.width();
		let step = if rows.len() > FEW { ROW_CLOSE_H } else { ROW_H };
		let height = |row: &Setting<H>| {
			if stacked {
				self.stacked_height(row.help, width)
			} else {
				step
			}
		};
		let extent = rows.iter().map(height).sum::<f32>() + foot_h;
		let mut viewport = view;
		viewport.right += if stacked { theme::BAR_STRIP } else { 14.0 };
		self.scroll(list, viewport, extent, |content| {
			let content = content.left_strip(width);
			let mut column = Cut::column(content, 0.0);
			for row in rows {
				let rect = column.take(height(&row));
				let Setting { title, help, pick } = row;
				match pick {
					Pick::Choices(choices) if stacked => {
						self.setting_stacked(rect, title, help, choices);
					}
					Pick::Choices(choices) => self.setting(rect, title, help, choices),
					Pick::Slider { t, value, hit } => {
						let place = if stacked {
							let under = self.setting_words_stacked(rect, title, help);
							under.left_strip(width.min(SLIDER_STACKED_W))
						} else {
							let place = self.setting_place(rect, SLIDER_W);
							self.setting_words(rect, title, help, place.left);
							place
						};
						let [slider, words] = crate::cols!(place, 8.0; crate::layout::FILL, 46.0);
						self.slider(slider, t, hit);
						self.text(words, &value, look::strong());
					}
				}
			}
			if foot_h > 0.0 {
				foot(column.rest());
			}
		});
	}

	/// A setting in a wide list, in `row`: its title, a line of help under it, and its
	/// choices as segments of one width at the right; a hairline closes the row.
	pub fn setting<L: AsRef<str>>(
		&self,
		row: Rect,
		title: &str,
		help: &str,
		choices: Vec<(L, bool, H)>,
	) {
		let cell = self.choice_width(choices.iter().map(|(label, ..)| label.as_ref()));
		let segments = self.setting_place(row, cell * choices.len() as f32);
		self.segments(segments, choices);
		// The help stops before the choices (an address can be long).
		self.setting_words(row, title, help, segments.left);
	}

	/// A setting in a narrow list, from the top of `row`: its title, its help on one line or
	/// two, its choices under them, a hairline. Returns the top of the next one.
	pub fn setting_stacked<L: AsRef<str>>(
		&self,
		row: Rect,
		title: &str,
		help: &str,
		choices: Vec<(L, bool, H)>,
	) -> f32 {
		let chips = self.setting_words_stacked(row, title, help);
		let chip = (row.width() / choices.len().max(1) as f32).min(112.0);
		self.segments(chips.left_strip(chip * choices.len() as f32), choices);
		row.top + self.stacked_height(help, row.width())
	}

	/// A choice's width: at least one size, so short ones ("On", "Off") line up down the page.
	fn choice_width<'l>(&self, labels: impl Iterator<Item = &'l str>) -> f32 {
		labels
			.map(|label| self.text.look_width(label, look::strong()) + 30.0)
			.fold(92.0, f32::max)
	}

	/// Where a wide row's control goes.
	fn setting_place(&self, row: Rect, width: f32) -> Rect {
		Rect::from_xywh(row.left, row.top + 5.0, row.width(), 38.0).right_strip(width)
	}

	/// A wide row's title and help, which end before `until`, and its hairline.
	fn setting_words(&self, row: Rect, title: &str, help: &str, until: f32) {
		self.text.draw_at(
			self.canvas,
			title,
			row.left,
			row.top + 20.0,
			Look::new(theme::TEXT_HEADING, theme::ink()).bold(),
		);
		self.text(
			Rect::from_ltrb(row.left, row.top + 26.0, until - 8.0, row.top + 48.0),
			help,
			look::body().color(theme::ink_muted()),
		);
		ui::rule(
			self.canvas,
			row.left - 8.0,
			row.bottom - 7.0,
			row.width() + 16.0,
		);
	}

	/// The lines a narrow row's help takes: one or two.
	fn help_lines(&self, help: &str, width: f32) -> f32 {
		if self.text.look_width(help, look::help()) > width {
			2.0
		} else {
			1.0
		}
	}

	fn stacked_height(&self, help: &str, width: f32) -> f32 {
		72.0 + 15.0 * self.help_lines(help, width)
	}

	/// A narrow row's title and help and its hairline; returns where its control goes.
	fn setting_words_stacked(&self, row: Rect, title: &str, help: &str) -> Rect {
		let lines = self.help_lines(help, row.width());
		self.text.draw_at(
			self.canvas,
			title,
			row.left,
			row.top + 18.0,
			Look::new(theme::TEXT_SUBHEAD, theme::ink()).bold(),
		);
		self.wrap(
			Rect::from_xywh(row.left, row.top + 23.0, row.width(), 15.0 * lines + 2.0),
			help,
			&Set::new(theme::TEXT_HELP, theme::ink_muted()),
		);
		let next = row.top + self.stacked_height(help, row.width());
		ui::rule(self.canvas, row.left - 6.0, next - 5.0, row.width() + 12.0);
		Rect::from_xywh(row.left, row.top + 30.0 + 15.0 * lines, row.width(), 32.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::input::Input;

	#[derive(Debug, Clone, Copy, PartialEq)]
	enum Hit {
		List,
		Pick(u8),
		Level,
	}

	fn rows(count: u8) -> Vec<Setting<'static, Hit>> {
		let help = "A line that says what it changes, long enough for a narrow page to break it.";
		let slider = Pick::Slider {
			t: 0.5,
			value: "50%".into(),
			hit: Hit::Level,
		};
		(0..count)
			.map(|row| {
				let hits = [Hit::Pick(row * 2), Hit::Pick(row * 2 + 1)];
				Setting::switch("A setting", help, row % 2 == 0, hits)
			})
			.chain([Setting::new("Level", help, slider)])
			.collect()
	}

	/// Draws a list and says where its last switch and its slider are, and where the foot was.
	fn drawn(input: &Input<Hit>, view: Rect, count: u8, stacked: bool) -> Option<Rect> {
		let mut surface = skia_safe::surfaces::raster_n32_premul((1000, 900)).expect("a surface");
		let text = Text::new();
		let foot = Cell::new(None);
		input.begin();
		let ui = Ui::new(surface.canvas(), &text, input, view);
		let draw = |rect: Rect| foot.set(Some(rect));
		ui.settings(view, Hit::List, rows(count), stacked, (40.0, &draw));
		ui.finish();
		foot.get()
	}

	#[test]
	fn every_choice_is_in_its_list_and_the_foot_after_them() {
		for (stacked, width) in [(false, 900.0), (true, 360.0)] {
			let input = Input::default();
			let view = Rect::from_xywh(10.0, 10.0, width, 800.0);
			let foot = drawn(&input, view, 4, stacked).expect("a foot");
			let mut last = view.top;
			for hit in (0..8).map(Hit::Pick).chain([Hit::Level]) {
				let rect = input.rect_of(&hit).expect("drawn");
				assert!(rect.left >= view.left - 5.0 && rect.right <= view.right + 5.0);
				assert!(rect.top >= last - 7.0, "{hit:?} after the one before");
				last = rect.top;
			}
			assert!(foot.top > last && foot.bottom <= view.bottom);
		}
	}

	#[test]
	fn a_list_too_tall_scrolls_and_its_choices_answer_where_they_show() {
		let mut input = Input::default();
		let view = Rect::from_xywh(10.0, 10.0, 900.0, 200.0);
		drawn(&input, view, 12, false);
		let hidden = input.rect_of(&Hit::Level);
		assert!(hidden.is_none_or(|rect| rect.is_empty()), "out of view");
		for _ in 0..40 {
			input.wheel(view.center(), -1.0);
		}
		while input.animating() {
			input.tick();
		}
		drawn(&input, view, 12, false);
		let slider = input.rect_of(&Hit::Level).expect("scrolled to");
		assert!(slider.top >= view.top && slider.bottom <= view.bottom);
		input.press(slider.center());
		assert!(matches!(input.sliding(), Some((Hit::Level, _))));
	}

	#[test]
	fn a_narrow_list_puts_its_choices_under_the_help() {
		let mut surface = skia_safe::surfaces::raster_n32_premul((10, 10)).expect("a surface");
		let (text, input) = (Text::new(), Input::default());
		let ui = Ui::new(surface.canvas(), &text, &input, Rect::from_wh(10.0, 10.0));
		assert!(ui.settings_beside(&rows(2), 900.0));
		assert!(!ui.settings_beside(&rows(2), 500.0));
	}
}
