//! Deterministic randomness. All randomness in a game comes from one seeded ChaCha8 stream,
//! so `seed + choices` reproduces a game bit for bit on every platform.

use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};

/// The game's random number generator.
#[derive(Debug, Clone)]
pub struct GameRng(ChaCha8Rng);

impl GameRng {
	pub fn from_seed(seed: u64) -> Self {
		GameRng(ChaCha8Rng::seed_from_u64(seed))
	}

	/// Uniform integer in `0..bound` (unbiased rejection sampling). `bound` must be > 0.
	pub fn below(&mut self, bound: u32) -> u32 {
		assert!(bound > 0, "GameRng::below called with bound 0");
		let limit = u32::MAX - (u32::MAX % bound);
		loop {
			let value = self.0.next_u32();
			if value < limit {
				return value % bound;
			}
		}
	}

	/// Fisher-Yates shuffle.
	pub fn shuffle<T>(&mut self, items: &mut [T]) {
		for i in (1..items.len()).rev() {
			let j = self.below((i + 1) as u32) as usize;
			items.swap(i, j);
		}
	}

	/// Deals hidden things again among their places: sorted first, so the deal depends on
	/// which they are and not on where each really is.
	pub fn deal_again<T: Ord>(&mut self, mut hidden: Vec<T>) -> Vec<T> {
		hidden.sort();
		self.shuffle(&mut hidden);
		hidden
	}
	/// Deals the values of `places` again among them: what is around each (an id) stays.
	pub fn deal_among<T: Ord + Clone>(&mut self, places: Vec<&mut T>) {
		let hidden = places.iter().map(|value| (**value).clone()).collect();
		for (place, value) in places.into_iter().zip(self.deal_again(hidden)) {
			*place = value;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Where each value really was says nothing of where it is dealt.
	#[test]
	fn a_deal_does_not_tell_where_things_were() {
		let dealt = |mut values: [u8; 5], seed| {
			let places = values.iter_mut().collect();
			GameRng::from_seed(seed).deal_among(places);
			values
		};
		for seed in 0..20 {
			let one = dealt([5, 1, 4, 1, 3], seed);
			assert_eq!(one, dealt([1, 1, 3, 4, 5], seed));
			let mut sorted = one;
			sorted.sort_unstable();
			assert_eq!(sorted, [1, 1, 3, 4, 5], "the same values");
		}
	}
}
