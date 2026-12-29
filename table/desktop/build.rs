//! Gives the Windows executable its icon (`../assets/icon/icon.ico`, drawn by `ax.py table icon`).

fn main() {
	println!("cargo:rerun-if-changed=../assets/icon/axtable.rc");
	println!("cargo:rerun-if-changed=../assets/icon/icon.ico");
	if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
		embed_resource::compile("../assets/icon/axtable.rc", embed_resource::NONE)
			.manifest_optional()
			.expect("the icon resource compiles");
	}
}
