//! `axserver`: runs the common server (`arbiter_x_relay_server::serve`).

#![forbid(unsafe_code)]

use std::net::SocketAddr;

use arbiter_x_relay_server::Limits;

const USAGE: &str =
	"usage: axserver [--listen ADDRESS:PORT] [--status ADDRESS:PORT] [--trust-proxy]
                [--connections N] [--per-address N] [--reports FOLDER] | axserver --version

  --listen ADDRESS:PORT  where to listen (default 127.0.0.1:8765: this machine only, for a
                         reverse proxy that adds TLS; clients refuse a server without it)
  --status ADDRESS:PORT  also answer what is open now (connections, rooms, games) as JSON
                         over HTTP there: for this machine's own panel, never a port
                         players can reach (it names the listed rooms)
  --trust-proxy          read a client's address from X-Forwarded-For (its last entry):
                         only behind a reverse proxy that sets it
  --connections N        connections at once, all told (default 2000)
  --per-address N        connections at once from one address (default 8)
  --reports FOLDER       keep the bug reports players send there, zipped, as text only
                         (made if missing; without it they are refused)";

fn main() {
	let mut listen: SocketAddr = ([127, 0, 0, 1], 8765).into();
	let mut status: Option<SocketAddr> = None;
	let mut limits = Limits::default();
	let mut args = std::env::args().skip(1);
	let fail = |why: &str| -> ! {
		eprintln!("{why}\n{USAGE}");
		std::process::exit(2);
	};
	while let Some(arg) = args.next() {
		match arg.as_str() {
			"--listen" => match args.next().and_then(|value| value.parse().ok()) {
				Some(address) => listen = address,
				None => fail("--listen needs ADDRESS:PORT"),
			},
			"--status" => match args.next().and_then(|value| value.parse().ok()) {
				Some(address) => status = Some(address),
				None => fail("--status needs ADDRESS:PORT"),
			},
			"--trust-proxy" => limits.trust_proxy = true,
			"--connections" => match args.next().and_then(|value| value.parse().ok()) {
				Some(count) => limits.connections = count,
				None => fail("--connections needs a number"),
			},
			"--per-address" => match args.next().and_then(|value| value.parse().ok()) {
				Some(count) => limits.per_address = count,
				None => fail("--per-address needs a number"),
			},
			"--reports" => match args.next().filter(|folder| !folder.is_empty()) {
				Some(folder) => limits.reports = Some(folder.into()),
				None => fail("--reports needs a folder"),
			},
			"--version" => {
				let (name, version) = arbiter_x_relay_server::version_info();
				println!("axserver {version} ({name})");
				return;
			}
			"-h" | "--help" => {
				println!("{USAGE}");
				return;
			}
			_ => fail(&format!("unknown argument {arg}")),
		}
	}
	let runtime = match tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
	{
		Ok(runtime) => runtime,
		Err(error) => {
			eprintln!("axserver: no runtime: {error}");
			std::process::exit(1);
		}
	};
	let ended = runtime.block_on(async {
		let listener = tokio::net::TcpListener::bind(listen).await?;
		eprintln!(
			"axserver {}: listening on {listen} (protocol {})",
			env!("CARGO_PKG_VERSION"),
			arbiter_x_relay_server::PROTOCOL
		);
		let status = match status {
			Some(address) => {
				let listener = tokio::net::TcpListener::bind(address).await?;
				eprintln!("axserver: status on {address}");
				Some(listener)
			}
			None => None,
		};
		if let Some(folder) = &limits.reports {
			eprintln!("axserver: bug reports in {}", folder.display());
		}
		arbiter_x_relay_server::serve_with_status(listener, status, limits).await
	});
	if let Err(error) = ended {
		eprintln!("axserver: {error}");
		std::process::exit(1);
	}
}
