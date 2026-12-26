//! Sounds a screen asks for. The kit plays nothing: a widget or a game names a [`Cue`], and
//! the window's host takes what was asked once a frame and plays it with the system it has.
//! A cue is a number; which sound it is belongs to the program (its sound bank). The kit's
//! own widgets ask for none.
//!
//! What is asked is kept per thread (a screen lives on one), so a test reads its own.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU8, Ordering};

/// A sound by its number in the program's bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cue(pub u8);

/// How loud sounds are, 0 (none are asked) to 100.
static LEVEL: AtomicU8 = AtomicU8::new(100);

/// The most cues kept between two frames: a burst is not a wall of sound, and a screen
/// with no host (a test) keeps no more.
const MOST: usize = 8;

thread_local! {
	static ASKED: RefCell<Vec<Cue>> = const { RefCell::new(Vec::new()) };
}

pub fn set_level(level: u8) {
	LEVEL.store(level.min(100), Ordering::Relaxed);
}

pub fn level() -> u8 {
	LEVEL.load(Ordering::Relaxed)
}

/// Asks for `cue`. One frame plays a cue once however many asked.
pub fn play(cue: Cue) {
	if level() == 0 {
		return;
	}
	ASKED.with_borrow_mut(|asked| {
		if asked.len() < MOST && !asked.contains(&cue) {
			asked.push(cue);
		}
	});
}

/// What was asked since the last call, in order: the host's, once a frame.
pub fn take() -> Vec<Cue> {
	ASKED.with_borrow_mut(std::mem::take)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_frame_plays_a_cue_once_and_silence_asks_nothing() {
		take();
		play(Cue(0));
		play(Cue(9));
		play(Cue(0));
		assert_eq!(take(), vec![Cue(0), Cue(9)]);
		assert!(take().is_empty());
		for number in 0..40 {
			play(Cue(number));
		}
		assert_eq!(take().len(), MOST);
		set_level(0);
		play(Cue(0));
		assert!(take().is_empty());
		set_level(100);
	}
}
