//! Expectations: dotted paths looked up on a view as JSON and compared with what the file asks.

use std::borrow::Cow;
use std::collections::BTreeMap;

use arbiter_x_kernel::{Engine, Pending, PlayerId, Ruleset, Viewer};
use serde::Deserialize;
use serde_json::Value;

/// What a scenario expects of a game. A path is the names of fields and the places in lists,
/// joined by dots (`seats.0.hand.@len`: `@len` is a list's length). The engine's public status
/// is under `engine`. A last field a view leaves out reads as null.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
	/// Paths on the view of everything.
	#[serde(default)]
	pub state: BTreeMap<String, Value>,
	/// Viewer (`P1`, `P2`, `spectator`, `omniscient`) → paths on that viewer's view.
	#[serde(default)]
	pub views: BTreeMap<String, BTreeMap<String, Value>>,
	/// `P1`, `P2`, `tie` (over, nobody won) or `none` (not over).
	pub winner: Option<String>,
	/// Fields of the question asked: `{ player: P1, kind: turn }`.
	pub decision: Option<Value>,
}

/// What `expect` asks and `game` does not show, each line starting with `label` (none: it
/// holds).
pub fn unmet<R: Ruleset>(game: &Engine<R>, expect: &Expect, label: &str) -> Vec<String> {
	let mut failures = Vec::new();
	if !expect.state.is_empty() {
		let view = view_json(game, Viewer::Omniscient);
		compare(
			&view,
			&expect.state,
			&format!("{label}: state"),
			&mut failures,
		);
	}
	for (name, paths) in &expect.views {
		let Some(viewer) = viewer_from(name) else {
			failures.push(format!("{label}: unknown viewer `{name}`"));
			continue;
		};
		let view = view_json(game, viewer);
		compare(
			&view,
			paths,
			&format!("{label}: views.{name}"),
			&mut failures,
		);
	}
	if let Some(expected) = &expect.winner {
		let actual = match game.pending() {
			Pending::GameOver {
				winner: Some(winner),
			} => winner.to_string(),
			Pending::GameOver { winner: None } => "tie".to_string(),
			Pending::Awaiting { .. } => "none".to_string(),
		};
		if actual != *expected {
			failures.push(format!("{label}: winner is {actual}, expected {expected}"));
		}
	}
	match &expect.decision {
		None => {}
		Some(Value::Object(wanted)) => {
			let pending = serde_json::to_value(game.pending()).unwrap_or(Value::Null);
			for (field, value) in wanted {
				let actual = pending.get(field).unwrap_or(&Value::Null);
				if actual != value {
					failures.push(format!(
						"{label}: decision.{field} = {actual}, expected {value}"
					));
				}
			}
		}
		Some(other) => failures.push(format!("{label}: decision {other} is not a mapping")),
	}
	failures
}

fn viewer_from(name: &str) -> Option<Viewer> {
	match name {
		"spectator" => Some(Viewer::Spectator),
		"omniscient" => Some(Viewer::Omniscient),
		other => PlayerId::parse(other).map(Viewer::Player),
	}
}

fn compare(
	view: &Value,
	expected: &BTreeMap<String, Value>,
	label: &str,
	failures: &mut Vec<String>,
) {
	for (path, expected) in expected {
		match lookup(view, path) {
			Ok(actual) if actual.as_ref() == expected => {}
			Ok(actual) => failures.push(format!("{label}.{path} = {actual}, expected {expected}")),
			Err(message) => failures.push(format!("{label}.{path}: {message}")),
		}
	}
}

fn lookup<'a>(root: &'a Value, path: &str) -> Result<Cow<'a, Value>, String> {
	let mut current = root;
	let mut segments = path.split('.').peekable();
	while let Some(segment) = segments.next() {
		let last = segments.peek().is_none();
		if segment == "@len" && last {
			return match current {
				Value::Array(items) => Ok(Cow::Owned(Value::from(items.len()))),
				_ => Err("`@len` on what is not a list".into()),
			};
		}
		current = match current {
			// Views leave out empty optional fields.
			Value::Object(map) if last && !map.contains_key(segment) => {
				return Ok(Cow::Owned(Value::Null));
			}
			Value::Object(map) => map
				.get(segment)
				.ok_or_else(|| format!("no field `{segment}`"))?,
			Value::Array(items) => segment
				.parse::<usize>()
				.ok()
				.and_then(|place| items.get(place))
				.ok_or_else(|| format!("no place `{segment}` in a list of {}", items.len()))?,
			_ => return Err(format!("nothing in which to look for `{segment}`")),
		};
	}
	Ok(Cow::Borrowed(current))
}

fn view_json<R: Ruleset>(game: &Engine<R>, viewer: Viewer) -> Value {
	let mut value = serde_json::to_value(game.view(viewer)).unwrap_or(Value::Null);
	if let Value::Object(map) = &mut value {
		map.insert(
			"engine".into(),
			serde_json::to_value(game.status()).unwrap_or(Value::Null),
		);
	}
	value
}
