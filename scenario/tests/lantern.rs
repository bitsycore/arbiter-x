//! The expectations and the snapshot on games of Lantern Duel.

use arbiter_x_kernel::{Engine, PlayerId, Policy};
use arbiter_x_kernel_lantern::{Choice, LanternDuel, Setup};
use arbiter_x_scenario::{Expect, find, snapshot, unmet};
use serde_json::json;

/// A game the first player starts.
const FIRST: u64 = 0;

fn game() -> Engine<LanternDuel> {
	Engine::new(LanternDuel::here(), Setup, FIRST, Policy::solo()).expect("setup cannot fail")
}

fn expect(value: serde_json::Value) -> Expect {
	serde_json::from_value(value).expect("an expectation")
}

#[test]
fn what_holds_is_silent() {
	let mut game = game();
	game.apply(PlayerId(0), Choice::EndTurn).expect("legal");
	let expect = expect(json!({
		"state": { "seats.0.life": 12, "seats.1.hand.@len": 5, "over": null, "engine.journal_len": 1 },
		"views": { "P1": { "seats.1.hand.0.kind": null }, "spectator": { "number": 2, "draws": 1 } },
		"winner": "none",
		"decision": { "player": "P2", "kind": "draw" },
	}));
	assert_eq!(unmet(&game, &expect, "end"), Vec::<String>::new());
}

#[test]
fn each_thing_that_does_not_hold_is_a_line() {
	let expect = expect(json!({
		"state": { "seats.0.life": 3, "seats.5.life": 1, "seats.0.life.x": 1, "turn.@len": 1, "no.such": 1 },
		"views": { "P9x": {} },
		"winner": "tie",
		"decision": { "kind": "sleep", "nothing": 1 },
	}));
	let lines = unmet(&game(), &expect, "step 2");
	assert_eq!(lines.len(), 9, "{lines:#?}");
	assert!(lines.contains(&"step 2: state.seats.0.life = 12, expected 3".to_string()));
	assert!(lines.contains(&"step 2: winner is none, expected tie".to_string()));
	assert!(lines.iter().all(|line| line.starts_with("step 2: ")));
}

#[test]
fn a_misspelled_expectation_is_refused() {
	assert!(serde_json::from_value::<Expect>(json!({ "winer": "P1" })).is_err());
}

#[test]
fn a_snapshot_tells_the_game() {
	let mut game = game();
	let before = snapshot("one", "rules", &game);
	assert!(before.starts_with("scenario: one\nruleset: rules\nstate_hash: "));
	game.apply(PlayerId(0), Choice::EndTurn).expect("legal");
	let after = snapshot("one", "rules", &game);
	assert_ne!(before, after);
	assert!(after.contains("journal_len: 1\n") && after.contains("turn_started"));
}

#[test]
fn files_are_found_by_their_ending() {
	let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
	let found = find(root, ".rs");
	assert_eq!(found.len(), 4);
	assert!(found.is_sorted());
	assert!(find(&root.join("nowhere"), ".rs").is_empty());
}
