//! Images fetched one at a time from the one host a game allows, for packs that hold only
//! their addresses: a few threads, each image kept in a folder of the player's files once it
//! came, so it is fetched once. Only on the desktop and phones: a browser's page fetches them
//! itself.
//!
//! Nothing but an address the game accepts (`Allowed`) is asked for, over HTTPS only, with no
//! redirect followed, a time limit and a size limit.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Whether an address may be asked: the game's own rule, whatever a pack says.
pub type Allowed = fn(&str) -> bool;

/// Images fetched at once.
const THREADS: usize = 4;
/// How many may be asked and not back yet: a little ahead of the threads.
const AHEAD: usize = THREADS * 2;

/// A key with its address in, the key with the image's bytes (or none) out.
type Job = (String, String);
type Done = (String, Option<Vec<u8>>);

pub struct Fetcher {
	jobs: Sender<Job>,
	done: Receiver<Done>,
	flying: usize,
}

impl Fetcher {
	/// The fetcher keeping its images in `cache` (made when the first one comes), each of
	/// `most` bytes at the most.
	pub fn new(cache: PathBuf, allowed: Allowed, most: usize) -> Option<Fetcher> {
		// TLS by rustls with ring, as for games online; set once for the
		// program (a second time changes nothing).
		#[allow(deprecated)]
		let _ = rustls::crypto::ring::default_provider().install_default();
		let agent: ureq::Agent = ureq::Agent::config_builder()
			.timeout_global(Some(Duration::from_secs(20)))
			.max_redirects(0)
			.https_only(true)
			.user_agent("AxTable")
			.build()
			.into();
		let (jobs, inbox) = channel::<Job>();
		let (outbox, done) = channel::<Done>();
		let inbox = Arc::new(Mutex::new(inbox));
		for number in 0..THREADS {
			let (inbox, outbox) = (inbox.clone(), outbox.clone());
			let (agent, cache) = (agent.clone(), cache.clone());
			std::thread::Builder::new()
				.name(format!("art-fetch-{number}"))
				.spawn(move || {
					loop {
						// The lock is held only to take a job.
						let job = match inbox.lock() {
							Ok(inbox) => inbox.recv(),
							Err(_) => return,
						};
						let Ok((key, url)) = job else {
							return;
						};
						let bytes = image(&agent, &cache, &key, &url, allowed, most);
						if outbox.send((key, bytes)).is_err() {
							return;
						}
					}
				})
				.ok()?;
		}
		Some(Fetcher {
			jobs,
			done,
			flying: 0,
		})
	}

	/// How many more may be asked now.
	pub fn free(&self) -> usize {
		AHEAD.saturating_sub(self.flying)
	}

	pub fn ask(&mut self, key: String, url: String) {
		if self.jobs.send((key, url)).is_ok() {
			self.flying += 1;
		}
	}

	/// An image that came (or could not be had), if any.
	pub fn poll(&mut self) -> Option<Done> {
		let done = self.done.try_recv().ok()?;
		self.flying = self.flying.saturating_sub(1);
		Some(done)
	}
}

/// The file an image is kept in: its key and a mark of its address (a changed image has a new
/// address, so a new file). None for a key that is not a plain name: it is then not kept.
fn cached(cache: &Path, key: &str, url: &str) -> Option<PathBuf> {
	let plain = !key.is_empty()
		&& key.len() <= 80
		&& !key.starts_with('.')
		&& key
			.bytes()
			.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
	// FNV-1a: a name, not a secret.
	let mark = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |mark, byte| {
		(mark ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
	});
	plain.then(|| cache.join(format!("{key}-{mark:016x}.img")))
}

/// The image of `key`: from the folder, else from its address (then kept in the folder).
fn image(
	agent: &ureq::Agent,
	cache: &Path,
	key: &str,
	url: &str,
	allowed: Allowed,
	most: usize,
) -> Option<Vec<u8>> {
	if !allowed(url) {
		return None;
	}
	let file = cached(cache, key, url);
	if let Some(file) = &file
		&& let Ok(bytes) = std::fs::read(file)
		&& !bytes.is_empty()
		&& bytes.len() <= most
	{
		return Some(bytes);
	}
	let mut response = agent.get(url).call().ok()?;
	let bytes = response
		.body_mut()
		.with_config()
		.limit(most as u64)
		.read_to_vec()
		.ok()?;
	if bytes.is_empty() {
		return None;
	}
	if let Some(file) = &file {
		// Written beside it, then swapped in: never half an image under its name.
		let temporary = file.with_extension("tmp");
		if std::fs::create_dir_all(cache).is_ok() && std::fs::write(&temporary, &bytes).is_ok() {
			let _ = std::fs::rename(&temporary, file);
		}
	}
	Some(bytes)
}

#[cfg(test)]
mod tests {
	use super::*;

	const HOST: &str = "https://images.example.org/";
	const URL: &str = "https://images.example.org/cards/abc-744x1039.png?w=516&fm=webp";

	fn allowed(url: &str) -> bool {
		url.starts_with(HOST) && !url.contains("..")
	}

	fn wait(fetcher: &mut Fetcher) -> Done {
		let started = std::time::Instant::now();
		loop {
			if let Some(done) = fetcher.poll() {
				return done;
			}
			assert!(started.elapsed() < Duration::from_secs(30), "no answer");
			std::thread::sleep(Duration::from_millis(5));
		}
	}

	/// An image already in the folder is read from it, and an address the game does not
	/// allow is never asked for.
	#[test]
	fn kept_images_are_read_and_other_hosts_refused() {
		let cache = std::env::temp_dir().join("axplay-fetch-test");
		let _ = std::fs::remove_dir_all(&cache);
		std::fs::create_dir_all(&cache).unwrap();
		std::fs::write(cached(&cache, "ogn-001", URL).unwrap(), b"picture").unwrap();
		let mut fetcher = Fetcher::new(cache.clone(), allowed, 1 << 20).unwrap();
		assert_eq!(fetcher.free(), AHEAD);
		fetcher.ask("ogn-001".into(), URL.into());
		assert_eq!(fetcher.free(), AHEAD - 1);
		assert_eq!(
			wait(&mut fetcher),
			("ogn-001".into(), Some(b"picture".to_vec()))
		);
		assert_eq!(fetcher.free(), AHEAD);
		for other in [
			"http://images.example.org/a.png",
			"https://example.com/a.png",
			"https://images.example.org.example.com/a.png",
			"https://images.example.org@example.com/a.png",
			"https://images.example.org/../../etc/passwd",
			"file:///etc/passwd",
			"",
		] {
			fetcher.ask("other".into(), other.into());
			assert_eq!(wait(&mut fetcher), ("other".into(), None), "{other}");
		}
		// A key that is not a plain name is not kept as a file.
		for key in ["", "..", "../up", "a/b", "a\\b", ".hidden", "a b"] {
			assert_eq!(cached(&cache, key, URL), None, "{key}");
		}
		let kept = cached(&cache, "ogn-001", URL).unwrap();
		assert_eq!(kept.parent(), Some(cache.as_path()));
		assert_ne!(cached(&cache, "ogn-001", "https://other"), Some(kept));
		let _ = std::fs::remove_dir_all(&cache);
	}
}
