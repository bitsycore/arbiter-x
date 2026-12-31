//! What a watched game's timeline shows: a mark for each thing worth jumping to. What a mark
//! says, and what in a game is worth one, are the game's.

/// What happened there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
	Turn,
	Score,
	Fight,
	Kill,
	End,
}

/// After `at` entries of the game's journal, what happened, and whose it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
	pub at: usize,
	pub kind: MarkKind,
	/// The player's (`Some(true)`), the opponent's, or nobody's in particular.
	pub mine: Option<bool>,
	pub label: String,
}

/// The turns of `marks`, in order.
pub fn turns(marks: &[Mark]) -> impl Iterator<Item = &Mark> {
	marks.iter().filter(|mark| mark.kind == MarkKind::Turn)
}

/// The turn a game of `marks` stands in after `at` entries, counted from 1.
pub fn turn_at(marks: &[Mark], at: usize) -> usize {
	turns(marks).filter(|mark| mark.at <= at).count().max(1)
}

/// Where the turn after `at` begins, or the one before it (`forward`): the end of a game of
/// `total` entries, or its start, where there is none.
pub fn next_turn(marks: &[Mark], at: usize, forward: bool, total: usize) -> usize {
	let mut starts = turns(marks).map(|mark| mark.at);
	if forward {
		starts.find(|step| *step > at).unwrap_or(total)
	} else {
		starts.take_while(|step| *step + 1 < at).last().unwrap_or(0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn turns_are_counted_and_jumped_to() {
		let mark = |at, kind| Mark {
			at,
			kind,
			mine: None,
			label: String::new(),
		};
		let marks = [
			mark(2, MarkKind::Turn),
			mark(5, MarkKind::Fight),
			mark(8, MarkKind::Turn),
			mark(14, MarkKind::End),
		];
		assert_eq!(
			[0, 2, 7, 8, 14].map(|at| turn_at(&marks, at)),
			[1, 1, 1, 2, 2]
		);
		assert_eq!(
			[0, 2, 8].map(|at| next_turn(&marks, at, true, 14)),
			[2, 8, 14]
		);
		assert_eq!(
			[14, 8, 3, 1].map(|at| next_turn(&marks, at, false, 14)),
			[8, 2, 0, 0]
		);
	}
}
