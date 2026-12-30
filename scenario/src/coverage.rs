//! Which rule keys have a scenario, and which are written wrong. A game keeps an index of its
//! rule keys (YAML, a mapping by key), names them in its engine (`RuleKey("…")`) and in its
//! scenarios.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// The keys of an index: its lines that start with a lower case letter and end with a colon.
pub fn index_keys(index: &str) -> Vec<String> {
	index
		.lines()
		.filter(|line| line.starts_with(|first: char| first.is_ascii_lowercase()))
		.filter_map(|line| line.strip_suffix(':'))
		.map(str::to_string)
		.collect()
}

/// The keys a Rust source names as `RuleKey("…")`.
pub fn source_keys(source: &str) -> BTreeSet<String> {
	source
		.split("RuleKey(\"")
		.skip(1)
		.filter_map(|rest| rest.split('"').next())
		.map(str::to_string)
		.collect()
}

/// A key of the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyUse {
	pub key: String,
	/// How many scenarios name it.
	pub scenarios: usize,
	/// The engine names it.
	pub engine: bool,
}

/// How a game's rule keys are used. Displayed as a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
	/// Every key of the index, in its order.
	pub keys: Vec<KeyUse>,
	/// The keys a scenario or the engine names and the index does not have, as sentences.
	pub unknown: Vec<String>,
}

impl Coverage {
	/// `scenarios`: by rule key, the ids of the scenarios that name it.
	pub fn of(
		index: &[String],
		engine: &BTreeSet<String>,
		scenarios: &BTreeMap<String, Vec<String>>,
	) -> Coverage {
		let known: BTreeSet<&String> = index.iter().collect();
		let in_scenarios = scenarios
			.iter()
			.filter(|(key, _)| !known.contains(key))
			.map(|(key, ids)| format!("unknown key in scenarios: {key} ({})", ids.join(", ")));
		let in_engine = engine
			.iter()
			.filter(|key| !known.contains(key))
			.map(|key| format!("unknown key in the engine: {key}"));
		Coverage {
			keys: index
				.iter()
				.map(|key| KeyUse {
					key: key.clone(),
					scenarios: scenarios.get(key).map_or(0, Vec::len),
					engine: engine.contains(key),
				})
				.collect(),
			unknown: in_scenarios.chain(in_engine).collect(),
		}
	}
}

impl fmt::Display for Coverage {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		writeln!(f, "{:<32} {:>9}  engine", "rule key", "scenarios")?;
		for each in &self.keys {
			writeln!(
				f,
				"{:<32} {:>9}  {}{}",
				each.key,
				each.scenarios,
				if each.engine { "yes" } else { "" },
				if each.scenarios == 0 { "·" } else { "" }
			)?;
		}
		let covered = self.keys.iter().filter(|each| each.scenarios > 0).count();
		writeln!(
			f,
			"\n{covered}/{} rule keys have at least one scenario.",
			self.keys.len()
		)?;
		for line in &self.unknown {
			writeln!(f, "{line}")?;
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn keys_without_a_scenario_and_keys_nobody_knows() {
		let index = index_keys("# Keys\nturn.start:\n  summary: x\nturn.end:\n  summary: y\n");
		assert_eq!(index, ["turn.start", "turn.end"]);
		let engine = source_keys(r#"RuleKey("turn.end"), RuleKey("turn.edn")"#);
		let scenarios = BTreeMap::from([
			(
				"turn.start".to_string(),
				vec!["one".to_string(), "two".into()],
			),
			("turn.strat".to_string(), vec!["one".to_string()]),
		]);
		let coverage = Coverage::of(&index, &engine, &scenarios);
		let used: Vec<_> = coverage
			.keys
			.iter()
			.map(|each| (each.scenarios, each.engine))
			.collect();
		assert_eq!(used, [(2, false), (0, true)]);
		assert_eq!(
			coverage.unknown,
			[
				"unknown key in scenarios: turn.strat (one)",
				"unknown key in the engine: turn.edn"
			]
		);
		assert!(coverage.to_string().contains("1/2 rule keys"));
	}
}
