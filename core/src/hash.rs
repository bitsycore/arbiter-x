//! Platform-independent hashing (FNV-1a, little-endian, `usize` widened to 64 bits) so a server
//! on x86_64 and a client in wasm32 compute the same state hash.

use core::hash::{Hash, Hasher};
use core::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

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

/// A value with its hash kept: a part of a state that changes seldom (an object of the game)
/// is hashed once, then gives its kept hash until it is changed. Read as the value it holds;
/// changed only through [`Hashed::change`], which forgets the hash. It hashes as its
/// [`StableHasher`] hash whatever the hasher, so a state's hash stays the same on every
/// platform; it is saved as its value alone.
#[derive(Default)]
pub struct Hashed<T> {
	value: T,
	/// Its hash, or 0 while none is kept.
	kept: AtomicU64,
}

impl<T> Hashed<T> {
	pub fn new(value: T) -> Self {
		Hashed {
			value,
			kept: AtomicU64::new(0),
		}
	}

	/// The value, to change it: its hash is read again when asked next.
	#[inline]
	pub fn change(&mut self) -> &mut T {
		*self.kept.get_mut() = 0;
		&mut self.value
	}

	pub fn into_inner(self) -> T {
		self.value
	}
}

impl<T: Hash> Hashed<T> {
	fn read(&self) -> u64 {
		let mut hasher = StableHasher::new();
		self.value.hash(&mut hasher);
		// 0 says "none kept".
		hasher.finish().max(1)
	}
}

impl<T> core::ops::Deref for Hashed<T> {
	type Target = T;

	#[inline]
	fn deref(&self) -> &T {
		&self.value
	}
}

impl<T: Clone> Clone for Hashed<T> {
	fn clone(&self) -> Self {
		Hashed {
			value: self.value.clone(),
			kept: AtomicU64::new(self.kept.load(Ordering::Relaxed)),
		}
	}
}

impl<T: PartialEq> PartialEq for Hashed<T> {
	fn eq(&self, other: &Self) -> bool {
		self.value == other.value
	}
}

impl<T: Eq> Eq for Hashed<T> {}

impl<T: core::fmt::Debug> core::fmt::Debug for Hashed<T> {
	fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
		self.value.fmt(formatter)
	}
}

impl<T: Hash> Hash for Hashed<T> {
	fn hash<H: Hasher>(&self, state: &mut H) {
		let mut kept = self.kept.load(Ordering::Relaxed);
		if kept == 0 {
			kept = self.read();
			self.kept.store(kept, Ordering::Relaxed);
		}
		debug_assert_eq!(kept, self.read(), "a value changed without `change`");
		state.write_u64(kept);
	}
}

impl<T: Serialize> Serialize for Hashed<T> {
	fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		self.value.serialize(serializer)
	}
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Hashed<T> {
	fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		T::deserialize(deserializer).map(Hashed::new)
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
mod hashed {
	use super::{Hashed, QuickHasher, StableHasher};
	use core::hash::{Hash, Hasher};

	fn stable(value: &impl Hash) -> u64 {
		let mut hasher = StableHasher::new();
		value.hash(&mut hasher);
		hasher.finish()
	}

	/// A kept hash follows the value: equal values hash alike, a change gives another hash,
	/// and a copy keeps what its original kept.
	#[test]
	fn a_kept_hash_follows_its_value() {
		let mut first = Hashed::new((1u32, "one".to_string()));
		let second = Hashed::new((1u32, "one".to_string()));
		let before = stable(&first);
		assert_eq!(before, stable(&second));
		assert_eq!(before, stable(&first.clone()));
		first.change().0 = 2;
		assert_ne!(before, stable(&first));
		first.change().0 = 1;
		assert_eq!(before, stable(&first));
		assert_eq!(first, second);
	}

	/// The same hash goes to every hasher: a state's key and its stable hash read one kept
	/// number.
	#[test]
	fn every_hasher_gets_the_stable_hash() {
		let value = Hashed::new(7u32);
		let mut quick = QuickHasher::new();
		value.hash(&mut quick);
		let mut plain = QuickHasher::new();
		stable(&7u32).hash(&mut plain);
		assert_eq!(quick.finish(), plain.finish());
	}

	#[test]
	fn it_is_saved_as_its_value() {
		let value = Hashed::new(7u32);
		let text = serde_json::to_string(&value).unwrap();
		assert_eq!(text, "7");
		assert_eq!(serde_json::from_str::<Hashed<u32>>(&text).unwrap(), value);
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
