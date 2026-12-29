//! Scoped timers for finding the engine's hot paths, compiled only with the `prof` feature
//! (a game's tool turns it on with a feature of its own and prints the report after its run).
//! `prof!("name")` at the top of a function times it until it returns: calls, the time with
//! what it called, and the time of its own code. Without the feature the macro is empty.

/// Times the rest of the enclosing block under `name` (only with the `prof` feature).
#[macro_export]
macro_rules! prof {
	($name:literal) => {
		#[cfg(feature = "prof")]
		let _prof = $crate::prof::enter($name);
	};
}

#[cfg(feature = "prof")]
mod on {
	use std::cell::RefCell;
	use std::collections::HashMap;
	use std::sync::Mutex;
	use std::time::Instant;

	/// Calls, nanoseconds with callees, nanoseconds of its own code.
	type Totals = HashMap<&'static str, (u64, u64, u64)>;

	#[derive(Default)]
	struct Local {
		totals: Totals,
		/// Open scopes: name, start, nanoseconds spent in the scopes it opened.
		stack: Vec<(&'static str, Instant, u64)>,
	}

	thread_local! {
		static LOCAL: RefCell<Local> = RefCell::new(Local::default());
	}

	static ALL: Mutex<Option<Totals>> = Mutex::new(None);

	/// An open timer; it stops when dropped.
	pub struct Scope;

	pub fn enter(name: &'static str) -> Scope {
		LOCAL.with(|local| local.borrow_mut().stack.push((name, Instant::now(), 0)));
		Scope
	}

	impl Drop for Scope {
		fn drop(&mut self) {
			LOCAL.with(|local| {
				let mut local = local.borrow_mut();
				let Some((name, start, inner)) = local.stack.pop() else {
					return;
				};
				let total = start.elapsed().as_nanos() as u64;
				if let Some(parent) = local.stack.last_mut() {
					parent.2 += total;
				}
				let entry = local.totals.entry(name).or_default();
				entry.0 += 1;
				entry.1 += total;
				entry.2 += total.saturating_sub(inner);
			});
		}
	}

	/// Adds this thread's numbers to the shared ones (call it as a worker thread ends).
	pub fn flush() {
		let totals = LOCAL.with(|local| std::mem::take(&mut local.borrow_mut().totals));
		let mut all = ALL.lock().unwrap();
		let all = all.get_or_insert_with(Totals::new);
		for (name, (calls, total, own)) in totals {
			let entry = all.entry(name).or_default();
			entry.0 += calls;
			entry.1 += total;
			entry.2 += own;
		}
	}

	/// The shared numbers as a table, the most own time first.
	pub fn report() -> String {
		flush();
		let all = ALL.lock().unwrap();
		let mut rows: Vec<_> = all.iter().flatten().collect();
		rows.sort_by_key(|(_, (_, _, own))| std::cmp::Reverse(*own));
		let mut out = format!(
			"{:<28} {:>12} {:>10} {:>10} {:>9}\n",
			"scope", "calls", "own ms", "total ms", "own ns/call"
		);
		for (name, (calls, total, own)) in rows {
			out += &format!(
				"{:<28} {:>12} {:>10.1} {:>10.1} {:>9}\n",
				name,
				calls,
				*own as f64 / 1e6,
				*total as f64 / 1e6,
				own / (*calls).max(1)
			);
		}
		out
	}
}

#[cfg(feature = "prof")]
pub use on::{Scope, enter, flush, report};
