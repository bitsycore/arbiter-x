//! Finding the other player of a game, on the local network or through the common server, up
//! to the game both agree on: the host waits with its code, the guest looks for it and sends
//! its deck, the host answers with the game, which the guest checks. In a room both wait and
//! talk until the host starts. A saved game can be opened to a person, who takes its other
//! seat.
//!
//! A game says what its decks, its terms and its messages are (`Party`). A client makes a
//! `Meeting`, calls `tick` with what this side brings while its player waits, shows `stage` and
//! `lobby`, and does what the `Step` says. Dropping it leaves.

use std::path::Path;

pub use arbiter_x_relay_client as relay;
use arbiter_x_relay_client::{Host, Join, Link, Room, Talk, WRONG_PASS, room_name};

use crate::chat::Chat;
use crate::host::entropy;
use crate::words::plain;

/// The longest nickname, and the longest name of the other player's deck that is shown.
pub const NAME_MAX: usize = 20;
pub const DECK_NAME_MAX: usize = 60;

/// A nickname as shown: trimmed and cut, "Opponent" when there is none.
pub fn shown_name(name: &str) -> String {
	let name = plain(name.trim(), NAME_MAX);
	if name.trim().is_empty() {
		"Opponent".into()
	} else {
		name
	}
}

/// A deck's name as the other player gave it: its letters only, cut to a label's length.
pub fn deck_name(text: &str) -> String {
	plain(text, DECK_NAME_MAX)
}

/// This player's id for online games (`relay::player_id`), kept in their folder, one for
/// every game: made once, and the same from then on.
pub fn player_id(user_dir: &Path) -> Result<String, String> {
	let path = user_dir.join("player.id");
	let kept = crate::files::read(&path);
	let (id, new) = relay::player_id(kept.as_deref())?;
	if new {
		// An id that is not kept would be another one next time: none is better.
		crate::files::write(&path, &id)
			.map_err(|error| format!("your player id can't be kept: {error}"))?;
	}
	Ok(id)
}

// ==================
// MARK: What a game gives
// ==================

/// A game two people can meet for.
pub trait Party: Sized + 'static {
	/// What its two clients say to each other. What is said here is said in the game's own
	/// words (`say`, `hear`).
	type Message: Talk;
	/// What this side brings, as it is now: its decks, its player's name, what is chosen.
	type Side<'a>: Copy;
	type Deck: Clone;
	/// What a room shows of a deck, beside its name.
	type Face: Clone + PartialEq;
	/// What the host sets for the game.
	type Terms: Clone + PartialEq + Default;
	/// A saved game opened to a person.
	type Saved;
	/// The game as the host sends it.
	type Deal: Clone;
	/// A game both sides agreed on.
	type Agreed;
	/// A game under way.
	type Game;

	fn say(said: Said<Self>) -> Self::Message;
	/// None for a message of the game itself.
	fn hear(message: Self::Message) -> Option<Said<Self>>;

	fn nickname(side: Self::Side<'_>) -> String;
	/// The deck now chosen, by its place among this side's: in a room it can still change.
	fn chosen(side: Self::Side<'_>) -> Option<usize>;
	fn terms(side: Self::Side<'_>) -> Self::Terms;
	/// The deck at `place` and its name, or why it can't be played.
	fn deck(side: Self::Side<'_>, place: usize) -> Result<(Self::Deck, String), String>;
	fn face(deck: &Self::Deck) -> Self::Face;

	/// The host's game: its deck, then the guest's, each with its name. An error when it can't
	/// start.
	fn deal(side: Self::Side<'_>, decks: [(Self::Deck, String); 2]) -> Result<Self::Deal, String>;
	/// Whether the game the host sent is one to play with this side's deck at `place`: nothing
	/// changed, nothing rigged, a game that starts.
	fn check(side: Self::Side<'_>, deal: &Self::Deal, place: usize) -> Result<(), String>;
	fn agreed(side: Self::Side<'_>, deal: Self::Deal, met: Met<Self>) -> Self::Agreed;

	/// Whether the host's game is one under way, whose other seat this player takes.
	fn under_way(deal: &Self::Deal) -> bool;
	/// Takes that seat: the game, and the name of the deck played. An error is a sentence.
	fn take_seat(
		side: Self::Side<'_>,
		deal: Self::Deal,
		link: Link<Self::Message>,
		opponent: String,
	) -> Result<(Self::Game, String), String>;
	/// The guest called `opponent` takes the other seat of `saved`: it is sent the game, which
	/// goes back on the table. An error is a sentence, and the guest was told its own.
	fn seat_guest(
		side: Self::Side<'_>,
		saved: &Self::Saved,
		link: Link<Self::Message>,
		opponent: String,
	) -> Result<Self::Game, String>;
}

/// What is said before a game.
pub enum Said<G: Party> {
	/// The guest, once connected: its deck.
	Hello {
		version: u32,
		code: String,
		deck: G::Deck,
		deck_name: String,
		name: String,
	},
	/// The host's answer: the game.
	Welcome {
		deal: G::Deal,
		host_name: String,
	},
	/// The host, after the guest's hello: the two wait in the host's room until it starts the
	/// game. Said again when the host changes its deck or the terms.
	Lobby {
		room: String,
		host_name: String,
		deck_name: String,
		face: Option<G::Face>,
		terms: G::Terms,
	},
	/// The guest, in the host's room: the deck it changed to.
	Deck {
		deck: G::Deck,
		deck_name: String,
	},
	/// The host turns the guest away.
	Refused {
		reason: String,
	},
	Chat {
		text: String,
	},
}

/// The other player of an agreed game.
pub struct Met<G: Party> {
	pub link: Link<G::Message>,
	pub opponent: String,
	/// This side hosts.
	pub host: bool,
	/// The deck this side plays, when it is not the one last chosen: the host started before
	/// it heard of the change.
	pub deck: Option<usize>,
}

/// Where to meet.
#[derive(Debug, Clone, Copy)]
pub enum At<'a> {
	Lan,
	/// The common server at `address` (`relay::server_address`), as the player `id`
	/// (`player_id`).
	Online {
		address: &'a str,
		id: &'a str,
	},
}

// ==================
// MARK: What it shows
// ==================

/// Where the meeting stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Stage {
	#[default]
	Idle,
	/// Hosting: the code to give (online, empty until the server gave it).
	Hosting(String),
	/// Looking for this code.
	Joining(String),
	/// Connected, the game being set up.
	Meeting,
}

/// The waiting room of an online game: who is there, and what was said. The host sees it
/// from the moment the room opens; a guest once the host said it is in one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lobby<T, F> {
	/// This player opened the room (and starts the game).
	pub host: bool,
	/// The room's name (may be empty) and its code (empty until the server gave it).
	pub room: String,
	pub code: String,
	/// The other player, once there.
	pub other: Option<Other<F>>,
	/// A guest's: what the host set (the host's is its own to know).
	pub terms: T,
	pub chat: Chat,
}

/// The other player of a waiting room: their name, and their deck as the room shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Other<F> {
	pub name: String,
	pub deck: String,
	pub face: Option<F>,
}

/// What a tick brought. All but the first four end the meeting.
pub enum Step<G: Party> {
	/// Nothing new.
	Waits,
	/// What is shown changed (`Meeting::stage`, `Meeting::lobby`).
	Changed,
	/// A guest was turned away or left, and why (the lobby's lines say it too): the host
	/// waits for the next one.
	TurnedAway(String),
	/// The deck changed to can't be played: the one before, `deck`, is kept.
	DeckKept { deck: usize, why: String },
	/// The room asks for a password; `wrong`: the one given was not it.
	AsksPass { code: String, wrong: bool },
	/// A game is agreed.
	Agreed(Box<G::Agreed>),
	/// This player takes the seat of the deck `playing` in a game under way.
	TakesSeat {
		session: Box<G::Game>,
		playing: String,
	},
	/// A guest took the other seat of the saved game, back on the table.
	Seated(Box<G::Game>),
	/// There is no game: why, in words.
	Failed(String),
}

// ==================
// MARK: The meeting
// ==================

/// A game with another player being set up.
pub struct Meeting<G: Party> {
	state: State<G>,
	/// The deck brought, by its place among this side's.
	deck: usize,
	stage: Stage,
	lobby: Option<Lobby<G::Terms, G::Face>>,
}

/// The host's side: where guests come, and for what.
struct Hosting<G: Party> {
	/// It stays open: a guest turned away (another version, an unreadable or unplayable
	/// deck, gone) leaves it waiting for the next.
	host: Host<G::Message>,
	/// A saved game whose other seat the guest takes.
	saved: Option<Box<G::Saved>>,
	/// A room online: the two wait in it until the host starts.
	room: Option<Room>,
}

/// What a guest said of itself when it came.
struct Guest<G: Party> {
	deck: G::Deck,
	deck_name: String,
	name: String,
}

enum State<G: Party> {
	Hosting(Hosting<G>),
	/// The guest connected; its deck is awaited.
	Greeting {
		hosting: Hosting<G>,
		link: Link<G::Message>,
	},
	/// The host's waiting room, its guest in it: the game starts when the host says.
	Lobby {
		hosting: Hosting<G>,
		link: Link<G::Message>,
		guest: Box<Guest<G>>,
		/// What the guest was last told of this side.
		told: (usize, G::Terms),
	},
	/// Looking for a host; `pass`: a password was given.
	Joining {
		join: Join<G::Message>,
		pass: bool,
	},
	/// Connected to the host; the game is awaited. `before`: the deck said before the one
	/// changed to in the host's room (the host may start before it hears of the change).
	Waiting {
		link: Link<G::Message>,
		before: Option<usize>,
	},
	Over,
}

fn refused<G: Party>(link: &mut Link<G::Message>, reason: String) {
	link.send(&G::say(Said::Refused { reason }));
}

/// What the host tells its guest of the room: its name, who hosts, the host's deck as the room
/// shows it, what it set.
fn lobby_said<G: Party>(side: G::Side<'_>, room: &Room, deck: usize) -> G::Message {
	let (deck_name, face) = match G::deck(side, deck) {
		Ok((deck, name)) => (name, Some(G::face(&deck))),
		Err(_) => (String::new(), None),
	};
	G::say(Said::Lobby {
		room: room.name.clone(),
		host_name: G::nickname(side),
		deck_name,
		face,
		terms: G::terms(side),
	})
}

impl<G: Party> Meeting<G> {
	/// Waits for a guest, with the deck `deck`.
	pub fn host(at: At, deck: usize) -> Result<Meeting<G>, String> {
		Meeting::open(at, deck, None, None)
	}

	/// Opens a saved game to a person: who joins takes its other seat (a bot's, or a
	/// person's who left).
	pub fn invite(at: At, saved: G::Saved) -> Result<Meeting<G>, String> {
		Meeting::open(at, 0, Some(Box::new(saved)), None)
	}

	/// Opens `room` with the deck `deck`: this player waits in it, and starts the game
	/// (`start`) once someone came in.
	pub fn room(at: At, deck: usize, room: Room) -> Result<Meeting<G>, String> {
		let lobby = Lobby {
			host: true,
			room: room.name.clone(),
			code: String::new(),
			other: None,
			terms: G::Terms::default(),
			chat: Chat::default(),
		};
		let mut meeting = Meeting::open(at, deck, None, Some(room))?;
		meeting.lobby = Some(lobby);
		Ok(meeting)
	}

	fn open(
		at: At,
		deck: usize,
		saved: Option<Box<G::Saved>>,
		room: Option<Room>,
	) -> Result<Meeting<G>, String> {
		let host = match at {
			At::Lan => Host::open(entropy()),
			At::Online { address, id } => {
				Host::online(address, id, room.as_ref().unwrap_or(&Room::default()))
			}
		}?;
		Ok(Meeting {
			stage: Stage::Hosting(host.code.clone()),
			state: State::Hosting(Hosting { host, saved, room }),
			deck,
			lobby: None,
		})
	}

	/// Looks for the host of `code`, with the deck `deck`, giving `pass` (empty: none).
	pub fn join(at: At, deck: usize, code: String, pass: &str) -> Result<Meeting<G>, String> {
		let join = match at {
			At::Lan => Join::start(&code),
			At::Online { address, id } => Join::online(address, &code, id, pass),
		}?;
		Ok(Meeting {
			state: State::Joining {
				join,
				pass: !pass.is_empty(),
			},
			deck,
			stage: Stage::Joining(code),
			lobby: None,
		})
	}

	pub fn stage(&self) -> &Stage {
		&self.stage
	}

	/// The waiting room this player is in.
	pub fn lobby(&self) -> Option<&Lobby<G::Terms, G::Face>> {
		self.lobby.as_ref()
	}

	/// Says `text` in the waiting room.
	pub fn say(&mut self, text: &str) {
		if let (State::Lobby { link, .. } | State::Waiting { link, .. }, Some(lobby)) =
			(&mut self.state, &mut self.lobby)
			&& let Some(text) = lobby.chat.say(text)
		{
			link.send(&G::say(Said::Chat { text }));
		}
	}

	/// The host starts the game with the guest in its room.
	pub fn start(&mut self, side: G::Side<'_>) -> Step<G> {
		match std::mem::replace(&mut self.state, State::Over) {
			State::Lobby {
				hosting,
				link,
				guest,
				..
			} => self.start_with(side, hosting, link, *guest),
			other => {
				self.state = other;
				Step::Waits
			}
		}
	}

	/// Moves the meeting on.
	pub fn tick(&mut self, side: G::Side<'_>) -> Step<G> {
		match std::mem::replace(&mut self.state, State::Over) {
			State::Hosting(hosting) => self.hosting(side, hosting),
			State::Greeting { hosting, link } => self.greeting(side, hosting, link),
			State::Lobby {
				hosting,
				link,
				guest,
				told,
			} => self.in_lobby(side, hosting, link, guest, told),
			State::Joining { join, pass } => self.joining(side, join, pass),
			State::Waiting { link, before } => self.waiting(side, link, before),
			State::Over => Step::Waits,
		}
	}

	/// In a room, the deck is the one now chosen.
	fn choose(&mut self, side: G::Side<'_>) {
		if let (Some(_), Some(chosen)) = (&self.lobby, G::chosen(side)) {
			self.deck = chosen;
		}
	}

	// ==================
	// MARK: The host's side
	// ==================

	fn hosting(&mut self, side: G::Side<'_>, mut hosting: Hosting<G>) -> Step<G> {
		self.choose(side);
		match hosting.host.poll() {
			Some(Ok(link)) => {
				self.stage = Stage::Meeting;
				self.state = State::Greeting { hosting, link };
				Step::Changed
			}
			Some(Err(error)) => Step::Failed(format!("Hosting stopped: {error}")),
			None => {
				// Online, the code comes from the server a moment after hosting.
				let stage = Stage::Hosting(hosting.host.code.clone());
				let changed = self.stage != stage;
				self.stage = stage;
				if let Some(lobby) = &mut self.lobby {
					lobby.code.clone_from(&hosting.host.code);
				}
				self.state = State::Hosting(hosting);
				if changed { Step::Changed } else { Step::Waits }
			}
		}
	}

	fn greeting(
		&mut self,
		side: G::Side<'_>,
		hosting: Hosting<G>,
		mut link: Link<G::Message>,
	) -> Step<G> {
		let message = link.poll();
		let none = message.is_none();
		let Some(Said::Hello {
			version,
			code,
			deck,
			deck_name: named,
			name,
		}) = message.and_then(G::hear)
		else {
			let Some(reason) = link.lost.clone().filter(|_| none) else {
				self.state = State::Greeting { hosting, link };
				return Step::Waits;
			};
			let why = format!("A player could not join ({reason}).");
			return self.turn_away(hosting, link, why);
		};
		if version != G::Message::VERSION || code != hosting.host.code {
			refused::<G>(
				&mut link,
				"this game runs another version of the client".into(),
			);
			let why = "A player with another version tried to join.".into();
			return self.turn_away(hosting, link, why);
		}
		let guest = Guest {
			deck,
			deck_name: deck_name(&named),
			name: shown_name(&name),
		};
		if let Some(saved) = &hosting.saved {
			return match G::seat_guest(side, saved, link, guest.name) {
				Ok(game) => Step::Seated(Box::new(game)),
				Err(why) => Step::Failed(why),
			};
		}
		// A room: the guest is told it waits, and the host starts when ready.
		let Some(room) = &hosting.room else {
			return self.start_with(side, hosting, link, guest);
		};
		self.choose(side);
		link.send(&lobby_said::<G>(side, room, self.deck));
		if let Some(lobby) = &mut self.lobby {
			lobby.chat.note(&format!("{} came in.", guest.name));
			lobby.other = Some(Other {
				name: guest.name.clone(),
				deck: guest.deck_name.clone(),
				face: Some(G::face(&guest.deck)),
			});
		}
		self.state = State::Lobby {
			hosting,
			link,
			guest: Box::new(guest),
			told: (self.deck, G::terms(side)),
		};
		Step::Changed
	}

	fn in_lobby(
		&mut self,
		side: G::Side<'_>,
		hosting: Hosting<G>,
		mut link: Link<G::Message>,
		mut guest: Box<Guest<G>>,
		told: (usize, G::Terms),
	) -> Step<G> {
		let message = link.poll();
		let heard = message.is_some();
		match message.and_then(G::hear) {
			Some(Said::Chat { text }) => {
				if let Some(lobby) = &mut self.lobby {
					lobby.chat.hear(&text);
				}
			}
			// The guest changed its deck: checked when the game starts, as its first.
			Some(Said::Deck {
				deck,
				deck_name: named,
			}) => {
				guest.deck = deck;
				guest.deck_name = deck_name(&named);
				if let Some(other) = self.lobby.as_mut().and_then(|lobby| lobby.other.as_mut()) {
					other.deck.clone_from(&guest.deck_name);
					other.face = Some(G::face(&guest.deck));
				}
			}
			_ => {}
		}
		if !heard && link.lost.is_some() {
			let why = format!("{} left.", guest.name);
			return self.turn_away(hosting, link, why);
		}
		// This side changed its deck or the terms: the guest is told.
		self.choose(side);
		let now = (self.deck, G::terms(side));
		let changed = now != told;
		if changed && let Some(room) = &hosting.room {
			link.send(&lobby_said::<G>(side, room, self.deck));
		}
		self.state = State::Lobby {
			hosting,
			link,
			guest,
			told: now,
		};
		if heard || changed {
			Step::Changed
		} else {
			Step::Waits
		}
	}

	/// A guest is turned away: the host waits for the next one, with the same code (online,
	/// a new one; a room keeps its name and password).
	fn turn_away(
		&mut self,
		mut hosting: Hosting<G>,
		link: Link<G::Message>,
		why: String,
	) -> Step<G> {
		// The link goes first (in a browser, the relay's code is hosted again).
		drop(link);
		if let Err(error) = hosting.host.rearm() {
			return Step::Failed(format!("Hosting stopped: {error}"));
		}
		self.stage = Stage::Hosting(hosting.host.code.clone());
		if let Some(lobby) = &mut self.lobby {
			lobby.other = None;
			lobby.code.clear();
			lobby.chat.note(&why);
		}
		self.state = State::Hosting(hosting);
		Step::TurnedAway(why)
	}

	/// The host's game with `guest`: checked, sent to the guest and agreed. A guest whose deck
	/// can't start is turned away, and the host waits for the next.
	fn start_with(
		&mut self,
		side: G::Side<'_>,
		hosting: Hosting<G>,
		mut link: Link<G::Message>,
		guest: Guest<G>,
	) -> Step<G> {
		let mine = match G::deck(side, self.deck) {
			Ok(found) => found,
			Err(error) => {
				refused::<G>(&mut link, error.clone());
				return Step::Failed(error);
			}
		};
		let deal = match G::deal(side, [mine, (guest.deck, guest.deck_name)]) {
			Ok(deal) => deal,
			Err(error) => {
				refused::<G>(&mut link, format!("the game can't start: {error}"));
				let why = format!("A player's deck can't start: {error}");
				return self.turn_away(hosting, link, why);
			}
		};
		link.send(&G::say(Said::Welcome {
			deal: deal.clone(),
			host_name: G::nickname(side),
		}));
		let met = Met {
			link,
			opponent: guest.name,
			host: true,
			deck: None,
		};
		Step::Agreed(Box::new(G::agreed(side, deal, met)))
	}

	// ==================
	// MARK: The guest's side
	// ==================

	fn joining(&mut self, side: G::Side<'_>, mut join: Join<G::Message>, pass: bool) -> Step<G> {
		match join.poll() {
			Some(Ok(mut link)) => match G::deck(side, self.deck) {
				Ok((deck, deck_name)) => {
					link.send(&G::say(Said::Hello {
						version: G::Message::VERSION,
						code: join.code.clone(),
						deck,
						deck_name,
						name: G::nickname(side),
					}));
					self.stage = Stage::Meeting;
					self.state = State::Waiting { link, before: None };
					Step::Changed
				}
				Err(error) => Step::Failed(error),
			},
			// The room asks for a password: the player is asked for it (again, if the one
			// given was wrong).
			Some(Err(error)) if error == WRONG_PASS => Step::AsksPass {
				code: join.code.clone(),
				wrong: pass,
			},
			Some(Err(error)) => Step::Failed(error),
			None => {
				self.state = State::Joining { join, pass };
				Step::Waits
			}
		}
	}

	fn waiting(
		&mut self,
		side: G::Side<'_>,
		mut link: Link<G::Message>,
		mut before: Option<usize>,
	) -> Step<G> {
		// In the host's room, this player changed its deck: the host is told.
		let was = self.deck;
		self.choose(side);
		if self.deck != was {
			match G::deck(side, self.deck) {
				Ok((deck, deck_name)) => {
					link.send(&G::say(Said::Deck { deck, deck_name }));
					before = Some(was);
				}
				Err(why) => {
					self.deck = was;
					self.state = State::Waiting { link, before };
					return Step::DeckKept { deck: was, why };
				}
			}
		}
		let message = link.poll();
		if message.is_none()
			&& let Some(reason) = &link.lost
		{
			return Step::Failed(format!("The host left ({reason})."));
		}
		let step = match message.and_then(G::hear) {
			// The host has a room: this player waits in it.
			Some(Said::Lobby {
				room,
				host_name,
				deck_name: named,
				face,
				terms,
			}) => {
				let other = Some(Other {
					name: shown_name(&host_name),
					deck: deck_name(&named),
					face,
				});
				if let Some(lobby) = &mut self.lobby {
					(lobby.other, lobby.terms) = (other, terms);
				} else {
					let mut chat = Chat::default();
					chat.note("You came in.");
					self.lobby = Some(Lobby {
						host: false,
						room: room_name(room.trim()),
						code: String::new(),
						other,
						terms,
						chat,
					});
				}
				Step::Changed
			}
			Some(Said::Chat { text }) => {
				if let Some(lobby) = &mut self.lobby {
					lobby.chat.hear(&text);
				}
				Step::Changed
			}
			Some(Said::Welcome { deal, host_name }) => {
				return self.welcomed(side, link, before, deal, shown_name(&host_name));
			}
			Some(Said::Refused { reason }) => {
				let reason = plain(&reason, 200);
				return Step::Failed(format!("The host turned the game down: {reason}."));
			}
			_ => Step::Waits,
		};
		self.state = State::Waiting { link, before };
		step
	}

	/// The host's game came: one under way has a seat to take, a new one is checked.
	fn welcomed(
		&mut self,
		side: G::Side<'_>,
		link: Link<G::Message>,
		before: Option<usize>,
		deal: G::Deal,
		opponent: String,
	) -> Step<G> {
		if G::under_way(&deal) {
			return match G::take_seat(side, deal, link, opponent) {
				Ok((game, playing)) => Step::TakesSeat {
					session: Box::new(game),
					playing,
				},
				Err(why) => Step::Failed(why),
			};
		}
		let mut deck = None;
		if let Err(why) = G::check(side, &deal, self.deck) {
			// The host may have started before it heard of a deck changed to: the game is then
			// with the deck before.
			deck = before.filter(|before| G::check(side, &deal, *before).is_ok());
			if deck.is_none() {
				return Step::Failed(format!("The host's game can't be played: {why}."));
			}
		}
		let met = Met {
			link,
			opponent,
			host: false,
			deck,
		};
		Step::Agreed(Box::new(G::agreed(side, deal, met)))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What the other player calls itself or its deck is its plain letters, cut.
	#[test]
	fn a_strangers_names_are_plain_and_short() {
		assert_eq!(shown_name(" a\u{202E}b\u{7}c "), "abc");
		assert_eq!(shown_name("\u{2060} "), "Opponent");
		assert_eq!(shown_name(&"x".repeat(200)).len(), NAME_MAX);
		assert_eq!(deck_name(&"x".repeat(200)).len(), DECK_NAME_MAX);
	}

	/// The id is made once and kept in the player's files; what is there and is no id is
	/// replaced.
	#[test]
	fn a_player_id_is_made_once_and_kept() {
		let dir = std::env::temp_dir().join(format!("axplay-id-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		let id = player_id(&dir).unwrap();
		assert_eq!(player_id(&dir).unwrap(), id);
		std::fs::write(dir.join("player.id"), "hello").unwrap();
		assert_ne!(player_id(&dir).unwrap(), id);
		let _ = std::fs::remove_dir_all(&dir);
	}
}
