//! Text on a Skia canvas in the theme's faces: one line that fits a box, measured widths, small
//! caps labels, and the fonts found for characters the main face lacks. No game in it: a game's
//! own painter holds a `Text` and adds what its cards need.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::cache::{Hashed, key_of};
use crate::draw::fill;
use skia_safe::textlayout::FontCollection;
use skia_safe::{Canvas, Color, Font, FontMgr, FontStyle, Rect, Typeface};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
	Left,
	Center,
	Right,
}

/// A face of the theme: the text face (regular or bold) or the display face (titles, place and
/// card names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
	Regular,
	Bold,
	Display,
}

impl Face {
	pub fn of(bold: bool) -> Face {
		if bold { Face::Bold } else { Face::Regular }
	}
}

// ==================
// MARK: Look
// ==================

/// How a line of text looks: its size, color, face and where it sits in its box. Built at
/// compile time (`const`), so a screen names a look and changes one thing of it, and nothing
/// is worked out while drawing: `ui.text(rect, "Decks", look::head().center())`. The theme's
/// looks by name: `theme::look`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
	pub size: f32,
	pub color: Color,
	pub face: Face,
	pub align: Align,
}

impl Look {
	/// Regular text, at the left.
	pub const fn new(size: f32, color: Color) -> Look {
		Look {
			size,
			color,
			face: Face::Regular,
			align: Align::Left,
		}
	}

	pub const fn size(mut self, size: f32) -> Look {
		self.size = size;
		self
	}

	pub const fn color(mut self, color: Color) -> Look {
		self.color = color;
		self
	}

	pub const fn face(mut self, face: Face) -> Look {
		self.face = face;
		self
	}

	pub const fn bold(self) -> Look {
		self.face(Face::Bold)
	}

	/// Bold or regular, by a condition (a row that is the chosen one).
	pub const fn weight(self, bold: bool) -> Look {
		self.face(if bold { Face::Bold } else { Face::Regular })
	}

	/// The display face (titles, names).
	pub const fn display(self) -> Look {
		self.face(Face::Display)
	}

	pub const fn align(mut self, align: Align) -> Look {
		self.align = align;
		self
	}

	pub const fn center(self) -> Look {
		self.align(Align::Center)
	}

	pub const fn right(self) -> Look {
		self.align(Align::Right)
	}
}

/// A count with its thousands apart: "12,480".
pub fn grouped(count: usize) -> String {
	let digits = count.to_string();
	let mut out = String::with_capacity(digits.len() + digits.len() / 3);
	for (index, digit) in digits.chars().enumerate() {
		if index > 0 && (digits.len() - index).is_multiple_of(3) {
			out.push(',');
		}
		out.push(digit);
	}
	out
}

/// The fonts and the text layout engine, made once.
pub struct Text {
	regular: Typeface,
	bold: Typeface,
	/// The display face: Fraunces when installed, else a system serif, else the bold text face.
	display: Typeface,
	pub collection: FontCollection,
	pub family: String,
	manager: FontMgr,
	/// Fonts found for characters the main font lacks ("→"), per character and weight.
	fallback: RefCell<HashMap<(char, bool), Option<Typeface>>>,
	/// Layers already drawn (`layer`), as images at their size on screen.
	layers: crate::cache::ImageCache,
	/// The player's text size, as a factor: lines grow where their place has room (`line`).
	scale: std::cell::Cell<f32>,
	/// Widths already measured, by text (its hash), size and face (`sized`): a frame asks
	/// the same ones again (a line that fits is measured twice, one that shrinks ten times).
	widths: RefCell<Hashed<f32>>,
	/// Lines too long for their place, by text, place, size and face: what is shown of each
	/// (its start and "…") and how wide that is.
	cuts: RefCell<Hashed<(Rc<str>, f32)>>,
	/// The faces at the sizes already asked.
	fonts: RefCell<HashMap<(Face, u32), Font>>,
	/// The faces of `fallback` at the sizes already asked, by typeface id and size.
	others: RefCell<HashMap<(u32, u32), Font>>,
}

/// How many measured widths, cut lines and sized fonts are kept before starting over (a
/// size that moves, as a number that pops, asks new ones at every frame).
const WIDTHS_KEPT: usize = 8192;
const CUTS_KEPT: usize = 1024;
const FONTS_KEPT: usize = 256;

/// What names a measured width: the text's hash, with the size and the face mixed in.
fn sized(hash: u64, size: f32, face: Face) -> u64 {
	let look = u64::from(size.to_bits()) | ((face as u64) << 32);
	hash ^ look.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// A typeface at a size, set as every line is drawn. Text is laid out in design units and
/// scaled to the window afterward: hinting would snap each advance to a whole unit first
/// (FreeType does, in the browser), and the scale makes those errors visible as gaps inside
/// words. Unhinted, exact advances instead.
fn unhinted(typeface: Typeface, size: f32) -> Font {
	let mut font = Font::from_typeface(typeface, size);
	font.set_subpixel(true);
	font.set_hinting(skia_safe::FontHinting::None);
	font.set_linear_metrics(true);
	font
}

/// A phone or tablet build, or a browser's page: smaller caches, as the system ends an app
/// (or a tab) that holds too much.
const TIGHT: bool = cfg!(any(
	target_os = "android",
	target_os = "ios",
	target_arch = "wasm32"
));

/// How wide a title in capitals is, for its size (`theme::Display::Capitals`).
const CAPITALS_WIDTH: f32 = 0.9;

fn in_capitals(face: Face) -> bool {
	face == Face::Display && theme::material().display == theme::Display::Capitals
}

/// A line as its face says it: in capitals for a theme whose titles are.
fn said(text: &str, face: Face) -> std::borrow::Cow<'_, str> {
	if in_capitals(face) {
		text.to_uppercase().into()
	} else {
		text.into()
	}
}

/// How many bytes of drawn layers are kept; less on a phone, a tablet or a page.
const LAYER_CACHE_BYTES: usize = if TIGHT { 24 << 20 } else { 64 << 20 };

impl Default for Text {
	fn default() -> Text {
		Text::new()
	}
}

impl Text {
	pub fn new() -> Text {
		let manager = crate::fonts::font_manager();
		let family = [
			theme::FACE_TEXT,
			"Segoe UI",
			"Helvetica Neue",
			"Noto Sans",
			"DejaVu Sans",
			"Arial",
		]
		.into_iter()
		.find(|name| {
			manager
				.match_family_style(name, FontStyle::normal())
				.is_some()
		})
		.unwrap_or("Arial");
		let pick = |style: FontStyle| {
			manager
				.match_family_style(family, style)
				.or_else(|| manager.legacy_make_typeface(None, style))
				.expect("a system font")
		};
		let semibold = FontStyle::new(
			skia_safe::font_style::Weight::SEMI_BOLD,
			skia_safe::font_style::Width::NORMAL,
			skia_safe::font_style::Slant::Upright,
		);
		let display = [
			theme::FACE_DISPLAY,
			"Charter",
			"Georgia",
			"Noto Serif",
			"DejaVu Serif",
			"Times New Roman",
		]
		.into_iter()
		.find_map(|name| {
			manager
				.match_family_style(name, semibold)
				.or_else(|| manager.match_family_style(name, FontStyle::bold()))
		})
		.unwrap_or_else(|| pick(FontStyle::bold()));
		// The bundled faces win; the system's (or, in a browser, Noto) are the fallback. A
		// line and a paragraph draw with the same faces: the provider holds these ones.
		let bundled = crate::fonts::bundled::provider();
		let regular = crate::fonts::bundled::regular();
		let bold = crate::fonts::bundled::bold();
		let (regular, bold, family) = match (regular, bold) {
			(Some(regular), Some(bold)) => (regular, bold, theme::FACE_TEXT),
			_ => (pick(FontStyle::normal()), pick(FontStyle::bold()), family),
		};
		let display = crate::fonts::bundled::display().unwrap_or(display);
		let mut collection = FontCollection::new();
		collection.set_asset_font_manager(Some(FontMgr::from(bundled)));
		collection.set_default_font_manager(manager.clone(), None);
		Text {
			regular,
			bold,
			display,
			collection,
			family: family.to_string(),
			manager,
			fallback: Default::default(),
			layers: crate::cache::ImageCache::new(LAYER_CACHE_BYTES),
			scale: std::cell::Cell::new(1.0),
			widths: Default::default(),
			cuts: Default::default(),
			fonts: Default::default(),
			others: Default::default(),
		}
	}

	/// Sets the player's text size (1: as designed). A line grows by it as far as its place
	/// is tall enough, and still shrinks to its width: nothing is laid out again.
	pub fn set_scale(&self, scale: f32) {
		self.scale.set(scale.clamp(1.0, 1.5));
	}

	pub fn scale(&self) -> f32 {
		self.scale.get()
	}

	/// A layer that only changes with the window's size (the lit table): drawn once into an
	/// image at the size it has on screen, then copied. `key` names it and what changes it.
	pub fn layer(&self, canvas: &Canvas, rect: Rect, key: &str, draw: impl FnOnce(&Canvas, Rect)) {
		self.layers.cached(canvas, rect, 0.0, key, draw);
	}

	/// `layer` named by a hash (`cache::key_of_args`): no text is built for a layer drawn at
	/// every frame.
	pub fn layer_keyed(
		&self,
		canvas: &Canvas,
		rect: Rect,
		key: u64,
		draw: impl FnOnce(&Canvas, Rect),
	) {
		self.layers
			.keyed_when(canvas, rect, 0.0, key, |canvas, rect| {
				draw(canvas, rect);
				true
			});
	}

	/// Lets go of the drawn layers (low memory, a new window size).
	pub fn forget_layers(&self) {
		self.layers.clear();
		crate::cache::forget_thread();
	}

	/// While on, no new layer is kept (`ImageCache::set_passing`).
	pub fn set_passing(&self, on: bool) {
		self.layers.set_passing(on);
		crate::ui::set_glows_passing(on);
	}

	fn face_font(&self, face: Face, size: f32) -> Font {
		let key = (face, size.to_bits());
		if let Some(font) = self.fonts.borrow().get(&key) {
			return font.clone();
		}
		let font = self.new_font(face, size);
		let mut fonts = self.fonts.borrow_mut();
		if fonts.len() >= FONTS_KEPT {
			fonts.clear();
		}
		fonts.insert(key, font.clone());
		font
	}

	fn new_font(&self, face: Face, size: f32) -> Font {
		let typeface = match face {
			Face::Regular => &self.regular,
			Face::Bold => &self.bold,
			Face::Display if in_capitals(face) => {
				let mut font = unhinted(self.bold.clone(), size);
				font.set_scale_x(CAPITALS_WIDTH);
				return font;
			}
			Face::Display => &self.display,
		};
		unhinted(typeface.clone(), size)
	}

	/// A face of `fallback` at `size`, set as the main one is (kept: asked at every frame).
	fn other_font(&self, other: &Typeface, size: f32) -> Font {
		let key = (other.unique_id(), size.to_bits());
		if let Some(font) = self.others.borrow().get(&key) {
			return font.clone();
		}
		let font = unhinted(other.clone(), size);
		let mut others = self.others.borrow_mut();
		if others.len() >= FONTS_KEPT {
			others.clear();
		}
		others.insert(key, font.clone());
		font
	}

	/// How wide `text` is at `size` in a face, unscaled (kept: asked at every frame).
	pub fn width(&self, text: &str, size: f32, face: Face) -> f32 {
		self.width_of(text, key_of(text), size, face)
	}

	/// `width` of a text whose hash (`cache::key_of`) is known: a line asks several sizes.
	fn width_of(&self, text: &str, hash: u64, size: f32, face: Face) -> f32 {
		let key = sized(hash, size, face);
		if let Some(width) = self.widths.borrow().get(&key) {
			return *width;
		}
		let width = self.measured(text, size, face);
		let mut widths = self.widths.borrow_mut();
		if widths.len() >= WIDTHS_KEPT {
			widths.clear();
		}
		widths.insert(key, width);
		width
	}

	fn measured(&self, text: &str, size: f32, face: Face) -> f32 {
		// Plain ASCII is one run in the main font, measured without cutting it up.
		if text.is_ascii() {
			return self.face_font(face, size).measure_str(text, None).0;
		}
		let mut width = 0.0;
		self.each_run(text, size, face, |run, font, _| {
			width += font.measure_str(run, None).0
		});
		width
	}

	/// The face a letter is drawn with when the main one lacks it (arrows, symbols): a system
	/// font, found once for each letter.
	fn other_face(&self, main: &Typeface, letter: char, bold: bool) -> Option<Typeface> {
		if letter.is_ascii() || main.unichar_to_glyph(letter as i32) != 0 {
			return None;
		}
		self.fallback
			.borrow_mut()
			.entry((letter, bold))
			.or_insert_with(|| {
				let style = if bold {
					FontStyle::bold()
				} else {
					FontStyle::normal()
				};
				crate::fonts::fallback(&self.manager, &self.family, style, letter)
			})
			.clone()
	}

	/// Hands the text over in runs drawn with one font each, in order, and whether a run is
	/// the last: parts of `text` itself, nothing copied.
	fn each_run(&self, text: &str, size: f32, face: Face, mut run: impl FnMut(&str, &Font, bool)) {
		let bold = face != Face::Regular;
		let main = self.face_font(face, size);
		let typeface = main.typeface();
		let mut hand = |part: &str, other: &Option<Typeface>, last: bool| match other {
			Some(other) => run(part, &self.other_font(other, size), last),
			None => run(part, &main, last),
		};
		let (mut from, mut current) = (0, None::<Typeface>);
		for (at, letter) in text.char_indices() {
			let other = self.other_face(&typeface, letter, bold);
			if other.as_ref().map(Typeface::unique_id) != current.as_ref().map(Typeface::unique_id)
			{
				if at > from {
					hand(&text[from..at], &current, false);
				}
				(from, current) = (at, other);
			}
		}
		if text.len() > from {
			hand(&text[from..], &current, true);
		}
	}

	/// One line from `x` with its baseline at `y`, in a look (its alignment is the caller's:
	/// the line starts at `x`), at the size given: not shrunk, not scaled.
	pub fn draw_at(&self, canvas: &Canvas, text: &str, x: f32, y: f32, look: Look) {
		let (size, color, face) = (look.size, look.color, look.face);
		let paint = fill(color);
		if text.is_ascii() {
			canvas.draw_str(text, (x, y), &self.face_font(face, size), &paint);
			return;
		}
		let mut x = x;
		self.each_run(text, size, face, |run, font, last| {
			canvas.draw_str(run, (x, y), font, &paint);
			// Nothing is drawn after the last run: its width is not asked.
			if !last {
				x += font.measure_str(run, None).0;
			}
		});
	}

	/// How wide `text` is in a look, unscaled.
	pub fn look_width(&self, text: &str, look: Look) -> f32 {
		self.width(&said(text, look.face), look.size, look.face)
	}

	/// One line in `rect` in a look (`theme::look`): shrinks to fit down to 60%, then cuts
	/// with an ellipsis; centered vertically, at the player's text size where the place is
	/// tall enough for it.
	pub fn draw(&self, canvas: &Canvas, text: &str, rect: Rect, look: Look) {
		let Look {
			size,
			color,
			face,
			align,
		} = look;
		let text = &*said(text, face);
		let smallest = size * 0.6;
		let hash = key_of(text);
		// The player's text size, where the place is tall enough for it.
		let mut size = (size * self.scale.get()).min(size.max(rect.height() * 0.8));
		while size > smallest && self.width_of(text, hash, size, face) > rect.width() {
			size *= 0.92;
		}
		let width = self.width_of(text, hash, size, face);
		let cut = (width > rect.width()).then(|| self.cut(text, hash, rect.width(), size, face));
		let (shown, width) = match &cut {
			Some((shown, width)) => (&**shown, *width),
			None => (text, width),
		};
		let x = match align {
			Align::Left => rect.left,
			Align::Center => rect.center_x() - width / 2.0,
			Align::Right => rect.right - width,
		};
		let y = rect.center_y() + size * 0.36;
		self.draw_at(canvas, shown, x, y, Look::new(size, color).face(face));
	}

	/// What is shown of a line wider than `room`, and its width: the longest start that fits
	/// with "…" after it (kept: a cut line is drawn at every frame).
	fn cut(&self, text: &str, hash: u64, room: f32, size: f32, face: Face) -> (Rc<str>, f32) {
		let key = key_of((hash, room.to_bits(), size.to_bits(), face));
		if let Some(cut) = self.cuts.borrow().get(&key) {
			return cut.clone();
		}
		let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
		let start = |count: usize| {
			format!(
				"{}…",
				&text[..ends.get(count).copied().unwrap_or(text.len())]
			)
		};
		// Found by halves.
		let (mut fits, mut over) = (0, ends.len());
		while over - fits > 1 {
			let middle = (fits + over) / 2;
			if self.measured(&start(middle), size, face) > room {
				over = middle;
			} else {
				fits = middle;
			}
		}
		let shown = start(fits);
		let cut: (Rc<str>, f32) = (shown.as_str().into(), self.measured(&shown, size, face));
		let mut cuts = self.cuts.borrow_mut();
		if cuts.len() >= CUTS_KEPT {
			cuts.clear();
		}
		cuts.insert(key, cut.clone());
		cut
	}

	/// An upper-case label with letter spacing ("THEIR BASE", "LOG"), from `x` at baseline `y`.
	pub fn label(&self, canvas: &Canvas, text: &str, x: f32, y: f32, size: f32, color: Color) {
		let tracking = size * theme::LABEL_TRACKING;
		let mut x = x;
		let mut buffer = [0; 4];
		for letter in text.chars().flat_map(char::to_uppercase) {
			let letter = letter.encode_utf8(&mut buffer);
			self.draw_at(canvas, letter, x, y, Look::new(size, color).bold());
			x += self.width(letter, size, Face::Bold) + tracking;
		}
	}

	/// The width `label` takes for `text` at `size`.
	pub fn label_width(&self, text: &str, size: f32) -> f32 {
		let tracking = size * theme::LABEL_TRACKING;
		let letters = text.chars().count() as f32;
		let width = if text.chars().any(char::is_lowercase) {
			self.width(&text.to_uppercase(), size, Face::Bold)
		} else {
			self.width(text, size, Face::Bold)
		};
		width + tracking * (letters - 1.0).max(0.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_look_is_built_from_another_and_a_count_is_grouped() {
		const TITLE: Look = Look::new(theme::TEXT_BODY, theme::MIDNIGHT_GOLD.ink)
			.size(20.0)
			.display()
			.center();
		assert_eq!(
			(TITLE.size, TITLE.face, TITLE.align, TITLE.color),
			(20.0, Face::Display, Align::Center, theme::ink())
		);
		assert_eq!(theme::look::note().right().bold().face, Face::Bold);
		assert_eq!(
			[grouped(0), grouped(999), grouped(1098), grouped(1_234_567)],
			["0", "999", "1,098", "1,234,567"]
		);
	}

	#[test]
	fn a_cut_line_fits_its_place_and_is_kept() {
		let text = Text::new();
		let line = "A deck name far too long for the place it is given";
		let (shown, width) = text.cut(line, key_of(line), 80.0, 16.0, Face::Regular);
		assert!(shown.ends_with('…') && line.starts_with(shown.trim_end_matches('…')));
		assert!(shown.len() > "…".len() && width <= 80.0);
		assert_eq!(width, text.width(&shown, 16.0, Face::Regular));
		let (again, _) = text.cut(line, key_of(line), 80.0, 16.0, Face::Regular);
		assert!(Rc::ptr_eq(&shown, &again));
	}

	/// How long the text calls of a frame take: run by hand before and after a change
	/// (`cargo test --release -p arbiter-x-kit text_speed -- --ignored --nocapture`).
	#[test]
	#[ignore = "a measurement, run by hand"]
	fn text_speed() {
		let text = Text::new();
		let mut surface = skia_safe::surfaces::raster_n32_premul((800, 200)).unwrap();
		let canvas = surface.canvas();
		let lines = [
			"Play",
			"Best of 3",
			"Waiting for a player…",
			"A deck name far too long for the place it is given on a deck's box",
			"Scout, Lantern Bearer → Gate",
		];
		let time = |name: &str, run: &dyn Fn()| {
			const TIMES: u32 = 2000;
			let started = std::time::Instant::now();
			for _ in 0..TIMES {
				run();
			}
			let each = started.elapsed().as_secs_f64() * 1e6 / f64::from(TIMES);
			println!("{name:<14} {each:>8.2} µs");
		};
		let rect = Rect::from_xywh(10.0, 10.0, 180.0, 30.0);
		time("5 lines", &|| {
			for line in lines {
				text.draw(
					canvas,
					line,
					rect,
					Look::new(16.0, Color::WHITE).bold().center(),
				);
			}
		});
		time("5 widths", &|| {
			for line in lines {
				std::hint::black_box(text.width(line, 16.0, Face::Regular));
			}
		});
		let card = crate::draw::rounded(Rect::from_xywh(40.0, 20.0, 110.0, 154.0), 8.0);
		time("act_ring", &|| crate::ui::act_ring(canvas, card, false));
		time("shadow", &|| {
			crate::draw::shadow(canvas, card, 10.0, 6.0, 0.5)
		});
		let mut wide = skia_safe::surfaces::raster_n32_premul((1600, 900)).unwrap();
		let wide = wide.canvas();
		let side = Rect::from_xywh(1100.0, 100.0, 420.0, 760.0);
		time("panel", &|| crate::ui::panel(wide, side, true));
		time("plain panel", &|| crate::ui::panel(wide, side, false));
		time("well", &|| {
			crate::ui::well(wide, Rect::from_xywh(100.0, 100.0, 380.0, 300.0))
		});
		time("button", &|| {
			crate::ui::button(
				&text,
				wide,
				Rect::from_xywh(100.0, 500.0, 300.0, 64.0),
				"Start the game",
				crate::ui::Style::Primary,
				crate::ui::State::default(),
			);
		});
		time("background", &|| {
			crate::ui::background(&text, wide, Rect::from_wh(1600.0, 900.0));
		});
		time("embers", &|| {
			crate::ui::embers(wide, Rect::from_wh(1600.0, 900.0), 3.0, 40)
		});
		time("label", &|| {
			text.label(canvas, "their base", 10.0, 100.0, 11.0, Color::WHITE);
		});
	}
}
