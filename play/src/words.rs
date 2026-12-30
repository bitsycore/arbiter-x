//! Card names inside a text.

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
