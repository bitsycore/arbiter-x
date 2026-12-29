//! The window's call for the player when a game waits for them (`Client::take_alert`): the
//! taskbar or dock entry blinks while the window is not the one in front, and a short chime
//! plays. Desktop and phones; a browser's page does its own (`web/page/main.js`).

use sdl3::sys::audio::{
	SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK, SDL_AUDIO_F32, SDL_AudioSpec, SDL_AudioStream,
	SDL_ClearAudioStream, SDL_OpenAudioDeviceStream, SDL_PutAudioStreamData,
	SDL_ResumeAudioStreamDevice,
};
use sdl3::sys::video::{
	SDL_FLASH_UNTIL_FOCUSED, SDL_FlashWindow, SDL_GetWindowFlags, SDL_WINDOW_INPUT_FOCUS,
	SDL_Window,
};

use crate::client::Alert;

/// Samples a second of the chime.
const RATE: i32 = 48_000;

/// The chime's sound device, opened the first time it rings (a build that never alerts never
/// opens one).
pub struct Chime {
	/// None before the first ring; null when the system gave no device (then silent).
	stream: Option<*mut SDL_AudioStream>,
}

impl Chime {
	pub fn new() -> Chime {
		Chime { stream: None }
	}

	/// Calls the player: blinks `window`'s entry until it is in front, if it is not, and
	/// plays the chime when the alert asks for it.
	pub fn call(&mut self, window: *mut SDL_Window, alert: Alert) {
		blink(window);
		if alert.sound {
			self.ring();
		}
	}

	fn ring(&mut self) {
		let stream = *self.stream.get_or_insert_with(|| {
			let spec = SDL_AudioSpec {
				format: SDL_AUDIO_F32,
				channels: 1,
				freq: RATE,
			};
			// SAFETY: the audio part of SDL is started first; a failure gives null, kept
			// as "no sound".
			unsafe {
				if !sdl3::sys::init::SDL_InitSubSystem(sdl3::sys::init::SDL_INIT_AUDIO) {
					return std::ptr::null_mut();
				}
				let stream = SDL_OpenAudioDeviceStream(
					SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK,
					&spec,
					None,
					std::ptr::null_mut(),
				);
				if !stream.is_null() {
					SDL_ResumeAudioStreamDevice(stream);
				}
				stream
			}
		});
		if stream.is_null() {
			return;
		}
		let samples = chime();
		let bytes = std::mem::size_of_val(samples.as_slice());
		// SAFETY: a live stream of this format; SDL copies the samples. A chime still
		// playing is cut short by the new one.
		unsafe {
			SDL_ClearAudioStream(stream);
			SDL_PutAudioStreamData(stream, samples.as_ptr().cast(), bytes as i32);
		}
	}
}

/// Whether `window` is the one in front (it has the keyboard).
pub fn in_front(window: *mut SDL_Window) -> bool {
	// SAFETY: `window` is the host's live window, on the thread that made it.
	unsafe { SDL_GetWindowFlags(window) & SDL_WINDOW_INPUT_FOCUS != 0 }
}

/// Blinks `window`'s entry in the taskbar or the dock until it is in front, if it is not.
pub fn blink(window: *mut SDL_Window) {
	if !in_front(window) {
		// SAFETY: `window` is the host's live window, on the thread that made it.
		unsafe {
			SDL_FlashWindow(window, SDL_FLASH_UNTIL_FOCUSED);
		}
	}
}

/// Two soft notes, the second a fifth above the first, each fading out: about a third of a
/// second in all.
pub fn chime() -> Vec<f32> {
	const NOTES: [(f32, f32); 2] = [(659.25, 0.0), (987.77, 0.11)];
	const LENGTH: f32 = 0.36;
	const LOUD: f32 = 0.16;
	let rate = RATE as f32;
	(0..(LENGTH * rate) as usize)
		.map(|index| {
			let time = index as f32 / rate;
			NOTES
				.iter()
				.filter(|(_, start)| time >= *start)
				.map(|(pitch, start)| {
					let since = time - start;
					// A quick rise (no click), then a fade.
					let shape = (since / 0.006).min(1.0) * (-since * 14.0).exp();
					(std::f32::consts::TAU * pitch * since).sin() * shape * LOUD
				})
				.sum()
		})
		.collect()
}

#[cfg(test)]
mod tests {
	/// The chime is short, quiet, starts and ends near silence (no click).
	#[test]
	fn the_chime_is_short_and_soft() {
		let samples = super::chime();
		let seconds = samples.len() as f32 / super::RATE as f32;
		assert!((0.2..0.6).contains(&seconds));
		let loudest = samples
			.iter()
			.fold(0.0_f32, |most, sample| most.max(sample.abs()));
		assert!((0.05..0.4).contains(&loudest), "{loudest}");
		assert!(samples[0].abs() < 0.001);
		assert!(samples[samples.len() - 1].abs() < 0.01);
	}
}
