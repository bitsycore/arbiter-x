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
}
