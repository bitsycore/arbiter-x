//! AxTable on a desktop, with Lantern Duel. The command line is described at
//! `arbiter_x_table::run_desktop`.

#![cfg_attr(all(windows, feature = "windowed"), windows_subsystem = "windows")]

arbiter_x_table::games!(arbiter_x_table_lantern::ENTRY);

fn main() -> Result<(), String> {
	arbiter_x_table::run_desktop(std::env::args().skip(1).collect())
}
