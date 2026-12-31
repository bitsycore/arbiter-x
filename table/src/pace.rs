//! When a host draws: how long the window's loop waits for events between two frames, and
//! whether a page's animation frame draws one.

use std::time::Duration;

/// The time between frames while something moves, in milliseconds.
const FRAME: u32 = 16;
/// The time between frames when only ambient motion is left, in milliseconds (15 a second).
const AMBIENT_FRAME: u32 = 66;
/// How long the loop waits for an event when it has no frame to draw, in milliseconds.
const REST: u32 = 30;
/// The least time between two frames of a page: under a 60 Hz screen's 16.7 ms, so every frame
/// of one is drawn, and over a 120 Hz screen's 8.3 ms, so every other frame of that one is.
#[cfg(any(test, target_arch = "wasm32"))]
const FASTEST_FRAME: Duration = Duration::from_millis(10);

/// What asks for frames.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Motion {
	/// Something moves.
	pub animating: bool,
	/// Nothing but ambient motion (a menu's drifting wall): it follows no finger, and every
	/// frame costs a phone's CPU.
	pub ambient: bool,
	/// The window just changed: frames go on for a moment.
	pub settling: bool,
	/// The window is not seen: no frame is drawn.
	pub hidden: bool,
}

/// How long to wait for an event, in milliseconds, `since` the last frame: what is left of the
/// time between two (a fixed wait on top of the drawing time makes the pace uneven).
pub(crate) fn wait(motion: Motion, since: Duration) -> u32 {
	let pace = if motion.ambient && !motion.settling {
		AMBIENT_FRAME
	} else {
		FRAME
	};
	if !motion.hidden && (motion.animating || motion.settling) {
		pace.saturating_sub(since.as_millis() as u32)
	} else {
		REST
	}
}

/// Whether a page draws now, `since` its last frame. `dirty`: something changed since;
/// `cleared`: its canvas was given a new size, which empties it.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn draws(motion: Motion, (dirty, cleared): (bool, bool), since: Duration) -> bool {
	if cleared {
		return true;
	}
	if !(dirty || motion.animating) {
		return false;
	}
	// A screen that asks for 120 frames a second gets 60: half the heat for motion no one
	// tells apart on a card table. What changed stays to draw at the next frame.
	if since < FASTEST_FRAME {
		return false;
	}
	dirty || !motion.ambient || since >= Duration::from_millis(AMBIENT_FRAME.into())
}

#[cfg(test)]
mod tests {
	use super::*;

	const MOVES: Motion = Motion {
		animating: true,
		ambient: false,
		settling: false,
		hidden: false,
	};
	const DRIFTS: Motion = Motion {
		ambient: true,
		..MOVES
	};

	fn ms(count: u64) -> Duration {
		Duration::from_millis(count)
	}

	#[test]
	fn the_loop_waits_for_what_is_left_of_a_frame() {
		assert_eq!(wait(MOVES, ms(6)), 10);
		assert_eq!(wait(MOVES, ms(40)), 0);
		assert_eq!(wait(DRIFTS, ms(6)), 60);
		assert_eq!(wait(Motion::default(), ms(500)), REST);
		let settling = Motion {
			settling: true,
			..DRIFTS
		};
		assert_eq!(wait(settling, ms(6)), 10);
	}

	/// Nothing draws in a window that is not seen, so its last frame only gets older: the loop
	/// still waits between two turns.
	#[test]
	fn a_window_that_is_not_seen_does_not_spin() {
		for motion in [Motion::default(), MOVES, DRIFTS] {
			let hidden = Motion {
				hidden: true,
				..motion
			};
			assert_eq!(wait(hidden, ms(5_000)), REST, "{motion:?}");
		}
	}

	#[test]
	fn a_page_draws_what_changed_and_what_moves() {
		assert!(!draws(Motion::default(), (false, false), ms(500)));
		assert!(draws(Motion::default(), (true, false), ms(16)));
		assert!(draws(MOVES, (false, false), ms(16)) && !draws(MOVES, (true, false), ms(8)));
		assert!(!draws(DRIFTS, (false, false), ms(16)) && draws(DRIFTS, (false, false), ms(66)));
		assert!(draws(DRIFTS, (true, false), ms(16)));
	}

	/// A canvas given a new size is empty until it is drawn: at once, however short ago the
	/// last frame was.
	#[test]
	fn a_canvas_just_emptied_is_drawn_at_once() {
		for motion in [Motion::default(), MOVES, DRIFTS] {
			assert!(draws(motion, (true, true), ms(1)), "{motion:?}");
		}
	}
}
