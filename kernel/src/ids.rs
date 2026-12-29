//! Identifiers used across the engine.

use core::fmt;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

/// A player seat. Serialized as `"P1"`, `"P2"`, ... (1-based) for readability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerId(pub u8);

impl PlayerId {
	/// Zero-based index into per-player tables.
	pub fn index(self) -> usize {
		self.0 as usize
	}

	/// Parses `"P1"`-style names (1-based).
	pub fn parse(text: &str) -> Option<PlayerId> {
		let digits = text.strip_prefix('P').or_else(|| text.strip_prefix('p'))?;
		let number: u8 = digits.parse().ok()?;
		if number == 0 {
			return None;
		}
		Some(PlayerId(number - 1))
	}
}

/// The player after `after` in `order` (wrapping) for whom `active` holds; `after` itself when
/// there is no other.
pub fn next_seat(
	order: &[PlayerId],
	after: PlayerId,
	active: impl Fn(PlayerId) -> bool,
) -> PlayerId {
	let start = order.iter().position(|id| *id == after).unwrap_or(0);
	for offset in 1..=order.len() {
		let candidate = order[(start + offset) % order.len()];
		if active(candidate) {
			return candidate;
		}
	}
	after
}

impl fmt::Display for PlayerId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "P{}", self.0 as u32 + 1)
	}
}

impl Serialize for PlayerId {
	fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		serializer.collect_str(self)
	}
}

impl<'de> Deserialize<'de> for PlayerId {
	fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		let text = String::deserialize(deserializer)?;
		PlayerId::parse(&text)
			.ok_or_else(|| serde::de::Error::custom(format!("invalid player id `{text}`")))
	}
}

/// A game object (one card instance in one zone). A card that changes zones becomes a
/// **new** object with a new id (rules: zone changes create new objects).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ObjectId(pub u32);

/// A card definition id, e.g. `"OGN-001"` or `"test:filler-unit"`. Shared text: a copy of a
/// state copies no card name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CardId(pub Arc<str>);

impl CardId {
	pub fn new(text: impl Into<Arc<str>>) -> Self {
		CardId(text.into())
	}

	/// Whether this is the card `text` names.
	pub fn is(&self, text: &str) -> bool {
		&*self.0 == text
	}
}

impl fmt::Display for CardId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}
