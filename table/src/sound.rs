//! The program's sound: the recording of the one cue it plays, built in (10 KB), and what
//! plays it on a desktop or a phone (SDL's audio; a browser's page plays it itself, `web.rs`
//! hands it the samples). A recording by HaelDB ("UI Sounds", OpenGameArt), CC0; made by
//! `table/scripts/sounds.py` from the pack, whose file form [`decode`] reads.

use arbiter_x_kit::sound::Cue;

/// The game waits for the player after another player acted: in their turn, or as the
/// player's own turn begins.
pub const ASKED: Cue = Cue(0);

/// The same sound, asked by the Settings page to try a volume: heard whatever
/// [`set_away_only`] says.
pub const TRIED: Cue = Cue(1);

/// Samples a second of every recording, one channel.
pub const RATE: i32 = 24_000;

const RECORDING: &[u8] = include_bytes!("../assets/sounds/asked.adp");

/// Each cue's recording and how loud it plays.
const BANK: [(Cue, &[u8], f32); 2] = [(ASKED, RECORDING, 1.0), (TRIED, RECORDING, 1.0)];

/// The player asked for sounds only while the window is not in front.
static AWAY_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_away_only(on: bool) {
	AWAY_ONLY.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the host plays `cue` now, its window in front or not.
pub fn heard(cue: Cue, in_front: bool) -> bool {
	cue == TRIED || !in_front || !AWAY_ONLY.load(std::sync::atomic::Ordering::Relaxed)
}

/// How loud `cue` plays now (its own level and the player's), or none when it has no
/// recording or sound is off.
pub fn gain(cue: Cue) -> Option<f32> {
	let level = f32::from(arbiter_x_kit::sound::level()) / 100.0;
	BANK.iter()
		.find(|(known, ..)| *known == cue)
		.map(|(.., gain)| gain * level)
		.filter(|gain| *gain > 0.0)
}

/// The samples of `cue`, read from its recording.
pub fn samples(cue: Cue) -> Option<Vec<i16>> {
	BANK.iter()
		.find(|(known, ..)| *known == cue)
		.map(|(_, data, _)| decode(data))
}

/// Reads a recording: its number of samples (4 bytes, little endian), then IMA ADPCM, 4 bits
/// a sample, the low half of each byte first, the coder starting from zero. What a short
/// file lacks is left out.
pub fn decode(data: &[u8]) -> Vec<i16> {
	const STEPS: [i32; 89] = [
		7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60,
		66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371,
		408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878,
		2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845,
		8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086,
		29794, 32767,
	];
	const MOVES: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
	let Some((count, packed)) = data.split_first_chunk::<4>() else {
		return Vec::new();
	};
	let count = (u32::from_le_bytes(*count) as usize).min(packed.len() * 2);
	let (mut value, mut index) = (0_i32, 0_i32);
	(0..count)
		.map(|at| {
			let nibble = i32::from(packed[at / 2] >> (4 * (at % 2))) & 15;
			let step = STEPS[index as usize];
			let mut change = step >> 3;
			if nibble & 4 != 0 {
				change += step;
			}
			if nibble & 2 != 0 {
				change += step >> 1;
			}
			if nibble & 1 != 0 {
				change += step >> 2;
			}
			value = if nibble & 8 != 0 {
				value - change
			} else {
				value + change
			}
			.clamp(-32768, 32767);
			index = (index + MOVES[(nibble & 7) as usize]).clamp(0, 88);
			value as i16
		})
		.collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub use player::Player;

#[cfg(not(target_arch = "wasm32"))]
mod player {
	use std::collections::HashMap;

	use arbiter_x_kit::sound::Cue;
	use sdl3::sys::audio::{
		SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK, SDL_AUDIO_S16, SDL_AudioSpec, SDL_AudioStream,
		SDL_ClearAudioStream, SDL_FlushAudioStream, SDL_GetAudioStreamQueued,
		SDL_OpenAudioDeviceStream, SDL_PutAudioStreamData, SDL_ResumeAudioStreamDevice,
		SDL_SetAudioStreamGain,
	};

	/// The most sounds heard at once: one more takes the place of the oldest.
	const VOICES: usize = 2;

	/// Plays cues through SDL: two streams on the system's sound device, which mixes them.
	/// Nothing is opened before the first sound, and a system with no device stays silent.
	pub struct Player {
		voices: Vec<*mut SDL_AudioStream>,
		/// The voice the next sound takes when all are busy.
		next: usize,
		/// The system gave no device.
		mute: bool,
		read: HashMap<Cue, Vec<i16>>,
	}

	impl Default for Player {
		fn default() -> Player {
			Player::new()
		}
	}

	impl Player {
		pub fn new() -> Player {
			Player {
				voices: Vec::new(),
				next: 0,
				mute: false,
				read: HashMap::new(),
			}
		}

		pub fn play(&mut self, cue: Cue) {
			let Some(gain) = super::gain(cue) else {
				return;
			};
			let Some(voice) = self.voice() else {
				return;
			};
			let samples = self
				.read
				.entry(cue)
				.or_insert_with(|| super::samples(cue).unwrap_or_default());
			let bytes = std::mem::size_of_val(samples.as_slice());
			// SAFETY: a live stream of 16-bit samples; SDL copies them.
			unsafe {
				SDL_ClearAudioStream(voice);
				SDL_SetAudioStreamGain(voice, gain);
				SDL_PutAudioStreamData(voice, samples.as_ptr().cast(), bytes as i32);
				// The whole of it is played: nothing waits for more to come.
				SDL_FlushAudioStream(voice);
			}
		}

		/// The bytes still to be played, over every voice.
		#[cfg(test)]
		pub fn queued(&self) -> i32 {
			// SAFETY: every voice is a stream this player opened and never closed.
			self.voices
				.iter()
				.map(|voice| unsafe { SDL_GetAudioStreamQueued(*voice) })
				.sum()
		}

		/// A voice that plays nothing, a new one while there is room, else the oldest.
		fn voice(&mut self) -> Option<*mut SDL_AudioStream> {
			if self.mute {
				return None;
			}
			// SAFETY: every voice is a stream this player opened and never closed.
			let idle = self
				.voices
				.iter()
				.copied()
				.find(|voice| unsafe { SDL_GetAudioStreamQueued(*voice) } <= 0);
			if idle.is_some() {
				return idle;
			}
			if self.voices.len() < VOICES {
				let Some(voice) = open() else {
					// No device: not asked again. Voices already open keep playing.
					self.mute = self.voices.is_empty();
					return self.voices.first().copied();
				};
				self.voices.push(voice);
				return Some(voice);
			}
			self.next = (self.next + 1) % self.voices.len();
			Some(self.voices[self.next])
		}
	}

	fn open() -> Option<*mut SDL_AudioStream> {
		let spec = SDL_AudioSpec {
			format: SDL_AUDIO_S16,
			channels: 1,
			freq: super::RATE,
		};
		// SAFETY: the audio part of SDL is started first (counted: once more is harmless); a
		// failure gives null, kept as "no sound".
		unsafe {
			if !sdl3::sys::init::SDL_InitSubSystem(sdl3::sys::init::SDL_INIT_AUDIO) {
				return None;
			}
			let stream = SDL_OpenAudioDeviceStream(
				SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK,
				&spec,
				None,
				std::ptr::null_mut(),
			);
			if stream.is_null() {
				return None;
			}
			SDL_ResumeAudioStreamDevice(stream);
			Some(stream)
		}
	}
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	/// Held by a test that sets what is the whole program's (the level, `AWAY_ONLY`).
	pub fn alone() -> std::sync::MutexGuard<'static, ()> {
		static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
		ONE.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner)
	}

	/// Every recording reads whole, is short, is heard, and ends in silence (no click).
	#[test]
	fn every_cue_has_a_short_recording() {
		for (cue, data, gain) in BANK {
			let samples = decode(data);
			let seconds = samples.len() as f32 / RATE as f32;
			assert!((0.02..=1.0).contains(&seconds), "{cue:?}: {seconds} s");
			assert_eq!(data.len(), 4 + samples.len().div_ceil(2), "{cue:?}");
			let loudest = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
			assert!(loudest > 3000, "{cue:?}: {loudest}");
			let last = samples[samples.len() - 1].unsigned_abs();
			assert!(last < 1200, "{cue:?} ends at {last}");
			assert!((0.1..=1.0).contains(&gain));
		}
		assert!(samples(Cue(200)).is_none());
	}

	/// On a machine with a sound device (by hand: `--ignored`): the player takes the sound
	/// and the device plays it to its end.
	#[cfg(not(target_arch = "wasm32"))]
	#[test]
	#[ignore = "needs a sound device"]
	fn the_device_plays_a_cue_to_its_end() {
		let mut player = Player::new();
		player.play(ASKED);
		let queued = player.queued();
		assert!(queued > 0, "nothing was queued: {}", sdl3::get_error());
		std::thread::sleep(std::time::Duration::from_millis(1600));
		assert_eq!(player.queued(), 0, "the device did not take the sound");
		// The program's end: SDL closes with the voices still open, and must return.
		// SAFETY: nothing of SDL is used after it.
		unsafe { sdl3::sys::init::SDL_Quit() };
	}

	#[test]
	fn a_cut_recording_reads_what_it_has() {
		assert!(decode(&[1, 0]).is_empty());
		assert_eq!(decode(&[200, 0, 0, 0, 0x77]).len(), 2);
	}

	#[test]
	fn away_only_keeps_the_sound_for_a_window_not_in_front() {
		let _alone = alone();
		assert!(heard(ASKED, true) && heard(ASKED, false));
		set_away_only(true);
		assert!(!heard(ASKED, true), "in front: silent");
		assert!(heard(ASKED, false), "away: heard");
		assert!(heard(TRIED, true), "a volume tried is always heard");
		set_away_only(false);
	}

	#[test]
	fn the_players_level_scales_every_cue() {
		let _alone = alone();
		assert!(gain(ASKED).is_some_and(|gain| gain > 0.0));
		assert!(gain(Cue(200)).is_none());
	}
}
