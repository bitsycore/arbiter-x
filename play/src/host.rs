//! What differs from one system to another and needs no window: how much memory there is to
//! hold, a random seed, a secret, the date. A browser (`wasm32`) has no process id and no
//! system clock: it asks the page.

/// A phone or tablet build (Android, iOS): smaller caches, as the system ends an app that
/// holds too much memory.
pub const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// Little memory to hold: a phone or tablet, and a browser's page, which may be on one (a
/// tab that holds too much is ended too, and a page's memory never shrinks).
pub const TIGHT: bool = PHONE || cfg!(target_arch = "wasm32");

/// A number that differs from run to run (a random opponent).
pub fn entropy() -> u64 {
	#[cfg(not(target_arch = "wasm32"))]
	{
		let nanos = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0, |elapsed| elapsed.as_nanos() as u64);
		nanos ^ u64::from(std::process::id())
	}
	#[cfg(target_arch = "wasm32")]
	{
		(js_sys::Math::random() * u32::MAX as f64) as u64 ^ js_sys::Date::now() as u64
	}
}

/// Fills `bytes` from the system's random source (the browser's `crypto`): what a secret is
/// made of. False when there is none; `bytes` is then not to be used.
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

/// Days since 1970-01-01 to a calendar date (proleptic Gregorian; Howard Hinnant's method).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z - era * 146_097;
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
	let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
	let year = yoe + era * 400 + i64::from(month <= 2);
	(year, month, day)
}

/// Seconds since 1970 (UTC), for dating finished games.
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
