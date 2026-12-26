//! AxTable for an iPad or iPhone, with Lantern Duel (`axtable::ios`). On any other system
//! this program does nothing.

#[cfg(target_os = "ios")]
axtable::games!(axtable_lantern::ENTRY);

#[cfg(target_os = "ios")]
fn main() {
	axtable::ios::main()
}

#[cfg(not(target_os = "ios"))]
fn main() {}
