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
use std::time::Duration;

pub use arbiter_x_relay_client as relay;
use arbiter_x_relay_client::{Host, Join, Link, Room, Talk, WRONG_PASS, room_name};

use crate::chat::Chat;
use crate::host::entropy;
use crate::time::Instant;
use crate::words::plain;

/// How long a player who connected may take to say hello: a client does at once.
const HELLO_TIME: Duration = if cfg!(test) {
	Duration::from_millis(300)
} else {
	Duration::from_secs(10)
};

const APART: &str = "it is played with other rules or cards: both players need the same version";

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
	let kept = match crate::files::text(&path) {
		Ok(kept) => kept,
		// No text is no id. One that is only held now is this player's: it is not replaced.
		Err(error) if error.kind() == std::io::ErrorKind::InvalidData => None,
		Err(error) => return Err(format!("your player id can't be read: {error}")),
	};
	let (id, new) = relay::player_id(kept.as_deref())?;
	if new {
		// An id that is not kept would be another one next time: none is better.
		crate::files::write(&path, &id)
			.map_err(|error| format!("your player id can't be kept: {error}"))?;
	}
	Ok(id)
}

/// What a player's games are played with, as the other player's client is told it: each part's
/// name and version, in their order. A part without a name is its version alone.
pub fn made(parts: &[(&str, &str)]) -> String {
	let part = |(name, version): &(&str, &str)| format!("{name} {version}").trim().to_string();
	parts.iter().map(part).collect::<Vec<_>>().join(", ")
}

/// Why two players can't play together, when what they play with (`made`) is not the same: the
/// end of a sentence, without its period.
pub fn apart(mine: &str, theirs: &str) -> Option<&'static str> {
	(mine != theirs).then_some(APART)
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
	/// The guest connected; its deck is awaited, since then.
	Greeting {
		hosting: Hosting<G>,
		link: Link<G::Message>,
		since: Instant,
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
	/// Connected to the host; the game is awaited. `before`: the decks said before the one
	/// changed to in the host's room, the last one last (the host may start before it hears of
	/// a change).
	Waiting {
		link: Link<G::Message>,
		before: Vec<usize>,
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
			State::Greeting {
				hosting,
				link,
				since,
			} => self.greeting(side, hosting, link, since),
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
				self.state = State::Greeting {
					hosting,
					link,
					since: Instant::now(),
				};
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
		since: Instant,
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
			// Whoever connects and says nothing (a program that tries ports) holds no one up.
			let silent = (since.elapsed() >= HELLO_TIME).then(|| "they said nothing".to_string());
			let Some(reason) = link.lost.clone().filter(|_| none).or(silent) else {
				self.state = State::Greeting {
					hosting,
					link,
					since,
				};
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
					self.state = State::Waiting {
						link,
						before: Vec::new(),
					};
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
		mut before: Vec<usize>,
	) -> Step<G> {
		// In the host's room, this player changed its deck: the host is told.
		let was = self.deck;
		self.choose(side);
		if self.deck != was {
			match G::deck(side, self.deck) {
				Ok((deck, deck_name)) => {
					link.send(&G::say(Said::Deck { deck, deck_name }));
					before.retain(|deck| *deck != was);
					before.push(was);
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
		before: Vec<usize>,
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
			// with one said before.
			let mut before = before.into_iter().rev();
			deck = before.find(|before| G::check(side, &deal, *before).is_ok());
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

	/// An id that is there and is not read at this moment is not replaced: it holds the
	/// player's seat.
	#[cfg(windows)]
	#[test]
	fn a_player_id_that_is_not_read_is_kept() {
		let dir = crate::files::tests::folder("id-held");
		let id = player_id(&dir).unwrap();
		let held = crate::files::tests::unreadable(&dir.join("player.id"));
		assert!(player_id(&dir).is_err());
		drop(held);
		assert_eq!(player_id(&dir).unwrap(), id);
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn players_with_other_rules_or_cards_are_told_so() {
		let mine = made(&[("rules", "1.2"), ("cards", "7")]);
		assert_eq!(mine, "rules 1.2, cards 7");
		assert_eq!(made(&[("rules", "1.2"), ("", "7")]), "rules 1.2, 7");
		assert_eq!(apart(&mine, &mine.clone()), None);
		let why = apart(&mine, &made(&[("rules", "1.2"), ("cards", "8")]));
		assert!(why.is_some_and(|why| why.contains("the same version")));
	}

	// ============
	//  A game of numbers

	/// A game that is its two decks, a number each.
	struct Numbers;

	#[derive(serde::Serialize, serde::Deserialize)]
	enum Word {
		Hello(u32, String, usize),
		Deck(usize),
		Welcome([usize; 2]),
		Other,
	}

	impl Talk for Word {
		const VERSION: u32 = 1;
		const PORTS: [u16; 4] = [47_990, 47_991, 47_992, 47_993];
	}

	impl Party for Numbers {
		type Message = Word;
		type Side<'a> = usize;
		type Deck = usize;
		type Face = ();
		type Terms = ();
		type Saved = ();
		type Deal = [usize; 2];
		type Agreed = ([usize; 2], Option<usize>);
		type Game = ();

		fn say(said: Said<Numbers>) -> Word {
			match said {
				Said::Hello {
					version,
					code,
					deck,
					..
				} => Word::Hello(version, code, deck),
				Said::Welcome { deal, .. } => Word::Welcome(deal),
				Said::Deck { deck, .. } => Word::Deck(deck),
				_ => Word::Other,
			}
		}

		fn hear(message: Word) -> Option<Said<Numbers>> {
			match message {
				Word::Hello(version, code, deck) => Some(Said::Hello {
					version,
					code,
					deck,
					deck_name: String::new(),
					name: String::new(),
				}),
				Word::Welcome(deal) => Some(Said::Welcome {
					deal,
					host_name: String::new(),
				}),
				Word::Deck(deck) => Some(Said::Deck {
					deck,
					deck_name: String::new(),
				}),
				Word::Other => None,
			}
		}

		fn nickname(_: usize) -> String {
			"Ann".into()
		}

		fn chosen(side: usize) -> Option<usize> {
			Some(side)
		}

		fn terms(_: usize) {}

		fn deck(_: usize, place: usize) -> Result<(usize, String), String> {
			Ok((place, String::new()))
		}

		fn face(_: &usize) {}

		fn deal(_: usize, [mine, theirs]: [(usize, String); 2]) -> Result<[usize; 2], String> {
			Ok([mine.0, theirs.0])
		}

		fn check(_: usize, deal: &[usize; 2], place: usize) -> Result<(), String> {
			let mine = deal[1] == place;
			mine.then_some(()).ok_or_else(|| "another deck".into())
		}

		fn agreed(_: usize, deal: [usize; 2], met: Met<Numbers>) -> Self::Agreed {
			(deal, met.deck)
		}

		fn under_way(_: &[usize; 2]) -> bool {
			false
		}

		fn take_seat(
			_: usize,
			_: [usize; 2],
			_: Link<Word>,
			_: String,
		) -> Result<((), String), String> {
			Err("no game under way".into())
		}

		fn seat_guest(_: usize, (): &(), _: Link<Word>, _: String) -> Result<(), String> {
			Err("no saved game".into())
		}
	}

	/// The game port of the host of `code`, which `turn` keeps going.
	fn port_of(code: &str, mut turn: impl FnMut()) -> u16 {
		let socket = std::net::UdpSocket::bind(("127.0.0.1", 0)).expect("a socket");
		let wait = std::time::Duration::from_millis(20);
		socket.set_read_timeout(Some(wait)).expect("a wait");
		let question = format!("AXTABLE FIND {} {code}", Word::VERSION);
		for _ in 0..200 {
			for port in Word::PORTS {
				let _ = socket.send_to(question.as_bytes(), ("127.0.0.1", port));
			}
			turn();
			let mut buffer = [0; 256];
			if let Ok((size, _)) = socket.recv_from(&mut buffer) {
				let said = String::from_utf8_lossy(&buffer[..size]).into_owned();
				let port = said.rsplit(' ').next().and_then(|port| port.parse().ok());
				return port.expect("a port");
			}
		}
		panic!("no host answers");
	}

	/// Whoever connects and says nothing is turned away after a moment: the next one comes in.
	#[test]
	fn a_silent_guest_does_not_hold_the_host() {
		use std::io::Write;
		let mut meeting = Meeting::<Numbers>::host(At::Lan, 3).expect("a host");
		let Stage::Hosting(code) = meeting.stage().clone() else {
			panic!("it hosts");
		};
		let port = port_of(&code, || {
			meeting.tick(3);
		});
		let mut silent = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connected");
		let started = crate::time::Instant::now();
		while *meeting.stage() != Stage::Meeting {
			meeting.tick(3);
			assert!(started.elapsed().as_secs() < 5, "never met");
		}
		// What is said that is no hello buys no time.
		silent.write_all(b"\"Other\"\n").expect("said");
		let mut guest = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connected");
		let hello = serde_json::to_string(&Word::Hello(1, code, 8)).expect("a hello");
		guest
			.write_all(format!("{hello}\n").as_bytes())
			.expect("said");
		let started = crate::time::Instant::now();
		let mut turned = false;
		loop {
			match meeting.tick(3) {
				Step::Agreed(game) => {
					assert_eq!(*game, ([3, 8], None));
					break;
				}
				Step::TurnedAway(_) => turned = true,
				Step::Failed(why) => panic!("{why}"),
				_ => {}
			}
			assert!(started.elapsed().as_secs() < 5, "the host is held");
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
		assert!(turned);
		drop(silent);
	}

	/// The host starts with the deck this player brought first, before it hears of the two it
	/// changed to since.
	#[test]
	fn a_game_with_any_deck_said_before_is_played() {
		use std::io::Write;
		let mut host = Host::<Word>::open(entropy()).expect("a host");
		let code = host.code.clone();
		let port = port_of(&code, || {
			let _ = host.poll();
		});
		let mut other = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connected");
		let link = loop {
			if let Some(link) = host.poll() {
				break link.expect("a link");
			}
		};
		let mut meeting = Meeting::<Numbers> {
			state: State::Waiting {
				link,
				before: Vec::new(),
			},
			deck: 1,
			stage: Stage::Meeting,
			lobby: Some(Lobby::default()),
		};
		meeting.tick(2);
		meeting.tick(3);
		let welcome = serde_json::to_string(&Word::Welcome([9, 1])).expect("a welcome");
		other
			.write_all(format!("{welcome}\n").as_bytes())
			.expect("said");
		let started = crate::time::Instant::now();
		loop {
			match meeting.tick(3) {
				Step::Agreed(game) => {
					assert_eq!(*game, ([9, 1], Some(1)));
					break;
				}
				Step::Failed(why) => panic!("{why}"),
				_ => {}
			}
			assert!(started.elapsed().as_secs() < 5, "never agreed");
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
	}
}
