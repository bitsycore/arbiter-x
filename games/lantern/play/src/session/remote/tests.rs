use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use arbiter_x_play::meeting::relay::{Host, Join, Limits, Room, test_server_with};
use arbiter_x_play::meeting::{At, Stage, Step};

use super::*;
use crate::library::tests::data;
use crate::online::{Agreed, Meeting, Side};
use crate::session::tests::played;

const IDS: [&str; 2] = [
	"000102030405060708090a0b0c0d0e0f",
	"f0e0d0c0b0a090807060504030201000",
];
const PATIENCE: Duration = Duration::from_secs(60);

/// A server for players who answer as fast as the machine goes.
fn server() -> String {
	test_server_with(Limits {
		frames_per_second: 100_000,
		..Limits::default()
	})
}

/// Asks again and again until something comes.
fn until<T>(mut ask: impl FnMut() -> Option<T>) -> T {
	let started = Instant::now();
	loop {
		if let Some(found) = ask() {
			return found;
		}
		assert!(started.elapsed() < PATIENCE, "it never came");
		std::thread::sleep(Duration::from_millis(1));
	}
}

fn links(address: &str) -> [Link; 2] {
	let mut host = Host::online(address, IDS[0], &Room::default()).expect("a host");
	until(|| {
		assert!(host.poll().is_none());
		(!host.code.is_empty()).then_some(())
	});
	let mut join = Join::online(address, &host.code, IDS[1], "").expect("a guest");
	let (mut hosted, mut joined) = (None, None);
	until(|| {
		hosted = hosted.take().or_else(|| host.poll());
		joined = joined.take().or_else(|| join.poll());
		(hosted.is_some() && joined.is_some()).then_some(())
	});
	[hosted, joined].map(|link| link.expect("met").expect("a link"))
}

/// The game of the player at `seat`.
fn seated(library: &Arc<Library>, seat: u8, link: Link) -> Session {
	let deal = Deal {
		level: 0,
		seed: 4,
		seat: PlayerId(seat),
	};
	let name = ["Bo", "Ann"][usize::from(seat)];
	Session::with_person(library.clone(), deal, link, name.into())
}

/// Both players of a game under way, in one thread.
fn pair() -> [Session; 2] {
	let library = Arc::new(data());
	let [host, guest] = links(&server());
	[seated(&library, 0, host), seated(&library, 1, guest)]
}

/// Answers by habit until `steps` answers are in both games.
fn play(pair: &mut [Session; 2], steps: usize) {
	until(|| {
		for session in pair.iter_mut() {
			while session.hears() != Heard::Nothing {}
			assert_eq!(session.held_up(), None);
			if session.answers() < steps && session.my_turn_to_answer() {
				let choice = session.habit().expect("an answer");
				session.answer(choice).expect("given");
			}
		}
		(pair.iter().all(|session| session.answers() == steps)).then_some(())
	});
	assert_eq!(pair[0].state_hash(), pair[1].state_hash());
}

/// Listens until `said` is true of that player's game.
fn listen(session: &mut Session, said: impl Fn(&Session) -> bool) {
	until(|| {
		session.hears();
		said(session).then_some(())
	});
}

/// Each sees the other's side as theirs, under their name, and only their own hand.
#[test]
fn both_play_the_same_game_from_their_side() {
	let mut pair = pair();
	play(&mut pair, 60);
	for (seat, session) in pair.iter().enumerate() {
		assert_eq!(usize::from(session.me().0), seat);
		let theirs = &session.state().seat(session.them()).hand;
		assert!(!theirs.is_empty());
		let known = |held: &arbiter_x_kernel_lantern::Held| words::known(session, held.id);
		assert!(theirs.iter().all(|held| known(held).is_none()));
		let said: Vec<&str> = session.log().map(|line| line.said.text.as_str()).collect();
		let name = ["Bo", "Ann"][seat];
		assert!(said.iter().any(|line| line.contains(name)), "{said:?}");
		assert!(said.iter().any(|line| line.contains("You")));
		assert!(!said.iter().any(|line| line.contains("The bot")));
		assert!(session.steps().iter().any(|step| step.mine));
		assert!(session.steps().iter().any(|step| !step.mine));
		assert!(!session.can_redo());
	}
	pair[0].say("good luck");
	listen(&mut pair[1], |session| {
		session.chat().is_some_and(|chat| chat.unread == 1)
	});
}

/// An undo is asked of the other player: refused, nothing moves; agreed, both go back.
#[test]
fn an_undo_is_asked_of_the_other_player() {
	let mut pair = pair();
	play(&mut pair, 40);
	let at = pair[0].last_choice().expect("a choice");
	assert!(!pair[0].undo(), "not without them");
	for yes in [false, true] {
		assert!(pair[0].ask_undo(at));
		assert!(!pair[0].ask_undo(at), "asked once");
		assert!(!pair[0].my_turn_to_answer() && pair[0].held_up().is_some());
		listen(&mut pair[1], |session| session.undo_asked() == Some(at));
		assert_eq!(pair[1].answer_undo(yes), yes);
		listen(&mut pair[0], |session| session.held_up().is_none());
		let len = if yes { at } else { 40 };
		assert!(pair.iter().all(|session| session.answers() == len));
		assert_eq!(pair[0].news().is_some(), !yes);
	}
	assert_eq!(pair[0].state_hash(), pair[1].state_hash());
	assert!(!pair[0].can_redo());
	play(&mut pair, 60);
}

/// A player who answers instead refuses the undo they were asked.
#[test]
fn an_answer_refuses_the_undo_asked() {
	let mut pair = pair();
	play(&mut pair, 40);
	let turn = usize::from(!pair[0].my_turn_to_answer());
	let at = pair[1 - turn].last_choice().expect("a choice");
	assert!(pair[1 - turn].ask_undo(at));
	listen(&mut pair[turn], |session| session.undo_asked().is_some());
	let choice = pair[turn].habit().expect("an answer");
	pair[turn].answer(choice).expect("given");
	listen(&mut pair[1 - turn], |session| session.answers() == 41);
	assert_eq!(pair[1 - turn].held_up(), None);
	play(&mut pair, 50);
}

#[test]
fn who_leaves_or_concedes_loses() {
	let won = |session: &Session| session.state().over == Some(session.me());
	let mut both = pair();
	play(&mut both, 20);
	both[1].concede().expect("given up");
	listen(&mut both[0], Session::over);
	assert!(won(&both[0]) && !won(&both[1]));
	assert_eq!(both[0].news(), None);

	let [mut host, guest] = pair();
	drop(guest);
	listen(&mut host, Session::over);
	assert!(won(&host) && !host.linked());
	assert!(host.news().expect("told").contains("Ann") || host.person.is_some());
}

/// A choice that is not one of the other player's stops the game, which nobody wins.
#[test]
fn a_strange_choice_stops_the_game() {
	let mut pair = pair();
	play(&mut pair, 20);
	let [host, guest] = &mut pair;
	let at = guest.answers();
	let strange = Message::Choice {
		at,
		choice: Choice::Play {
			card: arbiter_x_kernel::ObjectId(9_999),
			target: None,
		},
		hash: 1,
	};
	let link = guest.remote.as_mut().and_then(Peer::link);
	link.expect("linked").send(&strange);
	listen(host, |session| !session.linked());
	assert!(!host.over() && !host.my_turn_to_answer());
	assert!(host.held_up().expect("said").contains("no longer the same"));
	assert_eq!(host.answers(), at);
	listen(guest, |session| !session.linked());
	assert!(!guest.over() && guest.held_up().is_some());
}

/// The other one's word for this player's own choices is not taken, nor a catch-up nobody
/// asked for.
#[test]
fn only_a_seat_taken_is_told_its_own_choices() {
	let mut pair = pair();
	play(&mut pair, 20);
	let history = |from, entries| Message::History {
		from,
		entries,
		hash: None,
	};
	let entries = pair[0].journal().to_vec();
	let stopped = |[mut host, mut guest]: [Session; 2], back: bool, message, why| {
		let link = guest.remote.as_mut().and_then(Peer::link).expect("linked");
		let at = host.answers();
		if back {
			link.send_raw(r#"{"resume":0,"e":5}"#);
			listen(&mut host, |host| host.held_up().is_some());
			// Theirs says where it is too; what is said next is on the same line.
			until(|| link.poll());
		}
		link.send(&message);
		listen(&mut host, |host| !host.linked());
		let said = host.held_up().expect("said");
		assert!(said.contains(why), "{said}");
		assert!(host.answers() == at && !host.over());
	};
	stopped(pair, false, history(20, entries[..1].to_vec()), "not asked");
	stopped(self::pair(), true, history(0, entries), "yours");
}

/// The end of a game two threads play.
struct End {
	ready: AtomicUsize,
	over: Barrier,
}

/// Plays a seat to `until` answers, its connection cut every so often and its program closed
/// once and opened again from its save. Its state then, and how it says it went.
fn plays(library: Arc<Library>, seat: u8, link: Link, until: usize, end: &End) -> (usize, u64) {
	let mut session = seated(&library, seat, link);
	let (mut given, mut closes) = (0, true);
	let started = Instant::now();
	let mut done: Option<Instant> = None;
	let mut ready = false;
	while end.ready.load(Ordering::SeqCst) < 2 {
		assert!(
			started.elapsed() < PATIENCE,
			"stuck: {:?}",
			session.held_up()
		);
		if !ready && done.is_some_and(|done| done.elapsed() > Duration::from_millis(800)) {
			ready = true;
			end.ready.fetch_add(1, Ordering::SeqCst);
		}
		let heard = session.hears();
		if session.answers() >= until || session.over() {
			done.get_or_insert_with(Instant::now);
			std::thread::sleep(Duration::from_millis(1));
		} else if session.my_turn_to_answer() {
			if closes && given > 12 + usize::from(seat) * 9 {
				closes = false;
				let record = GameRecord::of(&session);
				assert!(record.online.is_some());
				session.park();
				drop(session);
				let id = || Ok(IDS[usize::from(seat)].to_string());
				session = Session::take_up(library.clone(), &record, id).expect("taken up");
				assert!(!session.my_turn_to_answer(), "not before both agree");
				continue;
			}
			let choice = session.habit().expect("an answer");
			session.answer(choice).expect("given");
			given += 1;
			if given % 17 == 0 {
				let link = session.remote.as_mut().and_then(Peer::link);
				link.expect("linked").cut();
			}
		} else if heard == Heard::Nothing {
			std::thread::sleep(Duration::from_millis(1));
		}
	}
	let ended = (session.answers(), session.state_hash());
	end.over.wait();
	ended
}

#[test]
fn cut_connections_and_closed_programs_come_back() {
	let library = Arc::new(data());
	let [host, guest] = links(&server());
	let end = End {
		ready: AtomicUsize::new(0),
		over: Barrier::new(2),
	};
	let (one, two) = std::thread::scope(|scope| {
		let (theirs, end) = (library.clone(), &end);
		let guest = scope.spawn(move || plays(theirs, 1, guest, 150, end));
		let host = plays(library, 0, host, 150, end);
		(host, guest.join().expect("the guest's"))
	});
	assert_eq!(one, two);
	assert!(one.0 >= 60, "{} answers", one.0);
}

/// A saved game against the bot is opened to a person, who gets its choices so far and plays
/// on in the bot's seat; so is one nobody has played yet.
#[test]
fn a_person_takes_the_bots_seat() {
	for played in [played(9), played(0)] {
		let library = played.library.clone();
		let record = GameRecord::of(&played);
		let side = |nickname| Side {
			library: &library,
			nickname,
		};
		let server = server();
		let at = |place: usize| At::Online {
			address: &server,
			id: IDS[place],
		};
		let mut host = Meeting::invite(at(0), record.clone()).expect("open");
		let code = until(|| {
			host.tick(side("Ann"));
			match host.stage() {
				Stage::Hosting(code) if !code.is_empty() => Some(code.clone()),
				_ => None,
			}
		});
		let mut guest = Meeting::join(at(1), 0, code, "").expect("looking");
		let (mut hosts, mut guests) = (None, None);
		until(|| {
			if hosts.is_none()
				&& let Step::Seated(session) = host.tick(side("Ann"))
			{
				hosts = Some(*session);
			}
			if guests.is_none()
				&& let Step::TakesSeat { session, .. } = guest.tick(side("Bo"))
			{
				guests = Some(*session);
			}
			(hosts.is_some() && guests.is_some()).then_some(())
		});
		let mut pair = [hosts, guests].map(|session| session.expect("seated"));
		until(|| {
			for session in &mut pair {
				session.hears();
			}
			(pair.iter().all(|session| session.held_up().is_none())).then_some(())
		});
		assert_eq!(pair[1].me(), PlayerId(1));
		assert_eq!(pair[1].person.as_deref(), Some("Ann"));
		assert_eq!(pair[1].answers(), record.journal.len());
		assert_eq!(pair[1].state_hash(), record.state_hash);
		play(&mut pair, record.journal.len() + 30);
		let kept = GameRecord::of(&pair[1]);
		assert_eq!((kept.seat, kept.person.as_deref()), (1, Some("Ann")));
		// Out of reach, it goes on with a bot in the other seat.
		let alone = GameRecord {
			online: None,
			..kept
		};
		let id = || Err("not asked".into());
		let mut again = Session::take_up(library.clone(), &alone, id).expect("a game");
		assert_eq!(again.state_hash(), pair[1].state_hash());
		assert!(again.person.is_none() && !again.remote());
		while again.my_turn_to_answer() {
			let choice = again.habit().expect("an answer");
			again.answer(choice).expect("given");
		}
		assert!(again.bot_answers(true, true).is_some());
	}
}

/// The room of two players, up to the same game.
#[test]
fn two_meet_in_a_room() {
	let library = Arc::new(data());
	let server = server();
	let side = |nickname| Side {
		library: &library,
		nickname,
	};
	let at = |place: usize| At::Online {
		address: &server,
		id: IDS[place],
	};
	let mut host = Meeting::room(at(0), 0, Room::default()).expect("a room");
	let code = until(|| {
		host.tick(side("Ann"));
		match host.stage() {
			Stage::Hosting(code) if !code.is_empty() => Some(code.clone()),
			_ => None,
		}
	});
	let mut guest = Meeting::join(at(1), 0, code, "").expect("looking");
	until(|| {
		host.tick(side("Ann"));
		assert!(!matches!(guest.tick(side("Bo")), Step::Failed(_)));
		let other = host.lobby().and_then(|lobby| lobby.other.as_ref());
		other.is_some_and(|other| other.name == "Bo").then_some(())
	});
	let Step::Agreed(mine) = host.start(side("Ann")) else {
		panic!("no game");
	};
	let theirs = until(|| match guest.tick(side("Bo")) {
		Step::Agreed(agreed) => Some(agreed),
		Step::Failed(why) => panic!("{why}"),
		_ => None,
	});
	assert_eq!(
		(mine.opponent.as_str(), theirs.opponent.as_str()),
		("Bo", "Ann")
	);
	assert_eq!(mine.deal.seed, theirs.deal.seed);
	assert_ne!(mine.deal.seat, theirs.deal.seat);
	let mut pair = [mine, theirs].map(|agreed| {
		let Agreed {
			deal,
			link,
			opponent,
			..
		} = *agreed;
		Session::with_person(library.clone(), deal, link, opponent)
	});
	play(&mut pair, 20);
}
