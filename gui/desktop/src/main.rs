//! AxTable on a desktop, with Lantern Duel. The command line is described at
//! `axtable::run_desktop`.

#![cfg_attr(all(windows, feature = "windowed"), windows_subsystem = "windows")]

axtable::games!(axtable_lantern::ENTRY);

fn main() -> Result<(), String> {
	axtable::run_desktop(std::env::args().skip(1).collect())
}
