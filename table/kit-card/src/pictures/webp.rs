//! WebP pictures, decoded in Rust: Skia here is built without its WebP decoder.

use std::io::Cursor;

use skia_safe::Image;

use super::from_rgba;

/// Whether `bytes` are a WebP file (`RIFF`, a size, `WEBP`).
fn is_webp(bytes: &[u8]) -> bool {
	bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

/// A WebP image, decoded in Rust into a raster image; none for any other file.
pub fn decode_webp(bytes: &[u8]) -> Option<Image> {
	if !is_webp(bytes) {
		return None;
	}
	let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
	let (width, height) = decoder.dimensions();
	let (width, height) = (width as usize, height as usize);
	let read = decoder.output_buffer_size()?;
	let count = width.checked_mul(height)?;
	let mut rgba = vec![0; count.checked_mul(4)?];
	decoder.read_image(rgba.get_mut(..read)?).ok()?;
	if !decoder.has_alpha() {
		if read != count * 3 {
			return None;
		}
		// Three bytes a pixel widened to four in place, from the last pixel back.
		for at in (0..count).rev() {
			let pixel = [rgba[at * 3], rgba[at * 3 + 1], rgba[at * 3 + 2], 255];
			rgba[at * 4..at * 4 + 4].copy_from_slice(&pixel);
		}
	}
	from_rgba((width, height), rgba)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::pictures::whole;

	/// A WebP image (here lossless, as `image-webp` writes) decodes like a JPEG.
	#[test]
	fn webp_art_decodes() {
		let (width, height) = (8u32, 12u32);
		let rgba: Vec<u8> = (0..width * height)
			.flat_map(|_| [200u8, 30, 60, 255])
			.collect();
		let mut webp = Vec::new();
		image_webp::WebPEncoder::new(&mut webp)
			.encode(&rgba, width, height, image_webp::ColorType::Rgba8)
			.unwrap();
		assert!(is_webp(&webp));
		let image = whole(&webp, Some(decode_webp)).unwrap();
		assert_eq!((image.width(), image.height()), (8, 12));
	}

	/// A WebP image without alpha (three bytes a pixel) keeps each pixel's color.
	#[test]
	fn webp_art_without_alpha_keeps_its_colors() {
		let (width, height) = (5u32, 3u32);
		let rgb: Vec<u8> = (0..width * height)
			.flat_map(|at| [at as u8 * 10, 200 - at as u8, 7])
			.collect();
		let mut webp = Vec::new();
		image_webp::WebPEncoder::new(&mut webp)
			.encode(&rgb, width, height, image_webp::ColorType::Rgb8)
			.unwrap();
		let image = decode_webp(&webp).unwrap();
		let pixmap = image.peek_pixels().unwrap();
		let bytes = pixmap.bytes().unwrap();
		for at in 0..(width * height) as usize {
			assert_eq!(bytes[at * 4..at * 4 + 3], rgb[at * 3..at * 3 + 3]);
			assert_eq!(bytes[at * 4 + 3], 255);
		}
	}

	/// Another format, and a file cut short, are no WebP picture.
	#[test]
	fn what_is_not_webp_is_left_to_others() {
		assert!(decode_webp(b"\xff\xd8\xffpicture").is_none());
		assert!(decode_webp(b"RIFF\0\0\0\0WEBPVP8 ").is_none());
	}
}
