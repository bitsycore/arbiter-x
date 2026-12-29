//! AxTable for Android, with Lantern Duel: SDL's Java activity loads `libmain.so` and calls
//! `SDL_main` (`arbiter_x_table::android`). On any other system this crate is empty.

#![cfg(target_os = "android")]

arbiter_x_table::games!(arbiter_x_table_lantern::ENTRY);

/// The entry point SDL's activity calls.
#[unsafe(no_mangle)]
pub extern "C" fn SDL_main(
	_argc: std::ffi::c_int,
	_argv: *mut *mut std::ffi::c_char,
) -> std::ffi::c_int {
	arbiter_x_table::android::main()
}
