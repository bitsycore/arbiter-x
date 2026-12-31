//! The images of a client that are somewhere else: which are asked of their host, in what order,
//! and what came, kept within a budget. Who fetches is the host of the program: a thread
//! (`fetch`), or a browser's page. Nothing here opens a connection or reads an image.
//!
//! An image is asked when a drawing looks for it ([`Remote::find`]). Those the last drawings
//! looked for go first, in the order they were drawn, and one that no drawing looks for any more
//! is dropped: a list scrolled fast does not fetch what it passed.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use crate::time::Instant;

/// How many rounds (`Remote::round`) an image waits without a drawing asking for it: a card
/// scrolled past is no longer fetched, and what is on screen is not kept waiting behind it.
const STALE_ROUNDS: u64 = 2;

/// Whether `url` is a plain address of a sane length on `host` (`https://NAME/`, or a folder of
/// it): what a pack gives is anyone's, and must not send a client anywhere else.
pub fn is_on(host: &str, url: &str) -> bool {
	let rest = url.strip_prefix(host).filter(|_| url.len() <= 400);
	rest.is_some_and(|rest| {
		rest.bytes().all(|byte| byte.is_ascii_graphic())
			&& !rest.contains(['@', '\\', '#'])
			&& !rest.contains("..")
	})
}

/// How much is kept of what came.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
	/// The bytes kept in memory before the least recently used go (they are asked for again
	/// when needed: the host keeps its own copy, a folder or the browser's cache).
	pub held: usize,
	/// The same on a device with little memory ([`Remote::tighten`]).
	pub tight: usize,
	/// The largest image taken: a larger one counts as one that could not be had.
	pub largest: usize,
}

/// What there is of an image that is somewhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
	/// It came.
	Bytes(Arc<Vec<u8>>),
	/// It is asked.
	Awaited,
	/// It cannot be had, or nothing may be asked.
	None,
}

/// The images asked of a host, by key.
pub struct Remote {
	limits: Limits,
	/// Nothing is asked while off.
	on: bool,
	/// The bytes that came, and when each was last used.
	bytes: HashMap<String, (Arc<Vec<u8>>, u64)>,
	held: usize,
	tight: bool,
	clock: u64,
	/// Those to ask of the host, each with when it was last looked for.
	wanted: HashMap<String, Wait>,
	/// Counts the calls of `wanted` since which a drawing looked for an image that waits.
	round: u64,
	/// A drawing looked for an image that waits, since the last `wanted`.
	stirred: bool,
	/// What is looked for now is asked ahead of its first drawing.
	ahead: bool,
	/// Asked and not come yet (waiting in `wanted`, or with the host).
	asked: HashSet<String>,
	/// Those that could not be had: not asked again before their time ([`Remote::due`]).
	failed: HashMap<String, Failure>,
}

/// An image that could not be had.
struct Failure {
	/// How many times in a row.
	tries: u32,
	at: Instant,
	/// It is not asked for: until its time comes, or for good for one the host has in a form
	/// that is refused.
	waits: bool,
	lasting: bool,
}

/// How long after an image could not be had it may be asked again: twice as long after each
/// failure, up to the longest.
const RETRY: Duration = Duration::from_secs(30);
const RETRY_LONGEST: Duration = Duration::from_secs(600);

/// When an image that waits to be asked of the host was last looked for.
struct Wait {
	round: u64,
	at: u64,
	/// Asked ahead of its first drawing: it waits as long as it takes, after what is drawn.
	ahead: bool,
}

impl Remote {
	/// Nothing asked, and off.
	pub fn new(limits: Limits) -> Remote {
		Remote {
			limits,
			on: false,
			bytes: HashMap::new(),
			held: 0,
			tight: false,
			clock: 0,
			wanted: HashMap::new(),
			// What is asked ahead waits in round 0, behind everything drawn.
			round: 1,
			stirred: false,
			ahead: false,
			asked: HashSet::new(),
			failed: HashMap::new(),
		}
	}

	pub fn is_on(&self) -> bool {
		self.on
	}

	/// Allows asking, or not (off: what was waiting is dropped, what came stays). True when it
	/// changes.
	pub fn set_on(&mut self, on: bool) -> bool {
		if self.on == on {
			return false;
		}
		self.on = on;
		self.failed.clear();
		if !on {
			for (id, _) in self.wanted.drain() {
				self.asked.remove(&id);
			}
		}
		true
	}

	/// Whether what is looked for from now on is asked ahead of its first drawing.
	pub fn set_ahead(&mut self, ahead: bool) {
		self.ahead = ahead;
	}

	/// Keeps no more than a device with little memory does, from the next image that comes.
	pub fn tighten(&mut self) {
		self.tight = true;
	}

	/// Whether the bytes of `id` are here.
	pub fn has(&self, id: &str) -> bool {
		self.bytes.contains_key(id)
	}

	/// What there is of `id`, asked now if it was not and it has an address (`linked`).
	pub fn find(&mut self, id: &str, linked: bool) -> Held {
		self.clock += 1;
		let now = self.clock;
		if let Some((bytes, used)) = self.bytes.get_mut(id) {
			*used = now;
			return Held::Bytes(bytes.clone());
		}
		let refused = self.failed.get(id).is_some_and(|failure| failure.waits);
		if !self.on || !linked || refused {
			return Held::None;
		}
		if self.asked.insert(id.to_string()) {
			let wait = Wait {
				round: if self.ahead { 0 } else { self.round },
				at: now,
				ahead: self.ahead,
			};
			self.wanted.insert(id.to_string(), wait);
		} else if !self.ahead
			&& let Some(wait) = self.wanted.get_mut(id)
			&& wait.round != self.round
		{
			// Within a round the first asking keeps its place: a list's order.
			wait.round = self.round;
			wait.at = now;
		}
		self.stirred |= !self.ahead;
		Held::Awaited
	}

	/// How many are with the host now.
	pub fn in_air(&self) -> usize {
		self.asked.len() - self.wanted.len()
	}

	/// Up to `most` images for the host to fetch, each with its `address`. One that no drawing
	/// looked for in `STALE_ROUNDS` is forgotten (it is asked again if it is drawn again).
	pub fn wanted(
		&mut self,
		most: usize,
		address: impl Fn(&str) -> Option<String>,
	) -> Vec<(String, String)> {
		if std::mem::take(&mut self.stirred) {
			self.round += 1;
		}
		let (round, asked) = (self.round, &mut self.asked);
		self.wanted.retain(|id, wait| {
			let stays = wait.ahead || wait.round + STALE_ROUNDS >= round;
			if !stays {
				asked.remove(id);
			}
			stays
		});
		let mut taken = Vec::new();
		while taken.len() < most
			&& let Some(id) = (self.wanted.iter())
				.max_by_key(|(_, wait)| (wait.round, std::cmp::Reverse(wait.at)))
				.map(|(id, _)| id.clone())
		{
			self.wanted.remove(&id);
			match address(&id) {
				Some(url) => taken.push((id, url)),
				None => {
					self.asked.remove(&id);
				}
			}
		}
		taken
	}

	/// Those that could not be had whose time to be asked again has come at `now`, each once:
	/// [`Remote::find`] asks for them from then on. A network that was cut is back, or not yet.
	pub fn due(&mut self, now: Instant) -> Vec<String> {
		let mut due = Vec::new();
		for (id, failure) in &mut self.failed {
			let pause = RETRY * 2_u32.saturating_pow(failure.tries - 1);
			if failure.waits
				&& !failure.lasting
				&& now.duration_since(failure.at) >= pause.min(RETRY_LONGEST)
			{
				failure.waits = false;
				due.push(id.clone());
			}
		}
		due
	}

	/// The host's answer for `id`: its bytes, or none when it could not be had (it is asked
	/// again later: [`Remote::due`]). One that is empty or too large is refused for good. True
	/// when it came; none when it was not asked.
	pub fn deliver(&mut self, id: &str, bytes: Option<Vec<u8>>) -> Option<bool> {
		if !self.asked.remove(id) {
			return None;
		}
		self.wanted.remove(id);
		let fits = |bytes: &Vec<u8>| !bytes.is_empty() && bytes.len() <= self.limits.largest;
		let lasting = bytes.is_some();
		let Some(bytes) = bytes.filter(fits) else {
			let tries = self.failed.get(id).map_or(0, |failure| failure.tries) + 1;
			let failure = Failure {
				tries,
				at: Instant::now(),
				waits: true,
				lasting,
			};
			self.failed.insert(id.to_string(), failure);
			return Some(false);
		};
		self.failed.remove(id);
		self.clock += 1;
		self.held += bytes.len();
		let kept = (Arc::new(bytes), self.clock);
		if let Some((old, _)) = self.bytes.insert(id.to_string(), kept) {
			self.held -= old.len();
		}
		let most = if self.tight {
			self.limits.tight
		} else {
			self.limits.held
		};
		while self.held > most && self.bytes.len() > 1 {
			let oldest = (self.bytes.iter()).min_by_key(|(_, (_, used))| *used);
			let Some(oldest) = oldest.map(|(id, _)| id.clone()) else {
				break;
			};
			if let Some((gone, _)) = self.bytes.remove(&oldest) {
				self.held -= gone.len();
			}
		}
		Some(true)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const LIMITS: Limits = Limits {
		held: 1_200,
		tight: 800,
		largest: 100,
	};

	fn remote() -> Remote {
		let mut remote = Remote::new(LIMITS);
		assert!(remote.set_on(true));
		remote
	}

	fn address(id: &str) -> Option<String> {
		(id != "nowhere").then(|| format!("https://example.org/{id}"))
	}

	fn keys(asked: Vec<(String, String)>) -> Vec<String> {
		asked.into_iter().map(|(id, _)| id).collect()
	}

	#[test]
	fn an_address_is_on_the_host_and_nowhere_else() {
		const HOST: &str = "https://images.example.org/";
		assert!(is_on(HOST, "https://images.example.org/a/b.png?w=516&q=80"));
		for other in [
			"http://images.example.org/a.png",
			"https://images.example.org.other.org/a.png",
			"https://images.example.org@other.org/a.png",
			"https://images.example.org/a/../../b.png",
			"https://images.example.org/a.png#x",
			"https://images.example.org/a b.png",
			"https://images.example.org/a\\b.png",
			"https://other.org/https://images.example.org/a.png",
			"file:///etc/passwd",
			"",
		] {
			assert!(!is_on(HOST, other), "{other}");
		}
		assert!(!is_on(HOST, &format!("{HOST}{}", "a".repeat(400))));
	}

	#[test]
	fn what_is_looked_for_is_asked_once_when_allowed() {
		let mut remote = Remote::new(LIMITS);
		assert_eq!(remote.find("a", true), Held::None);
		assert!(remote.wanted(8, address).is_empty());
		assert!(remote.set_on(true) && !remote.set_on(true));
		assert_eq!(remote.find("no-address", false), Held::None);
		for id in ["a", "a", "b", "nowhere"] {
			assert_eq!(remote.find(id, true), Held::Awaited);
		}
		let first = remote.wanted(1, address);
		assert_eq!(first, [("a".into(), "https://example.org/a".into())]);
		assert_eq!(remote.in_air(), 1);
		assert_eq!(keys(remote.wanted(8, address)), ["b"]);
		assert!(remote.wanted(8, address).is_empty());
		// What comes is kept; what was never asked is refused; too large could not be had.
		assert_eq!(remote.deliver("c", Some(vec![1])), None);
		assert_eq!(remote.deliver("a", Some(vec![1, 2])), Some(true));
		assert_eq!(remote.find("a", true), Held::Bytes(Arc::new(vec![1, 2])));
		assert_eq!(remote.deliver("b", Some(vec![0; 101])), Some(false));
		assert_eq!(remote.in_air(), 0);
		assert_eq!(remote.find("b", true), Held::None);
		assert!(remote.wanted(8, address).is_empty());
		// Off again: what is here stays, what waits is dropped.
		assert_eq!(remote.find("d", true), Held::Awaited);
		remote.set_on(false);
		assert!(remote.has("a") && remote.wanted(8, address).is_empty());
		assert_eq!(remote.find("d", true), Held::None);
	}

	#[test]
	fn what_is_drawn_now_goes_first_and_what_was_passed_is_dropped() {
		let mut remote = remote();
		let look = |remote: &mut Remote, ids: std::ops::RangeInclusive<usize>| {
			for id in ids {
				assert_eq!(remote.find(&id.to_string(), true), Held::Awaited);
			}
		};
		remote.set_ahead(true);
		look(&mut remote, 60..=60);
		remote.set_ahead(false);
		for screen in 0..5 {
			look(&mut remote, screen * 10 + 1..=screen * 10 + 10);
			assert!(remote.wanted(0, address).is_empty());
		}
		assert_eq!(keys(remote.wanted(3, address)), ["41", "42", "43"]);
		look(&mut remote, 44..=50);
		let rest = keys(remote.wanted(60, address));
		assert_eq!(rest, ["44", "45", "46", "47", "48", "49", "50", "60"]);
		// Drawn again, one that was dropped is asked again; with nothing drawn, none is.
		look(&mut remote, 1..=1);
		for _ in 0..10 {
			assert!(remote.wanted(0, address).is_empty());
		}
		assert_eq!(keys(remote.wanted(8, address)), ["1"]);
	}

	/// What a cut network lost is asked again after a while, longer after each failure; what
	/// came and was refused is not.
	#[test]
	fn what_could_not_be_had_is_asked_again_later() {
		let mut remote = remote();
		let mut now = Instant::now();
		for (id, answer) in [("a", None), ("large", Some(vec![0; 101]))] {
			assert_eq!(remote.find(id, true), Held::Awaited);
			assert_eq!(remote.wanted(8, address).len(), 1);
			assert_eq!(remote.deliver(id, answer), Some(false));
		}
		for wait in [30, 60, 120, 240, 480, 600, 600] {
			let wait = Duration::from_secs(wait);
			assert!(remote.due(now + wait / 2).is_empty());
			assert_eq!(remote.find("a", true), Held::None, "not yet");
			now = Instant::now();
			assert_eq!(remote.due(now + wait), ["a"]);
			assert!(remote.due(now + wait).is_empty(), "said once");
			assert_eq!(remote.find("a", true), Held::Awaited);
			assert_eq!(keys(remote.wanted(8, address)), ["a"]);
			assert_eq!(remote.deliver("a", None), Some(false));
		}
		assert!(remote.due(now + RETRY_LONGEST * 2) == ["a"]);
		assert_eq!(remote.find("a", true), Held::Awaited);
		assert_eq!(remote.deliver("a", Some(vec![1])), Some(true));
		// Neither what came nor what was refused is said again.
		assert!(remote.due(now + RETRY_LONGEST * 2).is_empty());
		assert_eq!(remote.find("large", true), Held::None);
	}

	#[test]
	fn the_least_recently_used_go_past_the_budget() {
		let mut remote = remote();
		let come = |remote: &mut Remote, id: &str| {
			remote.find(id, true);
			assert_eq!(remote.deliver(id, Some(vec![0; 100])), Some(true));
		};
		for id in 0..13 {
			come(&mut remote, &id.to_string());
		}
		assert!(!remote.has("0") && remote.has("1") && remote.has("12"));
		remote.find("1", true);
		remote.tighten();
		come(&mut remote, "last");
		assert_eq!(remote.bytes.len(), 8);
		assert!(remote.has("1") && remote.has("last") && !remote.has("2"));
	}
}
