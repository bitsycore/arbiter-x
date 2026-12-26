//! The clock and the system's random source, the same on the desktop, on phones and in a
//! browser (which has no `std::time::Instant`: the page's `performance.now()` instead).

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

/// A point in time read from the page's `performance.now()` (milliseconds).
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Instant(f64);

#[cfg(target_arch = "wasm32")]
impl Instant {
	pub fn now() -> Instant {
		let millis = web_sys::window()
			.and_then(|window| window.performance())
			.map_or_else(js_sys::Date::now, |performance| performance.now());
		Instant(millis)
	}

	pub fn elapsed(&self) -> std::time::Duration {
		std::time::Duration::from_secs_f64((Instant::now().0 - self.0).max(0.0) / 1000.0)
	}
}

/// Seconds since 1970, by this machine's clock.
pub fn unix_seconds() -> u64 {
	#[cfg(not(target_arch = "wasm32"))]
	{
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0, |since| since.as_secs())
	}
	#[cfg(target_arch = "wasm32")]
	{
		(js_sys::Date::now() / 1000.0) as u64
	}
}

/// Fills `bytes` from the system's random source (the browser's `crypto`): what a secret is
/// made from. False when there is none.
pub fn secret(bytes: &mut [u8]) -> bool {
	#[cfg(not(target_arch = "wasm32"))]
	{
		getrandom::fill(bytes).is_ok()
	}
	#[cfg(target_arch = "wasm32")]
	{
		web_sys::window()
			.and_then(|window| window.crypto().ok())
			.is_some_and(|crypto| crypto.get_random_values_with_u8_array(bytes).is_ok())
	}
}
