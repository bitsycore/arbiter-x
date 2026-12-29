//! State revisions: what is costly to read from a state is kept until the state changes.
//!
//! A state holds a [`Revision`], which names one content of it. The rules reach the state
//! through [`Tracked`], which takes a new revision whenever they ask to change it, and what
//! they read is kept in a [`Kept`] under the revision it was read at.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};

/// Names one content of a state: a new one is taken each time the state is about to change,
/// and a copy keeps its original's. Not part of the game: every revision is equal and none is
/// hashed.
#[derive(Debug, Clone, Copy)]
pub struct Revision(u64);

impl Revision {
	/// A revision no other state has: the thread's number, then its own count (no thread
	/// waits for another to take one).
	#[inline]
	pub fn fresh() -> Self {
		static THREADS: AtomicU64 = AtomicU64::new(1);
		thread_local! {
			static NEXT: Cell<u64> = Cell::new(THREADS.fetch_add(1, Ordering::Relaxed) << 44);
		}
		NEXT.with(|next| {
			next.set(next.get() + 1);
			Revision(next.get())
		})
	}

	/// Its number: what tells two revisions apart.
	#[inline]
	pub fn id(self) -> u64 {
		self.0
	}
}

impl Default for Revision {
	fn default() -> Self {
		Revision::fresh()
	}
}

impl PartialEq for Revision {
	fn eq(&self, _: &Self) -> bool {
		true
	}
}

impl Eq for Revision {}

impl std::hash::Hash for Revision {
	fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

/// A state that holds a [`Revision`].
pub trait Revised {
	fn revision(&self) -> Revision;

	/// The state is about to change: what was kept about it is no longer true.
	fn touch(&mut self);
}

/// The state the rules work on. Reading it costs nothing; asking for it to change it gives it
/// a new revision first, so what was kept about it is read again.
pub struct Tracked<'a, S: Revised>(&'a mut S);

impl<'a, S: Revised> Tracked<'a, S> {
	#[inline]
	pub fn new(state: &'a mut S) -> Self {
		state.touch();
		Tracked(state)
	}
}

impl<S: Revised> std::ops::Deref for Tracked<'_, S> {
	type Target = S;

	#[inline]
	fn deref(&self) -> &S {
		self.0
	}
}

impl<S: Revised> std::ops::DerefMut for Tracked<'_, S> {
	#[inline]
	fn deref_mut(&mut self) -> &mut S {
		self.0.touch();
		self.0
	}
}

/// What was read last, with the key it was read under (a revision's number, and what else
/// the read depends on): asked again under the same key, it is not read again. Made for a
/// `thread_local!`.
pub struct Kept<K, V>(RefCell<Option<(K, V)>>);

impl<K: PartialEq, V: Clone> Kept<K, V> {
	pub const fn new() -> Self {
		Kept(RefCell::new(None))
	}

	/// What is kept under `key`.
	#[inline]
	pub fn get(&self, key: &K) -> Option<V> {
		self.0
			.borrow()
			.as_ref()
			.filter(|(held, _)| held == key)
			.map(|(_, value)| value.clone())
	}

	#[inline]
	pub fn set(&self, key: K, value: V) {
		*self.0.borrow_mut() = Some((key, value));
	}

	/// What is kept under `key`, or else what `read` gives, kept from now on. Nothing is
	/// borrowed while `read` runs: it may ask this again.
	#[inline]
	pub fn get_or(&self, key: K, read: impl FnOnce() -> V) -> V {
		if let Some(kept) = self.get(&key) {
			return kept;
		}
		let value = read();
		self.set(key, value.clone());
		value
	}
}

impl<K: PartialEq, V: Clone> Default for Kept<K, V> {
	fn default() -> Self {
		Kept::new()
	}
}

/// Like [`Kept`], for several keys of one revision: what was read under another revision goes
/// when something is kept under a new one.
pub struct KeptAll<K, V>(RefCell<(u64, Vec<(K, V)>)>);

impl<K: PartialEq, V: Clone> KeptAll<K, V> {
	pub const fn new() -> Self {
		KeptAll(RefCell::new((0, Vec::new())))
	}

	/// What is kept under `key` at `revision`.
	#[inline]
	pub fn get(&self, revision: Revision, key: &K) -> Option<V> {
		let kept = self.0.borrow();
		if kept.0 != revision.id() {
			return None;
		}
		kept.1
			.iter()
			.find(|(held, _)| held == key)
			.map(|(_, value)| value.clone())
	}

	#[inline]
	pub fn set(&self, revision: Revision, key: K, value: V) {
		let mut kept = self.0.borrow_mut();
		if kept.0 != revision.id() {
			kept.0 = revision.id();
			kept.1.clear();
		}
		kept.1.push((key, value));
	}

	/// What is kept under `key` at `revision`, or else what `read` gives, kept from now on.
	/// Nothing is borrowed while `read` runs: it may ask this again.
	#[inline]
	pub fn get_or(&self, revision: Revision, key: K, read: impl FnOnce() -> V) -> V {
		if let Some(kept) = self.get(revision, &key) {
			return kept;
		}
		let value = read();
		self.set(revision, key, value.clone());
		value
	}
}

impl<K: PartialEq, V: Clone> Default for KeptAll<K, V> {
	fn default() -> Self {
		KeptAll::new()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Board {
		revision: Revision,
		cards: u32,
	}

	impl Revised for Board {
		fn revision(&self) -> Revision {
			self.revision
		}

		fn touch(&mut self) {
			self.revision = Revision::fresh();
		}
	}

	#[test]
	fn a_change_takes_a_new_revision_and_a_read_keeps_it() {
		let mut board = Board {
			revision: Revision::fresh(),
			cards: 1,
		};
		let mut tracked = Tracked::new(&mut board);
		let read = tracked.revision().id();
		assert_eq!(tracked.cards, 1);
		assert_eq!(tracked.revision().id(), read);
		tracked.cards = 2;
		assert_ne!(tracked.revision().id(), read);
	}

	#[test]
	fn a_read_is_kept_under_its_key_and_reads_nest() {
		let kept: Kept<u64, u32> = Kept::new();
		let mut reads = 0;
		let mut read = |key: u64| {
			kept.get_or(key, || {
				reads += 1;
				// A read that asks the same table again, under another key.
				kept.get_or(key + 100, || 7) + 1
			})
		};
		assert_eq!(read(1), 8);
		assert_eq!(read(1), 8);
		assert_eq!(read(2), 8);
		assert_eq!(reads, 2);
	}

	#[test]
	fn several_keys_are_kept_for_one_revision() {
		let kept: KeptAll<u8, u32> = KeptAll::new();
		let (first, second) = (Revision::fresh(), Revision::fresh());
		assert_eq!(kept.get_or(first, 1, || 10), 10);
		assert_eq!(kept.get_or(first, 2, || 20), 20);
		assert_eq!(kept.get_or(first, 1, || 11), 10);
		assert_eq!(kept.get_or(second, 2, || 21), 21);
		assert_eq!(kept.get(first, &1), None);
	}
}
