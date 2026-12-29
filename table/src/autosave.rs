//! Files written in the background: the running game is saved after every change without
//! holding up a frame. Jobs queue on a writer thread, which keeps only the latest job for each
//! file when several wait (a text made by a job that was replaced is never made), and writes
//! each one whole (`platform::files::write`: a temporary
//! file swapped in). A browser's local storage is written at once (each item is whole).

use std::path::PathBuf;

/// Makes a file's text on the writer thread (`None`: nothing to write).
type Text = Box<dyn FnOnce() -> Option<String> + Send>;

/// What the writer does.
enum Job {
	Write(PathBuf, Text),
	Remove(PathBuf),
	/// Answered once every job sent before it is done (tests, leaving the app).
	#[cfg(not(target_arch = "wasm32"))]
	Flush(std::sync::mpsc::Sender<()>),
}

/// The queue to the writer.
pub struct Autosave {
	#[cfg(not(target_arch = "wasm32"))]
	jobs: Option<std::sync::mpsc::Sender<Job>>,
}

impl Default for Autosave {
	fn default() -> Autosave {
		Autosave::new()
	}
}

impl Autosave {
	pub fn new() -> Autosave {
		#[cfg(not(target_arch = "wasm32"))]
		{
			let (send, receive) = std::sync::mpsc::channel::<Job>();
			let started = std::thread::Builder::new()
				.name("autosave".into())
				.spawn(move || {
					while let Ok(first) = receive.recv() {
						// Everything waiting: the last job of each file wins, in order.
						let mut batch = vec![first];
						batch.extend(receive.try_iter());
						let mut latest: Vec<(PathBuf, Option<Text>)> = Vec::new();
						let mut flushes = Vec::new();
						for job in batch {
							let (path, text) = match job {
								Job::Write(path, text) => (path, Some(text)),
								Job::Remove(path) => (path, None),
								Job::Flush(done) => {
									flushes.push(done);
									continue;
								}
							};
							latest.retain(|(other, _)| *other != path);
							latest.push((path, text));
						}
						for (path, text) in latest {
							match text {
								Some(text) => {
									if let Some(text) = text() {
										let _ = crate::platform::files::write(&path, &text);
									}
								}
								None => {
									let _ = crate::platform::files::remove(&path);
								}
							}
						}
						for done in flushes {
							let _ = done.send(());
						}
					}
				});
			Autosave {
				jobs: started.ok().map(|_| send),
			}
		}
		#[cfg(target_arch = "wasm32")]
		{
			Autosave {}
		}
	}

	fn send(&self, job: Job) {
		#[cfg(not(target_arch = "wasm32"))]
		if let Some(jobs) = &self.jobs {
			let _ = jobs.send(job);
			return;
		}
		// No writer thread (a browser): at once.
		match job {
			Job::Write(path, text) => {
				if let Some(text) = text() {
					let _ = crate::platform::files::write(&path, &text);
				}
			}
			Job::Remove(path) => {
				let _ = crate::platform::files::remove(&path);
			}
			#[cfg(not(target_arch = "wasm32"))]
			Job::Flush(done) => {
				let _ = done.send(());
			}
		}
	}

	/// Writes what `text` makes to `path` soon, making it on the writer thread; a later job
	/// for the same file sent before it is written replaces it.
	pub fn write(&self, path: PathBuf, text: impl FnOnce() -> Option<String> + Send + 'static) {
		self.send(Job::Write(path, Box::new(text)));
	}

	pub fn remove(&self, path: PathBuf) {
		self.send(Job::Remove(path));
	}

	/// Waits until everything sent so far is written. In a browser nothing waits: each job
	/// was written as it was sent (and a timed wait there has no clock: it would end the
	/// program).
	pub fn flush(&self) {
		#[cfg(not(target_arch = "wasm32"))]
		{
			let (done, wait) = std::sync::mpsc::channel();
			self.send(Job::Flush(done));
			let _ = wait.recv_timeout(std::time::Duration::from_secs(5));
		}
	}
}
