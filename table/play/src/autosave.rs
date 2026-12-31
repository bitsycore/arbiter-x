//! Files written in the background: the running game is saved after every change without
//! holding up a frame. Jobs queue on a writer thread, which keeps only the latest job for each
//! file when several wait (a text made by a job that was replaced is never made), and writes
//! each one whole (`files::write`: a temporary
//! file swapped in). A browser's local storage is written at once (each item is whole).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use crate::files;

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

/// Why the last file that could not be written was not.
type Failure = Arc<Mutex<Option<String>>>;

/// The queue to the writer.
pub struct Autosave {
	failure: Failure,
	#[cfg(not(target_arch = "wasm32"))]
	jobs: Option<std::sync::mpsc::Sender<Job>>,
}

impl Default for Autosave {
	fn default() -> Autosave {
		Autosave::new()
	}
}

/// Makes a file's text and writes it, or says why not.
fn write(path: &Path, text: Text, failure: &Failure) {
	if let Some(text) = text()
		&& let Err(why) = files::write(path, &text)
	{
		note(failure, why);
	}
}

/// Removes a file, or says why not; one that is not there is no failure.
fn remove(path: &Path, failure: &Failure) {
	if files::exists(path)
		&& let Err(why) = files::remove(path)
	{
		note(failure, why);
	}
}

fn note(failure: &Failure, why: String) {
	*failure.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
}

impl Autosave {
	pub fn new() -> Autosave {
		let failure = Failure::default();
		#[cfg(not(target_arch = "wasm32"))]
		{
			let (send, receive) = std::sync::mpsc::channel::<Job>();
			let failed = failure.clone();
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
								Some(text) => write(&path, text, &failed),
								None => remove(&path, &failed),
							}
						}
						for done in flushes {
							let _ = done.send(());
						}
					}
				});
			Autosave {
				failure,
				jobs: started.ok().map(|_| send),
			}
		}
		#[cfg(target_arch = "wasm32")]
		{
			Autosave { failure }
		}
	}

	fn send(&self, job: Job) {
		#[cfg(not(target_arch = "wasm32"))]
		let job = match &self.jobs {
			Some(jobs) => match jobs.send(job) {
				Ok(()) => return,
				Err(back) => back.0,
			},
			None => job,
		};
		// No writer thread (a browser, one that ended): at once.
		match job {
			Job::Write(path, text) => write(&path, text, &self.failure),
			Job::Remove(path) => remove(&path, &self.failure),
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

	/// Why the last file that could not be written, or removed, was not: told once.
	pub fn failure(&self) -> Option<String> {
		let mut failure = self.failure.lock().unwrap_or_else(PoisonError::into_inner);
		failure.take()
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

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_file_that_is_not_written_is_told_once() {
		let folder = files::tests::folder("autosave-failure");
		let autosave = Autosave::new();
		// A file that is not there is as removed as it can be.
		autosave.remove(folder.join("gone.json"));
		autosave.write(folder.join("game.json"), || Some("1".into()));
		autosave.flush();
		assert_eq!(autosave.failure(), None);
		// Its folder is a file.
		autosave.write(folder.join("game.json").join("in.json"), || {
			Some("2".into())
		});
		autosave.flush();
		let said = autosave.failure().expect("a reason");
		assert!(said.contains("in.json"), "{said}");
		assert_eq!(autosave.failure(), None);
		let _ = std::fs::remove_dir_all(&folder);
	}

	/// A text whose making ends the writer's thread is lost; the ones after it are written.
	#[test]
	fn files_are_written_after_the_writer_is_gone() {
		let folder = files::tests::folder("autosave-gone");
		let autosave = Autosave::new();
		autosave.write(folder.join("bad.json"), || {
			panic!("a text that is not made")
		});
		autosave.flush();
		let path = folder.join("game.json");
		for _ in 0..50 {
			autosave.write(path.clone(), || Some("1".into()));
			autosave.flush();
			if files::read(&path).is_some() {
				break;
			}
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
		assert_eq!(files::read(&path).as_deref(), Some("1"));
		let _ = std::fs::remove_dir_all(&folder);
	}
}
