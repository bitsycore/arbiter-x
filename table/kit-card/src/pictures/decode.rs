//! Decoding: the size a picture is needed at, and its file as an image of that size.

use skia_safe::{
	AlphaType, Codec, ColorType, CubicResampler, Data, Image, ImageInfo, Paint, Rect,
	SamplingOptions, image::CachingHint, images, surfaces,
};

use super::Other;

/// The smallest size decoded, in eighths: below it, mipmaps do better than a smaller decode.
pub const SMALLEST: u8 = 2;

/// The long side of a printed card over its short side.
const RATIO: f32 = 1.4;

/// The size, in eighths of a file whose long side is `full`, that reaches `long` device pixels.
pub fn eighths(long: f32, full: f32) -> u8 {
	((8.0 * long / full.max(1.0)).ceil() as i64).clamp(i64::from(SMALLEST), 8) as u8
}

/// The long side, in device pixels, a card's picture needs for its part `part` (fractions of
/// it, upright) to cover `dest` (width and height), for a card printed upright or `sideways`.
pub(super) fn needed(dest: (f32, f32), part: Rect, sideways: bool) -> f32 {
	let across = dest.0 / part.width().max(0.01);
	let down = dest.1 / part.height().max(0.01);
	if sideways {
		across.max(down * RATIO)
	} else {
		(across * RATIO).max(down)
	}
}

/// The picture of a file at its own size, decoded now.
pub fn whole(bytes: &[u8], other: Option<Other>) -> Option<Image> {
	decoded(bytes, false, 8, other)
}

/// The picture of a file at `eighths` of its size, turned upright when it is `sideways` and
/// stored on its side. A JPEG decodes at that size directly; what cannot is scaled down.
pub(super) fn decoded(
	bytes: &[u8],
	sideways: bool,
	eighths: u8,
	other: Option<Other>,
) -> Option<Image> {
	if let Some(image) = other.and_then(|other| other(bytes)) {
		let full = image.width().max(image.height());
		return sized(image, full, sideways, eighths);
	}
	let mut codec = Codec::from_data(Data::new_copy(bytes))?;
	let full = codec.dimensions();
	let full = full.width.max(full.height);
	let size = codec.get_scaled_dimensions(f32::from(eighths) / 8.0);
	let info = codec.info().with_dimensions(size);
	let image = codec.get_image(info, None).ok();
	let image = image.or_else(|| Image::from_encoded(Data::new_copy(bytes)))?;
	sized(image, full, sideways, eighths)
}

/// A decoded picture whose long side is `full` in its file, brought to `eighths` of it, upright,
/// with its mipmaps.
pub(super) fn sized(mut image: Image, full: i32, sideways: bool, eighths: u8) -> Option<Image> {
	let long = image.width().max(image.height());
	let wanted = ((full as f32 * f32::from(eighths) / 8.0).round() as i32).max(1);
	if long > wanted + 1 {
		image = shrunk(&image, wanted as f32 / long as f32)?;
	}
	if sideways && image.height() > image.width() {
		image = upright(&image)?;
	}
	let image = image
		.make_raster_image(None, CachingHint::Allow)
		.unwrap_or(image);
	Some(image.with_default_mipmaps().unwrap_or(image))
}

/// A picture from its pixels: red, green, blue and alpha, not premultiplied, row by row.
pub fn from_rgba((width, height): (usize, usize), pixels: Vec<u8>) -> Option<Image> {
	let row = width.checked_mul(4)?;
	if pixels.is_empty() || Some(pixels.len()) != row.checked_mul(height) {
		return None;
	}
	let info = ImageInfo::new(
		(i32::try_from(width).ok()?, i32::try_from(height).ok()?),
		ColorType::RGBA8888,
		AlphaType::Unpremul,
		None,
	);
	images::raster_from_data(&info, Data::new_with_owner(pixels), row)
}

fn shrunk(image: &Image, factor: f32) -> Option<Image> {
	let side = |side: i32| ((side as f32 * factor).round() as i32).max(1);
	let (width, height) = (side(image.width()), side(image.height()));
	let mut surface = surfaces::raster_n32_premul((width, height))?;
	surface.canvas().draw_image_rect_with_sampling_options(
		image,
		None,
		Rect::from_iwh(width, height),
		SamplingOptions::from(CubicResampler::mitchell()),
		&Paint::default(),
	);
	Some(surface.image_snapshot())
}

/// A picture stored a quarter turn counterclockwise (its words reading upward), turned back.
fn upright(image: &Image) -> Option<Image> {
	let (width, height) = (image.width(), image.height());
	let mut surface = surfaces::raster_n32_premul((height, width))?;
	let canvas = surface.canvas();
	canvas.translate((height as f32, 0.0));
	canvas.rotate(90.0, None);
	canvas.draw_image(image, (0, 0), None);
	Some(surface.image_snapshot())
}
