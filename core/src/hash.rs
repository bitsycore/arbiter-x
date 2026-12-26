//! Platform-independent hashing (FNV-1a, little-endian, `usize` widened to 64 bits) so a server
//! on x86_64 and a client in wasm32 compute the same state hash.

use core::hash::Hasher;

/// FNV-1a hasher with platform-independent integer encoding.
pub struct StableHasher(u64);

impl StableHasher {
	pub fn new() -> Self {
		StableHasher(0xcbf2_9ce4_8422_2325)
	}
}

impl Default for StableHasher {
	fn default() -> Self {
		StableHasher::new()
	}
}

impl Hasher for StableHasher {
	fn finish(&self) -> u64 {
		self.0
	}

	fn write(&mut self, bytes: &[u8]) {
		for byte in bytes {
			self.0 ^= *byte as u64;
			self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
		}
	}

	fn write_u16(&mut self, n: u16) {
		self.write(&n.to_le_bytes());
	}

	fn write_u32(&mut self, n: u32) {
		self.write(&n.to_le_bytes());
	}

	fn write_u64(&mut self, n: u64) {
		self.write(&n.to_le_bytes());
	}

	fn write_usize(&mut self, n: usize) {
		self.write(&(n as u64).to_le_bytes());
	}

	fn write_isize(&mut self, n: isize) {
		self.write(&(n as i64).to_le_bytes());
	}
}

/// A hasher for keys that never leave the program (a search's table of states): a word at a
/// time, where [`StableHasher`] goes a byte at a time. Its values depend on the platform's
/// byte order and word size: never store or send one.
pub struct QuickHasher(u64);

impl QuickHasher {
	const SEED: u64 = 0x243f_6a88_85a3_08d3;
	const MIX: u64 = 0x9e37_79b9_7f4a_7c15;

	pub fn new() -> Self {
		QuickHasher(Self::SEED)
	}

	/// Folds a word in: the two halves of a 128-bit product, so every bit of the word and of
	/// what was hashed before reaches every bit of the result.
	#[inline]
	fn word(&mut self, word: u64) {
		let product = u128::from(self.0 ^ word) * u128::from(Self::MIX);
		self.0 = (product as u64) ^ ((product >> 64) as u64);
	}
}

impl Default for QuickHasher {
	fn default() -> Self {
		QuickHasher::new()
	}
}

impl Hasher for QuickHasher {
	fn finish(&self) -> u64 {
		self.0
	}

	fn write(&mut self, bytes: &[u8]) {
		let (words, rest) = bytes.as_chunks::<8>();
		for word in words {
			self.word(u64::from_le_bytes(*word));
		}
		if !rest.is_empty() {
			let mut word = [0u8; 8];
			word[..rest.len()].copy_from_slice(rest);
			// The length too: "ab" then "c" must not read as "a" then "bc".
			self.word(u64::from_le_bytes(word) ^ ((rest.len() as u64) << 56));
		}
	}

	fn write_u8(&mut self, n: u8) {
		self.word(u64::from(n));
	}

	fn write_u16(&mut self, n: u16) {
		self.word(u64::from(n));
	}

	fn write_u32(&mut self, n: u32) {
		self.word(u64::from(n));
	}

	fn write_u64(&mut self, n: u64) {
		self.word(n);
	}

	fn write_usize(&mut self, n: usize) {
		self.word(n as u64);
	}

	fn write_isize(&mut self, n: isize) {
		self.word(n as u64);
	}
}

#[cfg(test)]
mod quick {
	use super::QuickHasher;
	use core::hash::{Hash, Hasher};

	fn key(value: &impl Hash) -> u64 {
		let mut hasher = QuickHasher::new();
		value.hash(&mut hasher);
		hasher.finish()
	}

	/// What differs gives another key: order, where text is cut, a zero more, one bit.
	#[test]
	fn what_differs_has_another_key() {
		assert_eq!(key(&(1u32, 2u32)), key(&(1u32, 2u32)));
		assert_ne!(key(&(1u32, 2u32)), key(&(2u32, 1u32)));
		assert_ne!(key(&("ab", "c")), key(&("a", "bc")));
		assert_ne!(key(&vec![0u8; 3]), key(&vec![0u8; 4]));
		assert_ne!(key(&[0u32, 0]), key(&[0u32, 0, 0]));
		let mut seen = std::collections::HashSet::new();
		for bit in 0..64 {
			assert!(seen.insert(key(&(1u64 << bit))), "bit {bit}");
		}
		let mut seen = std::collections::HashSet::new();
		for number in 0u32..10_000 {
			assert!(seen.insert(key(&number)), "{number}");
		}
	}
}
