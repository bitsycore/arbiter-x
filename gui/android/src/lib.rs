//! AxTable for Android, with Lantern Duel: SDL's Java activity loads `libmain.so` and calls
//! `SDL_main` (`axtable::android`). On any other system this crate is empty.

#![cfg(target_os = "android")]

axtable::games!(axtable_lantern::ENTRY);

/// The entry point SDL's activity calls.
#[unsafe(no_mangle)]
pub extern "C" fn SDL_main(
	_argc: std::ffi::c_int,
	_argv: *mut *mut std::ffi::c_char,
) -> std::ffi::c_int {
	axtable::android::main()
}
