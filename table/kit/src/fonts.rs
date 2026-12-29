//! The fonts: the theme's two faces shipped with every build (Inter and Fraunces), the
//! system's behind them on the desktop, and in the browser, which has no system fonts, the
//! symbols Inter lacks (parts of Noto Sans Symbols 2 and Noto Sans Math, cut to their arrows,
//! shapes and signs by `ax.py table fonts`). All under the SIL Open Font License
//! (`assets/fonts/`).

use skia_safe::{FontMgr, FontStyle, Typeface};

/// The font manager: the system's on the desktop, the bundled fonts in the browser.
pub fn font_manager() -> FontMgr {
	#[cfg(not(target_arch = "wasm32"))]
	{
		FontMgr::new()
	}
	#[cfg(target_arch = "wasm32")]
	{
		web_fonts::manager()
	}
}

/// A font that has `letter`, which the main font lacks (arrows, symbols).
pub fn fallback(
	manager: &FontMgr,
	family: &str,
	style: FontStyle,
	letter: char,
) -> Option<Typeface> {
	#[cfg(target_arch = "wasm32")]
	{
		let _ = (manager, family, style);
		web_fonts::fallback(letter)
	}
	#[cfg(not(target_arch = "wasm32"))]
	{
		manager.match_family_style_character(family, style, &[], letter as i32)
	}
}

/// The theme's two faces, shipped with the client (SIL Open Font License, `assets/fonts/`): Inter for
/// text and Fraunces for display, cut to what the client shows and to the weights the theme uses (`ax.py table fonts`).
pub mod bundled {
	use skia_safe::font_arguments::VariationPosition;
	use skia_safe::font_arguments::variation_position::Coordinate;
	use skia_safe::textlayout::TypefaceFontProvider;
	use skia_safe::{FontArguments, FontMgr, FourByteTag, Typeface};

	const INTER: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");
	const FRAUNCES: &[u8] = include_bytes!("../assets/fonts/Fraunces.ttf");

	/// The text face's weights: regular and the bold of buttons, names and tags.
	pub const TEXT_WEIGHTS: [f32; 2] = [400.0, 600.0];
	/// The display face's weight.
	pub const DISPLAY_WEIGHT: f32 = 600.0;

	thread_local! {
		/// The text face in its two weights (`TEXT_WEIGHTS`) and the display face, made once:
		/// a line, a paragraph and every `Text` draw with the same objects, so each glyph is
		/// kept once.
		static FACES: [Option<Typeface>; 3] = faces();
	}

	fn faces() -> [Option<Typeface>; 3] {
		let inter = read(INTER);
		let weighted = |weight: f32| at(inter.as_ref(), &[(Coordinate::wght, weight)]);
		let display = at(
			read(FRAUNCES).as_ref(),
			&[
				(Coordinate::wght, DISPLAY_WEIGHT),
				(FourByteTag::from_chars('W', 'O', 'N', 'K'), 0.0),
				(FourByteTag::from_chars('S', 'O', 'F', 'T'), 0.0),
			],
		);
		[
			weighted(TEXT_WEIGHTS[0]),
			weighted(TEXT_WEIGHTS[1]),
			display,
		]
	}

	/// A built-in font file as a face: the program's own bytes are read in place, not copied.
	pub(super) fn read(bytes: &'static [u8]) -> Option<Typeface> {
		FontMgr::new().new_from_data(skia_safe::Data::new_with_owner(bytes), None)
	}

	/// `face` at a weight (and other axes), or `None` when the font can't be read.
	fn at(face: Option<&Typeface>, axes: &[(FourByteTag, f32)]) -> Option<Typeface> {
		let face = face?;
		let coordinates: Vec<Coordinate> = axes
			.iter()
			.map(|(axis, value)| Coordinate {
				axis: *axis,
				value: *value,
			})
			.collect();
		let arguments = FontArguments::new().set_variation_design_position(VariationPosition {
			coordinates: &coordinates,
		});
		face.clone_with_arguments(&arguments)
			.or_else(|| Some(face.clone()))
	}

	/// The text face, regular.
	pub fn regular() -> Option<Typeface> {
		FACES.with(|faces| faces[0].clone())
	}

	/// The text face, bold (buttons, names, tags).
	pub fn bold() -> Option<Typeface> {
		FACES.with(|faces| faces[1].clone())
	}

	/// The display face: semibold, its calm ("not wonky", hard) shapes.
	pub fn display() -> Option<Typeface> {
		FACES.with(|faces| faces[2].clone())
	}

	/// A font manager with the text face in both weights and the display face, for laid-out
	/// text (rules text).
	pub fn provider() -> TypefaceFontProvider {
		let mut provider = TypefaceFontProvider::new();
		for face in [regular(), bold()].into_iter().flatten() {
			provider.register_typeface(face, Some(crate::theme::FACE_TEXT));
		}
		if let Some(face) = display() {
			provider.register_typeface(face, Some(crate::theme::FACE_DISPLAY));
		}
		provider
	}
}

#[cfg(target_arch = "wasm32")]
mod web_fonts {
	use skia_safe::textlayout::TypefaceFontProvider;
	use skia_safe::{FontMgr, Typeface};

	const SYMBOLS: &[u8] = include_bytes!("../assets/fonts/NotoSansSymbols2-Regular.ttf");
	const MATH: &[u8] = include_bytes!("../assets/fonts/NotoSansMath-Regular.ttf");

	thread_local! {
		static FALLBACKS: Vec<Typeface> = [SYMBOLS, MATH]
			.into_iter()
			.filter_map(super::bundled::read)
			.collect();
	}

	/// A provider holding the bundled faces, matched by family and weight: the theme's
	/// text face stands for the system's.
	pub fn manager() -> FontMgr {
		let mut provider = TypefaceFontProvider::new();
		for typeface in [super::bundled::regular(), super::bundled::bold()]
			.into_iter()
			.flatten()
		{
			provider.register_typeface(typeface, Some(crate::theme::FACE_TEXT));
		}
		// The faces read for `fallback`, not read a second time.
		FALLBACKS.with(|faces| {
			for typeface in faces {
				let family = typeface.family_name();
				provider.register_typeface(typeface.clone(), Some(family.as_str()));
			}
		});
		provider.into()
	}

	pub fn fallback(letter: char) -> Option<Typeface> {
		FALLBACKS.with(|faces| {
			faces
				.iter()
				.find(|face| face.unichar_to_glyph(letter as i32) != 0)
				.cloned()
		})
	}
}
