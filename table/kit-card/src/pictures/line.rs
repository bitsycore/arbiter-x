//! The threads that decode, and the line of pictures they take from.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use skia_safe::Image;

use super::decode::decoded;
use super::{File, Other};

/// How many pictures asked by drawings wait at once: a list scrolled fast does not leave a long
/// line of cards no longer shown (the ones asked first are dropped).
pub(super) const AHEAD: usize = 24;

/// How many threads decode at most (one fewer than the processor has, at least one).
const THREADS: usize = 4;

pub(super) struct Job {
	pub(super) generation: u64,
	pub(super) key: String,
	pub(super) file: File,
	pub(super) sideways: bool,
	pub(super) eighths: u8,
	/// Asked for cards that stay wanted: never dropped.
	pub(super) stays: bool,
}

/// A job's answer: no image when its file cannot be read.
pub(super) struct Done {
	pub(super) generation: u64,
	pub(super) key: String,
	pub(super) eighths: u8,
	pub(super) image: Option<Image>,
}

/// The jobs the threads take from, the first one next.
#[derive(Default)]
pub(super) struct Line {
	pub(super) jobs: VecDeque<Job>,
	/// The pictures are gone: the threads end.
	closed: bool,
}

impl Line {
	/// Puts `job` at `place` from the front (what is drawn now goes before what was drawn
	/// earlier), or at the end. Returns the keys of the jobs dropped to make room: the last in
	/// line among those that do not stay, past `AHEAD` of them.
	pub(super) fn put(&mut self, job: Job, place: Option<usize>) -> Vec<String> {
		match place {
			Some(place) => self.jobs.insert(place.min(self.jobs.len()), job),
			None => self.jobs.push_back(job),
		}
		let mut dropped = Vec::new();
		while self.jobs.iter().filter(|job| !job.stays).count() > AHEAD {
			let Some(last) = self.jobs.iter().rposition(|job| !job.stays) else {
				break;
			};
			dropped.extend(self.jobs.remove(last).map(|job| job.key));
		}
		dropped
	}
}

type Shared = (Mutex<Line>, Condvar);

pub(super) struct Workers {
	line: Arc<Shared>,
	pub(super) done: Receiver<Done>,
}

impl Workers {
	/// Starts the threads: none when the system gives none.
	pub(super) fn start(other: Option<Other>) -> Option<Workers> {
		let line = Arc::new(Shared::default());
		let (outbox, done) = channel();
		let threads = std::thread::available_parallelism()
			.map_or(2, |count| count.get().saturating_sub(1))
			.clamp(1, THREADS);
		let mut started = 0;
		for number in 0..threads {
			let (line, outbox) = (line.clone(), outbox.clone());
			let thread = std::thread::Builder::new().name(format!("card-pictures-{number}"));
			let work = move || decode_all(&line, &outbox, other);
			started += usize::from(thread.spawn(work).is_ok());
		}
		(started > 0).then_some(Workers { line, done })
	}

	/// Puts `job` in the line (`Line::put`) and wakes a thread. Gives its file back when they
	/// are gone.
	pub(super) fn send(&self, job: Job, place: Option<usize>) -> Result<Vec<String>, File> {
		let (line, wake) = &*self.line;
		let Ok(mut line) = line.lock() else {
			return Err(job.file);
		};
		let dropped = line.put(job, place);
		wake.notify_one();
		Ok(dropped)
	}

	/// Drops every job that no thread has taken.
	pub(super) fn clear(&self) {
		if let Ok(mut line) = self.line.0.lock() {
			line.jobs.clear();
		}
	}
}

impl Drop for Workers {
	fn drop(&mut self) {
		let (line, wake) = &*self.line;
		if let Ok(mut line) = line.lock() {
			line.closed = true;
		}
		wake.notify_all();
	}
}

fn decode_all(line: &Shared, outbox: &Sender<Done>, other: Option<Other>) {
	while let Some(job) = next(line) {
		let bytes = job.file.read();
		let image = bytes.and_then(|bytes| decoded(&bytes, job.sideways, job.eighths, other));
		let done = Done {
			generation: job.generation,
			key: job.key,
			eighths: job.eighths,
			image,
		};
		if outbox.send(done).is_err() {
			break;
		}
	}
}

/// The next job, waited for; none once the pictures are gone.
fn next((line, wake): &Shared) -> Option<Job> {
	let mut line = line.lock().ok()?;
	loop {
		if line.closed {
			return None;
		}
		if let Some(job) = line.jobs.pop_front() {
			return Some(job);
		}
		line = wake.wait(line).ok()?;
	}
}
