//! A clock that works on the desktop, on phones and in a browser (which has no
//! `std::time::Instant`: the page's `performance.now()` instead).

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
		Instant::now().duration_since(*self)
	}

	/// Time from `earlier` to this one (zero if it is later).
	pub fn duration_since(&self, earlier: Instant) -> std::time::Duration {
		std::time::Duration::from_secs_f64((self.0 - earlier.0).max(0.0) / 1000.0)
	}
}

#[cfg(target_arch = "wasm32")]
impl std::ops::SubAssign<std::time::Duration> for Instant {
	fn sub_assign(&mut self, by: std::time::Duration) {
		self.0 -= by.as_secs_f64() * 1000.0;
	}
}
