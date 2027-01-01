//! How even the game is, from games of the bot against itself, for whoever changes a card or
//! a number of the rules: `cargo run --release -p arbiter-x-kernel-lantern --example balance
//! [GAMES] [easy|hard]`. What it prints is for that work, never for players.
//!
//! For each card: how often the player who played it won, and how often it was played of
//! the times it was drawn. And how much a lead on the field decides: how often the player with
//! the stronger units as a turn starts goes on to win.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use arbiter_x_kernel::bot::{play_watched, run_jobs};
use arbiter_x_kernel::{Decider, Engine, PlayerId, Policy};
use arbiter_x_kernel_lantern::bot::{EASY, HARD, bot};
use arbiter_x_kernel_lantern::cards::Kind;
use arbiter_x_kernel_lantern::{Choice, Held, LanternDuel, Setup};

/// One game: whether the first player won, its turns and each card seen in a
/// hand or played, with whether that player won.
struct Played {
	first_won: bool,
	turns: u32,
	/// As each turn starts: its number, and whether the player whose units are stronger won.
	leads: Vec<(u32, bool)>,
	/// The strongest unit seen.
	strongest: u8,
	drawn: Vec<(Kind, bool)>,
	played: Vec<(Kind, bool)>,
}

fn main() {
	let mut args = std::env::args().skip(1);
	let games = args
		.next()
		.and_then(|text| text.parse().ok())
		.unwrap_or(2_000);
	let level = if args.next().as_deref() == Some("easy") {
		EASY
	} else {
		HARD
	};
	let threads = std::thread::available_parallelism().map_or(4, |count| count.get() / 2);
	let rules = LanternDuel::here();
	let results = run_jobs(
		games,
		threads.max(1),
		games,
		|seed| {
			let mut engine = Engine::new(rules.clone(), Setup, seed, Policy::competitive())
				.expect("setup cannot fail");
			let first = engine.state().turn;
			let mut seats: Vec<Box<dyn Decider<LanternDuel>>> = vec![
				Box::new(bot(&rules, level, seed)),
				Box::new(bot(&rules, level, seed + games)),
			];
			let mut played = Vec::new();
			let (mut leads, mut strongest) = (BTreeMap::new(), 0);
			let result = play_watched(&mut engine, &mut seats, 5_000, 0, &mut |asked| {
				let state = asked.engine.state();
				let sides = [0, 1].map(|index| {
					let seat = &state.seats[index];
					let strengths = seat
						.field
						.iter()
						.map(|unit| rules.strength(unit, seat.lantern));
					strongest = strengths.clone().max().unwrap_or(0).max(strongest);
					strengths.map(u32::from).sum::<u32>()
				});
				let ahead = match sides[0].cmp(&sides[1]) {
					Ordering::Greater => Some(PlayerId(0)),
					Ordering::Equal => None,
					Ordering::Less => Some(PlayerId(1)),
				};
				leads.entry(state.number).or_insert(ahead);
				if let Choice::Play { card, .. } = asked.choice() {
					let seat = asked.engine.state().seat(asked.player);
					let held = seat.hand.iter().find(|held| held.id == *card);
					played.extend(held.map(|held| (held.kind, asked.player)));
				}
			})
			.expect("a legal game");
			// Every card that left its pile was drawn.
			let mut drawn = Vec::new();
			for player in [PlayerId(0), PlayerId(1)] {
				let seat = engine.state().seat(player);
				let left = |held: &Held| seat.pile.contains(held);
				let out = seat.cards().filter(|held| !left(held));
				drawn.extend(out.map(|held| (held.kind, player)));
			}
			let won = |cards: Vec<(Kind, PlayerId)>| {
				(cards.into_iter())
					.map(|(kind, player)| (kind, result.winner == Some(player)))
					.collect()
			};
			Played {
				first_won: result.winner == Some(first),
				turns: engine.state().number,
				leads: (leads.into_iter())
					.filter_map(|(turn, ahead)| Some((turn, result.winner == Some(ahead?))))
					.collect(),
				strongest,
				drawn: won(drawn),
				played: won(played),
			}
		},
		|_| false,
	);
	let percent = |part: usize, of: usize| 100.0 * part as f64 / of.max(1) as f64;
	let games = results.len();
	let firsts = results.iter().filter(|(_, game)| game.first_won).count();
	let mut turns: Vec<u32> = results.iter().map(|(_, game)| game.turns).collect();
	turns.sort_unstable();
	println!("{games} games, {} bot", level.name);
	println!("first player won {:.1}%", percent(firsts, games));
	let at = |part: usize| turns[(games - 1) * part / 10];
	println!(
		"turns, both players': {} / {} / {} (a tenth, half, nine tenths)",
		at(1),
		at(5),
		at(9)
	);
	for turn in [4, 6, 8, 10, 12, 16] {
		let leads = results.iter().flat_map(|(_, game)| &game.leads);
		let won: Vec<bool> = leads
			.filter(|lead| lead.0 == turn)
			.map(|lead| lead.1)
			.collect();
		println!(
			"stronger field as turn {turn} starts: won {:.1}% of {}",
			percent(won.iter().filter(|won| **won).count(), won.len()),
			won.len()
		);
	}
	let big = results
		.iter()
		.filter(|(_, game)| game.strongest >= 8)
		.count();
	println!("a unit of 8 or more: {:.1}% of games", percent(big, games));
	// Of each kind: drawn, drawn by the winner, played, played by the winner.
	let mut cards: BTreeMap<Kind, [usize; 4]> = BTreeMap::new();
	for (_, game) in &results {
		for (at, list) in [(0, &game.drawn), (2, &game.played)] {
			for (kind, won) in list {
				let row = cards.entry(*kind).or_default();
				row[at] += 1;
				row[at + 1] += usize::from(*won);
			}
		}
	}
	let mut rows: Vec<_> = cards.into_iter().collect();
	rows.sort_by(|a, b| percent(b.1[1], b.1[0]).total_cmp(&percent(a.1[1], a.1[0])));
	println!(
		"{:24} {:>6} {:>6} {:>7}",
		"card", "drawn", "played", "of them"
	);
	for (kind, [drawn, drawn_won, played, played_won]) in rows {
		let card = rules.card(kind);
		println!(
			"{:24} {:>5.1}% {:>5.1}% {:>6.0}%  {} {}",
			card.name,
			percent(drawn_won, drawn),
			percent(played_won, played),
			percent(played, drawn),
			card.tier.name(),
			card.cost
		);
	}
}
