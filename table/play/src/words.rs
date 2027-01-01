//! Card names inside a text, a stranger's text made plain, a count in words.

use std::ops::Range;

/// `name` marked as naming what `key` is: `[[key|name]]`, read back by [`Linked::read`].
pub fn link(key: &str, name: &str) -> String {
	format!("[[{key}|{name}]]")
}

/// A text with the parts of it that name something.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Linked {
	pub text: String,
	/// Each named part (bytes of the text) and its key.
	pub links: Vec<(Range<usize>, String)>,
}

impl Linked {
	/// Reads the marks [`link`] made; what is not one stays as it is.
	pub fn read(marked: &str) -> Linked {
		let mut linked = Linked::default();
		let mut rest = marked;
		while let Some(start) = rest.find("[[") {
			let (before, from) = rest.split_at(start);
			let inside = from[2..].split_once("]]");
			let Some(((key, name), after)) =
				inside.and_then(|(mark, after)| Some((mark.split_once('|')?, after)))
			else {
				linked.text.push_str(before);
				linked.text.push_str("[[");
				rest = &from[2..];
				continue;
			};
			linked.text.push_str(before);
			let at = linked.text.len();
			linked.text.push_str(name);
			linked.links.push((at..linked.text.len(), key.to_string()));
			rest = after;
		}
		linked.text.push_str(rest);
		linked
	}
}

/// `text` with each of `names` it holds as a whole word marked "[[Name]]" (the first of
/// `names` that fits wins: give the longest first). What stands in brackets or braces (a
/// keyword, a cost) is left alone.
pub fn link_names(text: &str, names: &[&str]) -> String {
	let mut out = String::with_capacity(text.len() + 8);
	let mut rest = text;
	let mut before = None::<char>;
	while let Some(first) = rest.chars().next() {
		if let Some(close) = match first {
			'[' => Some(']'),
			'{' => Some('}'),
			_ => None,
		} && let Some(end) = rest.find(close)
		{
			// "[[Name]]" already marked: both brackets go with it.
			let end = end + if rest[end..].starts_with("]]") { 2 } else { 1 };
			out.push_str(&rest[..end]);
			rest = &rest[end..];
			before = Some(close);
			continue;
		}
		let found = (!before.is_some_and(char::is_alphanumeric))
			.then(|| {
				names.iter().find(|name| {
					!name.is_empty()
						&& rest.starts_with(**name)
						&& !rest[name.len()..]
							.chars()
							.next()
							.is_some_and(char::is_alphanumeric)
				})
			})
			.flatten();
		if let Some(name) = found {
			out.push_str("[[");
			out.push_str(name);
			out.push_str("]]");
			rest = &rest[name.len()..];
			before = name.chars().next_back();
			continue;
		}
		out.push(first);
		rest = &rest[first.len_utf8()..];
		before = Some(first);
	}
	out
}

/// A text as a stranger gave it: its letters only, at most `most` of them. Nothing that is not
/// drawn, nothing that turns or hides the text around it.
pub fn plain(text: &str, most: usize) -> String {
	let hidden = |letter: &char| {
		letter.is_control()
			|| matches!(letter, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
	};
	text.chars()
		.filter(|letter| !hidden(letter))
		.take(most)
		.collect()
}

/// "1 turn", "3 turns".
pub fn plural(count: u32, word: &str) -> String {
	format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// A short reason as a sentence: "no such room" is "No such room.".
pub fn sentence(reason: &str) -> String {
	let mut letters = reason.chars();
	letters.next().map_or_else(String::new, |first| {
		format!("{}{}.", first.to_uppercase(), letters.as_str())
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn one_is_told_as_one() {
		let said = [0, 1, 2].map(|count| plural(count, "turn"));
		assert_eq!(said, ["0 turns", "1 turn", "2 turns"]);
	}

	#[test]
	fn links_are_read_where_they_were_written() {
		let marked = format!("You played {} on {}.", link("a-1", "Fox"), link("b", "É 2"));
		let read = Linked::read(&marked);
		assert_eq!(read.text, "You played Fox on É 2.");
		let named: Vec<(&str, &str)> = (read.links.iter())
			.map(|(range, key)| (&read.text[range.clone()], key.as_str()))
			.collect();
		assert_eq!(named, [("Fox", "a-1"), ("É 2", "b")]);
		for plain in ["", "no link", "[[Name]] alone", "[[open", "a [b] ]]"] {
			let read = Linked::read(plain);
			assert_eq!((read.text.as_str(), read.links.len()), (plain, 0));
		}
	}
}
