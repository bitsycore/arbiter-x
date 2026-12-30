//! What a program is built from, for an About page and a report: its build, the system it
//! runs on, how it draws, and every library's version (the shell's own, then each game's:
//! `Entry::libraries`). A game's page adds its own sections (its packs) and draws them all
//! with [`page`].

use std::sync::atomic::{AtomicU8, Ordering};

use arbiter_x_kit::layout::{Area, split_row};
use arbiter_x_kit::theme::look;
use arbiter_x_kit::ui::Style;
use arbiter_x_kit::widgets::Ui;
use skia_safe::Rect;

/// Where the project's source is.
pub const SOURCE: &str = "https://github.com/bitsycore/arbiter-x";

/// A library's name and version, as its `version_info()` gives them.
pub type Library = (&'static str, &'static str);

/// A group of facts under a title: each a name and its value.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
	pub title: String,
	pub facts: Vec<(String, String)>,
}

impl Section {
	pub fn new(title: &str) -> Section {
		Section {
			title: title.to_string(),
			facts: Vec::new(),
		}
	}

	pub fn fact(mut self, name: &str, value: impl Into<String>) -> Section {
		self.facts.push((name.to_string(), value.into()));
		self
	}
}

/// How a host draws its frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drawing {
	Cpu = 1,
	OpenGl,
	Metal,
	/// A browser's GPU (WebGPU, else WebGL2).
	Web,
}

/// What the host said it draws with (0: not said yet).
static DRAWING: AtomicU8 = AtomicU8::new(0);

/// A host says how it draws, once it knows.
pub fn set_drawing(drawing: Drawing) {
	DRAWING.store(drawing as u8, Ordering::Relaxed);
}

/// How this program draws, in words.
pub fn drawing() -> &'static str {
	match DRAWING.load(Ordering::Relaxed) {
		1 => "CPU",
		2 => "GPU (OpenGL)",
		3 => "GPU (Metal)",
		4 => "GPU (browser)",
		_ => "unknown",
	}
}

/// The shell's own libraries.
pub fn libraries() -> Vec<Library> {
	vec![
		crate::version_info(),
		arbiter_x_kit::version_info(),
		arbiter_x_play::version_info(),
		arbiter_x_kernel::version_info(),
	]
}

/// Every library of this program, each once: the shell's, then each game's.
pub fn all_libraries() -> Vec<Library> {
	let mut all = libraries();
	for entry in crate::games::entries() {
		for library in entry.libraries() {
			if !all.contains(&library) {
				all.push(library);
			}
		}
	}
	all
}

/// What any program says of itself: the build and where it runs, then its libraries.
pub fn sections() -> Vec<Section> {
	let games: Vec<&str> = crate::games::entries()
		.iter()
		.map(|entry| entry.game().name)
		.collect();
	let program = Section::new("AxTable")
		.fact("Build", crate::BUILD)
		.fact("Sources", crate::SOURCES)
		.fact(
			"System",
			format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
		)
		.fact("Drawing", drawing())
		.fact("Games", games.join(", "));
	let mut libraries = Section::new("Libraries");
	for (name, version) in all_libraries() {
		libraries = libraries.fact(name, version);
	}
	vec![program, libraries]
}

/// The sections as plain text, for the clipboard and a report.
pub fn report(sections: &[Section]) -> String {
	let mut text = String::new();
	for section in sections {
		if !text.is_empty() {
			text.push('\n');
		}
		text.push_str(&section.title);
		text.push('\n');
		for (name, value) in &section.facts {
			text.push_str(&format!("  {name}: {value}\n"));
		}
	}
	text
}

const TITLE_H: f32 = 34.0;
const ROW_H: f32 = 28.0;
const GAP: f32 = 18.0;
/// Around what a panel holds, and past it for the scroll bar.
const PAD: (f32, f32) = (18.0, 16.0);
const BAR_W: f32 = 11.0;
/// The buttons under the facts, with the room over them, and the note under all.
const LINKS_H: f32 = 44.0;
const LINKS_GAP: f32 = 24.0;
const NOTE_H: f32 = 40.0;

/// The height a panel takes to show all of [`page`] at once.
pub fn page_height(sections: &[Section], links: usize, note: &str) -> f32 {
	content_height(sections, links, note) + 2.0 * PAD.1
}

fn content_height(sections: &[Section], links: usize, note: &str) -> f32 {
	let links = if links > 0 { LINKS_GAP + LINKS_H } else { 0.0 };
	let note = if note.is_empty() { 0.0 } else { NOTE_H };
	height(sections) + links + note
}

/// An About page's body: `sections` in a panel that scrolls (as `list`) where they do not fit,
/// under them the ways out as buttons, each with its words, then a note.
pub fn page<H: Clone + PartialEq>(
	ui: &Ui<H>,
	panel: Rect,
	sections: &[Section],
	list: H,
	links: &[(&str, H)],
	note: &str,
) {
	arbiter_x_kit::ui::panel(ui.canvas, panel, false);
	let mut view = panel.pad_xy(PAD.0, PAD.1);
	view.right += BAR_W;
	let deep = content_height(sections, links.len(), note);
	ui.scroll(list, view, deep, |content| {
		let width = content.width() - BAR_W;
		let area = Rect::from_xywh(content.left, content.top, width, deep);
		draw(ui, area, sections);
		let mut top = area.top + height(sections);
		if !links.is_empty() {
			let row = Rect::from_xywh(area.left, top + LINKS_GAP, width, LINKS_H);
			for ((label, hit), rect) in links.iter().zip(split_row(row, links.len(), 12.0)) {
				ui.button(rect, label, Style::Normal, hit.clone());
			}
			top = row.bottom;
		}
		if !note.is_empty() {
			let line = Rect::from_xywh(area.left, top + 14.0, width, 18.0);
			let look = look::small().color(crate::theme::ink_muted());
			ui.text(line, note, look.center());
		}
	});
}

/// The height [`draw`] takes for `sections`.
fn height(sections: &[Section]) -> f32 {
	let rows: usize = sections.iter().map(|section| section.facts.len()).sum();
	sections.len() as f32 * (TITLE_H + GAP) + rows as f32 * ROW_H - GAP
}

/// Draws `sections` from the top of `area`: each title with its rule, then a row a fact, its
/// name at the left and its value at the right.
fn draw<H: Clone + PartialEq>(ui: &Ui<H>, area: Rect, sections: &[Section]) {
	let mut top = area.top;
	for section in sections {
		let title = Rect::from_xywh(area.left, top, area.width(), TITLE_H);
		if ui.visible(title) {
			ui.section(title, &section.title);
		}
		top += TITLE_H;
		for (name, value) in &section.facts {
			let row = Rect::from_xywh(area.left, top, area.width(), ROW_H);
			top += ROW_H;
			if !ui.visible(row) {
				continue;
			}
			let name_w = (row.width() * 0.45).min(260.0);
			ui.text(
				Rect::from_xywh(row.left, row.top, name_w, ROW_H),
				name,
				look::body().color(crate::theme::ink_muted()),
			);
			ui.text(
				Rect::from_ltrb(row.left + name_w + 12.0, row.top, row.right, row.bottom),
				value,
				look::body().right(),
			);
		}
		top += GAP;
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_report_names_the_build_and_every_library_once() {
		let sections = sections();
		let text = report(&sections);
		assert!(text.contains(&format!("Build: {}", crate::BUILD)), "{text}");
		for (name, version) in libraries() {
			assert_eq!(text.matches(&format!("  {name}: {version}\n")).count(), 1);
		}
		assert_eq!(
			height(&sections),
			2.0 * TITLE_H + GAP + (5 + all_libraries().len()) as f32 * ROW_H
		);
	}
}
