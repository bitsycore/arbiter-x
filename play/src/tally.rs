//! What some games say together: how many were won, and the games in groups.

/// Games won of games played (a draw is played, not won).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Score {
	pub won: u32,
	pub games: u32,
}

impl Score {
	/// Under this many games a share says nothing: the count alone is told.
	pub const ENOUGH: u32 = 5;

	pub fn add(&mut self, won: bool) {
		self.games += 1;
		self.won += u32::from(won);
	}

	/// The share won, once there are enough games to say one.
	pub fn share(self) -> Option<f32> {
		(self.games >= Score::ENOUGH).then(|| self.won as f32 / self.games as f32)
	}

	/// "60%", or "2 of 4".
	pub fn text(self) -> String {
		match self.share() {
			Some(share) => format!("{:.0}%", share * 100.0),
			None => self.count(),
		}
	}

	/// "12 of 20".
	pub fn count(self) -> String {
		format!("{} of {}", self.won, self.games)
	}
}

/// The victories in a row now, and the most there were.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Streak {
	pub now: u32,
	pub best: u32,
}

impl Streak {
	/// A game, after the ones before it.
	pub fn add(&mut self, won: bool) {
		self.now = if won { self.now + 1 } else { 0 };
		self.best = self.best.max(self.now);
	}
}

/// Groups games by what `key` gives, the most played first; games stay oldest first.
pub fn by<'a, G, K: PartialEq>(games: &[&'a G], key: impl Fn(&'a G) -> K) -> Vec<(K, Vec<&'a G>)> {
	let mut groups: Vec<(K, Vec<&G>)> = Vec::new();
	for game in games {
		let name = key(game);
		match groups.iter_mut().find(|(held, _)| *held == name) {
			Some((_, list)) => list.push(game),
			None => groups.push((name, vec![game])),
		}
	}
	groups.sort_by_key(|(_, list)| std::cmp::Reverse(list.len()));
	groups
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A few games are told as a count, never as a share.
	#[test]
	fn few_games_give_no_percentage() {
		assert_eq!(Score { won: 2, games: 4 }.text(), "2 of 4");
		assert_eq!(Score { won: 3, games: 5 }.text(), "60%");
	}

	#[test]
	fn the_largest_group_comes_first() {
		let games = [1, 2, 4, 6];
		let games: Vec<&i32> = games.iter().collect();
		let groups = by(&games, |game| *game % 2 == 0);
		assert_eq!(groups[0], (true, vec![&2, &4, &6]));
		assert_eq!(groups[1], (false, vec![&1]));
	}
}
