//! Games in numbers: one played again and counted, turn by turn and card by card, and what is
//! kept of each for the statistics of all of them.

use std::collections::HashMap;

use arbiter_x_kernel::{ObjectId, PlayerId, Policy};
use arbiter_x_kernel_lantern::cards::{Kind, Type};
use arbiter_x_kernel_lantern::{Event, State, Target, other};
use arbiter_x_play::summaries::Summed;
use arbiter_x_play::tally::{Score, Streak};
use serde::{Deserialize, Serialize};

use crate::library::Library;
use crate::record::{GameRecord, whose};
use crate::session::dealt;

/// What a card did in a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardCount {
	pub kind: Kind,
	pub played: u32,
	/// Damage it dealt to the other player, and the units it killed.
	pub damage: u32,
	pub killed: u32,
}

/// What a player did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Side {
	/// Damage dealt to the other player, and the Shields broken.
	pub damage: u32,
	pub broke: u32,
	pub healed: u32,
	/// Energy spent.
	pub energy: u32,
	/// Cards drawn once the first turn began, from Low End and from High End.
	pub drawn: [u32; 2],
	pub units: u32,
	pub spells: u32,
	pub gear: u32,
	pub lanterns: u32,
	pub attacks: u32,
	/// Its units that died.
	pub lost: u32,
	pub cards: Vec<CardCount>,
}

impl Side {
	pub fn played(&self) -> u32 {
		self.units + self.spells + self.gear + self.lanterns
	}

	fn card(&mut self, kind: Kind) -> &mut CardCount {
		let found = self.cards.iter().position(|count| count.kind == kind);
		let place = found.unwrap_or_else(|| {
			self.cards.push(CardCount {
				kind,
				played: 0,
				damage: 0,
				killed: 0,
			});
			self.cards.len() - 1
		});
		&mut self.cards[place]
	}
}

/// A turn, and how the game stood as it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurnCount {
	pub number: u32,
	pub mine: bool,
	/// The entries of the journal played as it began.
	pub at: usize,
	/// The player's life less the other one's.
	pub lead: i32,
	/// Damage dealt to the other player and units lost, by the player, then by the other one.
	pub damage: [u32; 2],
	pub lost: [u32; 2],
	pub played: u32,
}

/// A game counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameStats {
	/// The player's, then the other one's.
	pub sides: [Side; 2],
	pub turns: Vec<TurnCount>,
	/// The player went first.
	pub first: bool,
	/// It stands at its end as it did when it was kept.
	pub exact: bool,
}

fn lead(state: &State, me: PlayerId) -> i32 {
	let life = |player| state.seat(player).life.max(0);
	life(me) - life(other(me))
}

/// The kinds of the units on the field and of the cards seen since, by their ids.
type Seen = HashMap<ObjectId, Kind>;

impl GameStats {
	/// Plays the game again and counts it. An error when it no longer plays.
	pub fn of(library: &Library, record: &GameRecord) -> Result<GameStats, String> {
		let mut game = dealt(&library.rules, record.seed, Policy::solo());
		let mut stats = GameStats::default();
		let me = PlayerId(record.seat);
		let mut seen = Seen::new();
		// The first turn begins with the game, before any answer.
		stats.turn(me, (game.state().turn, game.state().number), 0);
		stats.first = game.state().turn == me;
		for (index, entry) in record.journal.iter().enumerate() {
			let events = arbiter_x_play::journal::apply(&mut game, entry)?;
			// What the damage and the deaths come from: the last card that acted.
			let mut source: Option<(PlayerId, Kind)> = None;
			for event in &events {
				if let Event::TurnStarted { player, number } = event {
					stats.turn(me, (*player, *number), index + 1);
				}
				stats.count(library, me, event, (&mut source, &mut seen));
			}
			if let Some(turn) = stats.turns.last_mut() {
				turn.lead = lead(game.state(), me);
			}
		}
		stats.exact = game.state_hash() == record.state_hash;
		Ok(stats)
	}

	fn turn(&mut self, me: PlayerId, (player, number): (PlayerId, u32), at: usize) {
		let lead = self.turns.last().map_or(0, |turn| turn.lead);
		self.turns.push(TurnCount {
			number,
			mine: player == me,
			at,
			lead,
			..TurnCount::default()
		});
	}

	fn count(
		&mut self,
		library: &Library,
		me: PlayerId,
		event: &Event,
		(source, seen): (&mut Option<(PlayerId, Kind)>, &mut Seen),
	) {
		let turn = self.turns.last_mut();
		match *event {
			Event::Drew { player, from, .. } => {
				self.sides[whose(me, player)].drawn[from.index()] += 1;
			}
			Event::Played { player, card, .. } => {
				let printed = library.card(card.kind);
				let side = &mut self.sides[whose(me, player)];
				match printed.is {
					Type::Unit => side.units += 1,
					Type::Spell => side.spells += 1,
					Type::Gear => side.gear += 1,
					Type::Lantern => side.lanterns += 1,
				}
				side.energy += u32::from(printed.cost);
				side.card(card.kind).played += 1;
				seen.insert(card.id, card.kind);
				*source = Some((player, card.kind));
				if let Some(turn) = turn {
					turn.played += 1;
				}
			}
			Event::Attacked { player, unit, .. } => {
				self.sides[whose(me, player)].attacks += 1;
				*source = seen.get(&unit).map(|kind| (player, *kind));
			}
			Event::Burned { player, card } => *source = Some((player, card.kind)),
			Event::Damaged {
				target: Target::Player(player),
				amount,
			} => {
				let dealer = whose(me, other(player));
				let side = &mut self.sides[dealer];
				side.damage += u32::from(amount);
				if let Some((_, kind)) = *source {
					side.card(kind).damage += u32::from(amount);
				}
				if let Some(turn) = turn {
					turn.damage[dealer] += u32::from(amount);
				}
			}
			Event::Shielded {
				player,
				broke: true,
			} => self.sides[whose(me, other(player))].broke += 1,
			Event::Healed { player, amount } => {
				self.sides[whose(me, player)].healed += u32::from(amount);
			}
			Event::Died { owner, .. } => {
				self.sides[whose(me, owner)].lost += 1;
				if let Some((player, kind)) = *source
					&& player != owner
				{
					self.sides[whose(me, player)].card(kind).killed += 1;
				}
				if let Some(turn) = turn {
					turn.lost[whose(me, owner)] += 1;
				}
			}
			_ => {}
		}
	}

	/// The turns that moved the lead most, by their place, the first one the most; a turn that
	/// moved it by two life or less is a turn like others.
	pub fn turning_points(&self, most: usize) -> Vec<usize> {
		let before = |index: usize| index.checked_sub(1).map_or(0, |last| self.turns[last].lead);
		let moved = |index: usize| (self.turns[index].lead - before(index)).abs();
		let mut turns: Vec<usize> = (0..self.turns.len())
			.filter(|index| moved(*index) > 2)
			.collect();
		turns.sort_by_key(|index| std::cmp::Reverse(moved(*index)));
		turns.truncate(most);
		turns
	}
}

// ==================
// MARK: Every game
// ==================

/// What is kept of a game for the statistics of all of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
	pub v: u32,
	pub finished: u64,
	pub seed: u64,
	/// The bot's level; empty for a game with a person ([`PEOPLE`]).
	pub bot: String,
	pub won: bool,
	pub turns: u32,
	pub life: [i32; 2],
	/// None when it no longer played again as it was.
	#[serde(default)]
	pub counted: Option<Counted>,
}

/// The player's side of a counted game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Counted {
	pub first: bool,
	pub damage: u32,
	/// Damage the other player dealt.
	pub taken: u32,
	pub broke: u32,
	pub healed: u32,
	pub energy: u32,
	pub units: u32,
	pub spells: u32,
	pub gear: u32,
	pub lanterns: u32,
	pub attacks: u32,
	/// The cards played, by their ids, and how many times.
	pub cards: Vec<(String, u32)>,
}

impl Counted {
	pub fn played(&self) -> u32 {
		self.units + self.spells + self.gear + self.lanterns
	}
}

impl Summed for Summary {
	const VERSION: u32 = 1;

	fn version(&self) -> u32 {
		self.v
	}

	fn key(&self) -> (u64, u64) {
		(self.finished, self.seed)
	}
}

impl Summary {
	/// Of a finished game; none of one that is not.
	pub fn of(
		library: &Library,
		record: &GameRecord,
		stats: Option<&GameStats>,
	) -> Option<Summary> {
		Some(Summary {
			v: Summary::VERSION,
			finished: record.finished,
			seed: record.seed,
			bot: record.bot.clone(),
			won: record.won?,
			turns: record.turns,
			life: record.life,
			counted: stats.filter(|stats| stats.exact).map(|stats| {
				let [mine, theirs] = &stats.sides;
				let played = mine.cards.iter().filter(|count| count.played > 0);
				Counted {
					first: stats.first,
					damage: mine.damage,
					taken: theirs.damage,
					broke: mine.broke,
					healed: mine.healed,
					energy: mine.energy,
					units: mine.units,
					spells: mine.spells,
					gear: mine.gear,
					lanterns: mine.lanterns,
					attacks: mine.attacks,
					cards: played
						.map(|count| (library.card(count.kind).id.clone(), count.played))
						.collect(),
				}
			}),
		})
	}
}

/// What stands for the bot's level in a game with a person.
pub const PEOPLE: &str = "";

/// The games the statistics are of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Scope {
	/// One level of the bot, by its name, or [`PEOPLE`].
	pub level: Option<&'static str>,
	/// The last thirty days only.
	pub recent: bool,
}

impl Scope {
	const RECENT: u64 = 30 * 86_400;

	pub fn holds(&self, game: &Summary, now: u64) -> bool {
		self.level.is_none_or(|level| level == game.bot)
			&& (!self.recent || game.finished + Scope::RECENT >= now)
	}
}

/// Some games together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Totals {
	pub score: Score,
	pub first: Score,
	pub second: Score,
	pub turns: u32,
	pub streak: Streak,
	/// The games counted, which `sums` is of.
	pub counted: u32,
	pub sums: Counted,
}

impl Totals {
	/// `games`: oldest first.
	pub fn of<'a>(games: impl IntoIterator<Item = &'a Summary>) -> Totals {
		let mut totals = Totals::default();
		for game in games {
			totals.score.add(game.won);
			totals.turns += game.turns;
			totals.streak.add(game.won);
			let Some(counted) = &game.counted else {
				continue;
			};
			let score = if counted.first {
				&mut totals.first
			} else {
				&mut totals.second
			};
			score.add(game.won);
			totals.counted += 1;
			let sums = &mut totals.sums;
			sums.damage += counted.damage;
			sums.taken += counted.taken;
			sums.broke += counted.broke;
			sums.healed += counted.healed;
			sums.energy += counted.energy;
			sums.units += counted.units;
			sums.spells += counted.spells;
			sums.gear += counted.gear;
			sums.lanterns += counted.lanterns;
			sums.attacks += counted.attacks;
		}
		totals
	}

	/// `sum` for one counted game.
	pub fn each(&self, sum: u32) -> f32 {
		sum as f32 / self.counted.max(1) as f32
	}
}

/// A card over some games.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardUse {
	/// Its id: the card may be gone.
	pub card: String,
	pub played: u32,
	/// The games it was played in.
	pub score: Score,
}

/// Some games in numbers, for a page that shows them: worked out once for the games it shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbers {
	pub totals: Totals,
	/// Whether each was won, oldest first.
	pub won: Vec<bool>,
	/// The cards played, the most played first.
	pub cards: Vec<CardUse>,
}

impl Numbers {
	/// Of the games that `scope` holds at `now`, oldest first.
	pub fn of(games: &[Summary], scope: Scope, now: u64) -> Numbers {
		let games: Vec<&Summary> = games.iter().filter(|game| scope.holds(game, now)).collect();
		let mut cards: Vec<CardUse> = Vec::new();
		for game in &games {
			for (card, played) in game.counted.iter().flat_map(|counted| &counted.cards) {
				let at = cards.iter().position(|other| other.card == *card);
				let at = at.unwrap_or_else(|| {
					cards.push(CardUse {
						card: card.clone(),
						played: 0,
						score: Score::default(),
					});
					cards.len() - 1
				});
				cards[at].played += played;
				cards[at].score.add(game.won);
			}
		}
		cards.sort_by_key(|card| std::cmp::Reverse(card.played));
		Numbers {
			totals: Totals::of(games.iter().copied()),
			won: games.iter().map(|game| game.won).collect(),
			cards,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::session::tests::finished;
	use arbiter_x_kernel_lantern::LIFE;

	#[test]
	fn a_game_is_counted_as_it_was_played() {
		let mut firsts = std::collections::HashSet::new();
		for seed in 0..12 {
			let session = finished(seed);
			let record = GameRecord::of(&session);
			let stats = GameStats::of(&session.library, &record).expect("it plays again");
			assert!(stats.exact);
			assert_eq!(stats.turns.len() as u32, record.turns);
			assert_eq!(stats.first, session.first() == session.me());
			firsts.insert(stats.first);
			for side in [0, 1] {
				let [this, other] = [side, 1 - side].map(|side| &stats.sides[side]);
				let left = LIFE + this.healed as i32 - other.damage as i32;
				assert_eq!(left.max(0), record.life[side], "seed {seed}");
				let played: u32 = this.cards.iter().map(|card| card.played).sum();
				assert_eq!(played, this.played());
				let damage: u32 = this.cards.iter().map(|card| card.damage).sum();
				assert_eq!(damage, this.damage, "each damage has its card");
			}
			let last = stats.turns.last().expect("a turn");
			assert_eq!(last.lead, record.life[0] - record.life[1]);
			let damage: u32 = stats.turns.iter().map(|turn| turn.damage[0]).sum();
			assert_eq!(damage, stats.sides[0].damage);
		}
		assert_eq!(firsts.len(), 2, "each goes first in some");
	}

	#[test]
	fn games_are_summed_by_what_is_asked() {
		let game = |finished, won, bot: &str, first| Summary {
			v: 1,
			finished,
			seed: 1,
			bot: bot.into(),
			won,
			turns: 10,
			life: [7, 0],
			counted: Some(Counted {
				first,
				units: 2,
				cards: vec![("scout".into(), 2)],
				..Counted::default()
			}),
		};
		let day = 86_400;
		let games = [
			game(day, true, "easy", true),
			game(50 * day, true, "hard", false),
			game(51 * day, false, "easy", true),
		];
		let numbers = Numbers::of(&games, Scope::default(), 60 * day);
		let totals = &numbers.totals;
		assert_eq!((totals.score.won, totals.score.games), (2, 3));
		assert_eq!((totals.first.games, totals.second.won), (2, 1));
		assert_eq!((totals.streak.now, totals.streak.best), (0, 2));
		assert_eq!(totals.each(totals.sums.units), 2.0);
		let used = &numbers.cards;
		assert_eq!((used.len(), used[0].played, used[0].score.games), (1, 6, 3));
		assert_eq!(numbers.won, [true, true, false]);
		let recent = Scope {
			level: Some("easy"),
			recent: true,
		};
		assert_eq!(Numbers::of(&games, recent, 60 * day).won, [false]);
	}
}
