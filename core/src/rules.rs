//! Stable semantic rule keys.
//!
//! Official rule numbers of a game may be renumbered between rules versions (hundreds
//! in one update, for some), so engines cite stable keys such as `"turn.channel"` and keep
//! a per-version mapping to official numbers in data files.

use core::fmt;
use serde::Serialize;

/// A stable rule identifier such as `"turn.channel"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct RuleKey(pub &'static str);

impl fmt::Display for RuleKey {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(self.0)
	}
}

/// Rule key used for tabletop-mode edits that are rejected (bad object, bad zone...).
pub const TABLETOP: RuleKey = RuleKey("engine.tabletop");
