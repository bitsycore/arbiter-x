//! AxTable for an iPad or iPhone, with Lantern Duel (`arbiter_x_table::ios`). On any other system
//! this program does nothing.

#[cfg(target_os = "ios")]
arbiter_x_table::games!(arbiter_x_table_lantern::ENTRY);

#[cfg(target_os = "ios")]
fn main() {
	arbiter_x_table::ios::main()
}

#[cfg(not(target_os = "ios"))]
fn main() {}
