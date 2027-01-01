//! Games with another player: what this game says over the link (`arbiter_x_relay_client`), and
//! its side of finding someone (`arbiter_x_play::meeting`): what this player brings, how the
//! host makes the game and the guest checks it, and the seat of a saved game taken.
//!
//! Both clients play the same game: only choices go over the wire, each with its place and the
//! state after it (`arbiter_x_play::lockstep`, `session/remote.rs`).

use std::sync::Arc;

use arbiter_x_kernel::{JournalEntry, PlayerId};
use arbiter_x_kernel_lantern::Choice;
use arbiter_x_play::host::entropy;
use arbiter_x_play::meeting::{self, Met, Party, Said, apart, relay};
pub use arbiter_x_play::meeting::{At, Stage};
use serde::{Deserialize, Serialize};

use crate::library::Library;
use crate::record::{GameRecord, engine};
use crate::session::{Deal, Session};

/// The server online games meet on unless the player names another: a path of its own on the
/// project's host.
pub const DEFAULT_SERVER: &str = "wss://ax.bitsycore.com/endpoints/lantern/";

/// Two clients talk only when they speak the same version.
pub const VERSION: u32 = 1;

pub type Link = relay::Link<Message>;

impl relay::Talk for Message {
	const VERSION: u32 = VERSION;
	const PORTS: [u16; 4] = [47850, 47851, 47852, 47853];
}

/// What the two clients say to each other.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "snake_case")]
pub enum Message {
	/// The guest, once connected. `made`: what it plays with ([`made`]).
	Hello {
		version: u32,
		code: String,
		made: String,
		#[serde(default)]
		name: String,
	},
	/// The host's answer: the game. `seat`: the guest's, in a game under way.
	Welcome {
		seed: u64,
		/// What the host plays with ([`made`]).
		made: String,
		#[serde(default)]
		host_name: String,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		seat: Option<u8>,
	},
	/// The host, after the guest's `Hello`: the two wait in its room.
	Lobby {
		#[serde(default)]
		room: String,
		#[serde(default)]
		host_name: String,
	},
	/// The guest, in the host's room: what it plays with now.
	Made {
		made: String,
	},
	Refused {
		reason: String,
	},
	/// A choice made, `at` journal entries in; `hash` is the state after it.
	Choice {
		at: usize,
		choice: Choice,
		hash: u64,
	},
	Concede,
	/// The sender asks to go back to the journal's entry `to`, asked `at` entries in.
	UndoAsk {
		to: usize,
		at: usize,
	},
	/// Yes: the sender's game went back to `to`, and stands at `hash`.
	UndoAnswer {
		yes: bool,
		to: usize,
		hash: u64,
	},
	Chat {
		text: String,
	},
	/// After one of the two came back: how far the sender's game is, and its state.
	Sync {
		game: u64,
		len: usize,
		hash: u64,
	},
	/// The entries a `Sync` that is behind lacks, in parts; the last one has the state after.
	History {
		from: usize,
		entries: Vec<JournalEntry<Choice>>,
		#[serde(default)]
		hash: Option<u64>,
	},
}

/// The rules and the card list this player's games are played with: the other's must be the
/// same.
pub fn made(library: &Library) -> String {
	meeting::made(&[("", &engine()), ("", &library.version)])
}

/// This game, for a meeting.
pub struct Lantern;

pub type Meeting = meeting::Meeting<Lantern>;
pub type Step = meeting::Step<Lantern>;
/// The waiting room.
pub type Lobby = meeting::Lobby<(), ()>;

/// What this side brings, as it is now.
#[derive(Clone, Copy)]
pub struct Side<'a> {
	pub library: &'a Arc<Library>,
	pub nickname: &'a str,
}

/// The game as the host sends it.
#[derive(Clone)]
pub struct Offer {
	seed: u64,
	made: String,
	/// The seat the guest takes in a game under way.
	seat: Option<u8>,
}

impl Offer {
	/// As the player at `seat` has it.
	fn deal(&self, seat: u8) -> Deal {
		Deal {
			level: 0,
			seed: self.seed,
			seat: PlayerId(seat.min(1)),
		}
	}
}

/// A game both sides agreed on.
pub struct Agreed {
	pub deal: Deal,
	pub link: Link,
	pub opponent: String,
}

impl Party for Lantern {
	type Message = Message;
	type Side<'a> = Side<'a>;
	/// There is no deck to bring: what the player plays with ([`made`]).
	type Deck = String;
	type Face = ();
	type Terms = ();
	type Saved = GameRecord;
	type Deal = Offer;
	type Agreed = Agreed;
	type Game = Session;

	fn say(said: Said<Lantern>) -> Message {
		match said {
			Said::Hello {
				version,
				code,
				deck: made,
				name,
				..
			} => Message::Hello {
				version,
				code,
				made,
				name,
			},
			Said::Welcome { deal, host_name } => Message::Welcome {
				seed: deal.seed,
				made: deal.made,
				host_name,
				seat: deal.seat,
			},
			Said::Lobby {
				room, host_name, ..
			} => Message::Lobby { room, host_name },
			Said::Deck { deck: made, .. } => Message::Made { made },
			Said::Refused { reason } => Message::Refused { reason },
			Said::Chat { text } => Message::Chat { text },
		}
	}

	fn hear(message: Message) -> Option<Said<Lantern>> {
		Some(match message {
			Message::Hello {
				version,
				code,
				made,
				name,
			} => Said::Hello {
				version,
				code,
				deck: made,
				deck_name: String::new(),
				name,
			},
			Message::Welcome {
				seed,
				made,
				host_name,
				seat,
			} => Said::Welcome {
				deal: Offer { seed, made, seat },
				host_name,
			},
			Message::Lobby { room, host_name } => Said::Lobby {
				room,
				host_name,
				deck_name: String::new(),
				face: None,
				terms: (),
			},
			Message::Made { made } => Said::Deck {
				deck: made,
				deck_name: String::new(),
			},
			Message::Refused { reason } => Said::Refused { reason },
			Message::Chat { text } => Said::Chat { text },
			_ => return None,
		})
	}

	fn nickname(side: Side) -> String {
		side.nickname.to_string()
	}

	fn chosen(_: Side) -> Option<usize> {
		None
	}

	fn terms(_: Side) {}

	fn deck(side: Side, _: usize) -> Result<(String, String), String> {
		Ok((made(side.library), String::new()))
	}

	fn face(_: &String) {}

	fn deal(side: Side, decks: [(String, String); 2]) -> Result<Offer, String> {
		let made = made(side.library);
		if let Some(why) = decks.iter().find_map(|(theirs, _)| apart(&made, theirs)) {
			return Err(why.into());
		}
		Ok(Offer {
			seed: entropy(),
			made,
			seat: None,
		})
	}

	fn check(side: Side, deal: &Offer, _: usize) -> Result<(), String> {
		apart(&made(side.library), &deal.made).map_or(Ok(()), |why| Err(why.into()))
	}

	fn agreed(_: Side, deal: Offer, met: Met<Lantern>) -> Agreed {
		Agreed {
			deal: deal.deal(u8::from(!met.host)),
			link: met.link,
			opponent: met.opponent,
		}
	}

	fn under_way(deal: &Offer) -> bool {
		deal.seat.is_some()
	}

	/// With the cards that seat has; the host is asked for every choice made so
	/// far.
	fn take_seat(
		side: Side,
		deal: Offer,
		link: Link,
		opponent: String,
	) -> Result<(Session, String), String> {
		let seat = deal.seat.unwrap_or(1);
		if let Some(why) = apart(&made(side.library), &deal.made) {
			return Err(format!("The host's game can't be played: {why}."));
		}
		if seat > 1 {
			return Err("The host's game can't be played: it has no such seat.".into());
		}
		let deal = deal.deal(seat);
		let mut session = Session::with_person(side.library.clone(), deal, link, opponent);
		session.take_seat();
		Ok((session, String::new()))
	}

	/// The game goes back on the table, waiting for the guest to catch up.
	fn seat_guest(
		side: Side,
		record: &GameRecord,
		mut link: Link,
		opponent: String,
	) -> Result<Session, String> {
		let mut session = match Session::take_up_alone(side.library.clone(), record) {
			Ok(session) => session,
			Err(error) => {
				link.send(&Message::Refused {
					reason: format!("the saved game can't be played again: {error}"),
				});
				return Err(format!("This save can't be taken up: {error}"));
			}
		};
		let seat = record.seat.min(1);
		link.send(&Message::Welcome {
			seed: record.seed,
			made: made(side.library),
			host_name: side.nickname.to_string(),
			seat: Some(1 - seat),
		});
		session.host_saved(link, opponent);
		Ok(session)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::library::tests::data;

	#[test]
	fn the_usual_server_is_a_safe_address() {
		assert_eq!(
			relay::server_address(DEFAULT_SERVER).as_deref(),
			Ok(DEFAULT_SERVER)
		);
	}

	/// A client of another build reads it: another shape is another `VERSION`.
	#[test]
	fn the_messages_are_written_as_the_version_says() {
		assert_eq!(VERSION, 1);
		let said = |message: Message| serde_json::to_string(&message).expect("text");
		let choice = Message::Choice {
			at: 3,
			choice: Choice::EndTurn,
			hash: 7,
		};
		assert_eq!(
			said(choice),
			r#"{"say":"choice","at":3,"choice":{"do":"end_turn"},"hash":7}"#
		);
		assert_eq!(said(Message::Concede), r#"{"say":"concede"}"#);
		let ask = Message::UndoAsk { to: 1, at: 2 };
		assert_eq!(said(ask), r#"{"say":"undo_ask","to":1,"at":2}"#);
	}

	/// Every message as it is written: read from its text and written again, it is the same.
	#[test]
	fn every_message_is_written_as_it_is_read() {
		let texts = [
			r#"{"say":"hello","version":1,"code":"AB","made":"m","name":"Bo"}"#,
			r#"{"say":"welcome","seed":9,"made":"m","host_name":"Ann","seat":1}"#,
			r#"{"say":"welcome","seed":9,"made":"m","host_name":""}"#,
			r#"{"say":"lobby","room":"R","host_name":"Ann"}"#,
			r#"{"say":"made","made":"m"}"#,
			r#"{"say":"refused","reason":"no"}"#,
			r#"{"say":"choice","at":3,"choice":{"do":"end_turn"},"hash":7}"#,
			r#"{"say":"concede"}"#,
			r#"{"say":"undo_ask","to":1,"at":2}"#,
			r#"{"say":"undo_answer","yes":true,"to":1,"hash":5}"#,
			r#"{"say":"chat","text":"hi"}"#,
			r#"{"say":"sync","game":9,"len":2,"hash":5}"#,
			r#"{"say":"history","from":0,"entries":[{"input":"choice","player":"P1","choice":{"do":"end_turn"}},{"input":"concede","player":"P2"}],"hash":null}"#,
			r#"{"say":"history","from":2,"entries":[],"hash":5}"#,
		];
		for text in texts {
			let message: Message = serde_json::from_str(text).expect(text);
			assert_eq!(serde_json::to_string(&message).expect("text"), text);
		}
	}

	#[test]
	fn a_game_is_dealt_and_checked() {
		let library = Arc::new(data());
		let side = Side {
			library: &library,
			nickname: "Ann",
		};
		let decks = || [0, 1].map(|place| Lantern::deck(side, place).expect("what is played with"));
		let offer = Lantern::deal(side, decks()).expect("a game");
		assert_eq!(Lantern::check(side, &offer, 0), Ok(()));
		let (host, guest) = (offer.deal(0), offer.deal(1));
		assert_eq!((host.seed, host.seat), (guest.seed, PlayerId(0)));
		assert_eq!(guest.seat, PlayerId(1));
		let other = Offer {
			made: "other cards".into(),
			..offer
		};
		let refused = Lantern::check(side, &other, 0).unwrap_err();
		assert!(refused.contains("same version"), "{refused}");
		let mut strange = decks();
		strange[1].0 = "other cards".into();
		assert!(Lantern::deal(side, strange).is_err());
	}
}
