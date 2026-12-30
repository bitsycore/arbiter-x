//! A screenshot asked for on the command line: its options are the same for every game (`--shot
//! FILE.png [--size WxH] [--insets TOP,BOTTOM]`), and are taken out of the line before a game
//! reads the rest of it.

use crate::client::Client;

/// A picture to write in place of opening a window.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
	pub file: String,
	/// The screen's size in pixels.
	pub size: (i32, i32),
	/// What its own bars cover at the top and bottom, in pixels (a phone's).
	pub insets: (f32, f32),
}

/// Takes the screenshot's options out of the line. With one asked, the player's files are read
/// only from now on: what is played for a picture is not theirs.
pub fn take(args: &mut Vec<String>) -> Result<Option<Shot>, String> {
	let shot = read(args)?;
	if shot.is_some() {
		crate::platform::files::read_only();
	}
	Ok(shot)
}

fn read(args: &mut Vec<String>) -> Result<Option<Shot>, String> {
	let file = option(args, "--shot", "FILE.png")?;
	let size = pair(args, "--size", 'x', "WxH")?.unwrap_or((1600, 900));
	if size.0 < 1 || size.1 < 1 {
		return Err("--size WxH".into());
	}
	let insets = pair(args, "--insets", ',', "TOP,BOTTOM")?.unwrap_or((0.0, 0.0));
	Ok(file.map(|file| Shot { file, size, insets }))
}

impl Shot {
	/// The client as it is now, as a PNG.
	pub fn png(&self, client: &mut dyn Client) -> Vec<u8> {
		crate::shot_png(client, self.size.0, self.size.1, self.insets)
	}

	/// Writes the picture and says where.
	pub fn write(&self, client: &mut dyn Client) -> Result<(), String> {
		let file = &self.file;
		std::fs::write(file, self.png(client)).map_err(|error| format!("{file}: {error}"))?;
		println!("wrote {file}");
		Ok(())
	}
}

/// Takes `name` and its value out of the line; `value` is what the message asks for when there
/// is none after it.
pub(crate) fn option(
	args: &mut Vec<String>,
	name: &str,
	value: &str,
) -> Result<Option<String>, String> {
	let Some(at) = args.iter().position(|arg| arg == name) else {
		return Ok(None);
	};
	if at + 1 >= args.len() {
		return Err(format!("{name} {value}"));
	}
	args.remove(at);
	Ok(Some(args.remove(at)))
}

fn pair<T: std::str::FromStr>(
	args: &mut Vec<String>,
	name: &str,
	between: char,
	value: &str,
) -> Result<Option<(T, T)>, String> {
	let Some(given) = option(args, name, value)? else {
		return Ok(None);
	};
	let two = (given.split_once(between))
		.and_then(|(one, two)| Some((one.parse().ok()?, two.parse().ok()?)));
	two.map(Some).ok_or_else(|| format!("{name} {value}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn line(words: &str) -> Vec<String> {
		words.split_whitespace().map(str::to_string).collect()
	}

	#[test]
	fn a_screenshot_takes_its_options_and_leaves_the_games() {
		let mut args = line("7 --shot a.png --after 3 --size 390x844 --insets 47,34 --vs annie");
		let shot = read(&mut args).expect("a line").expect("a screenshot");
		assert_eq!((shot.file.as_str(), shot.size), ("a.png", (390, 844)));
		assert_eq!(shot.insets, (47.0, 34.0));
		assert_eq!(args, line("7 --after 3 --vs annie"));

		let mut plain = line("7 --bot hard");
		assert_eq!(read(&mut plain), Ok(None));
		assert_eq!(plain, line("7 --bot hard"));
	}

	#[test]
	fn what_a_screenshot_does_not_understand_is_said() {
		for (words, said) in [
			("--shot", "--shot FILE.png"),
			("--shot a.png --size 1600", "--size WxH"),
			("--shot a.png --size 0x900", "--size WxH"),
			("--shot a.png --size widexhigh", "--size WxH"),
			("--insets 4", "--insets TOP,BOTTOM"),
		] {
			assert_eq!(read(&mut line(words)), Err(said.to_string()), "{words}");
		}
	}
}
