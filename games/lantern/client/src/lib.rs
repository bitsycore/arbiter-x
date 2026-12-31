//! Lantern Duel's client: the example game's table, against its bot. The whole of a game's
//! client is here: it holds an `Engine`, offers only the answers the rules list, draws with
//! the shared tools (`theme`, `text`, `ui`) and is a `Client` for the window hosts.
//!
//! What card games share comes from `arbiter-x-kit-card`: the card held by the pointer and where it may
//! be dropped (`hold`), cards gliding to their new places, damage, kills, the arrows to
//! targets and the cards that fly (`stage`), the hand's fan and rows of cards (`hand`). The
//! game says what a drop sends and draws its own card faces.
//!
//! Playing: drag a card from your hand to your field to play it, or onto what it is aimed
//! at, a unit onto what it attacks (an arrow aims); or tap the card, then tap where it goes.
//!
//! The table, top to bottom: the bot's hand (backs), its plate (life, Shields, Energy), its
//! field with its deck and discard pile, the log, then the player's field, hand and plate.

use std::borrow::Cow;
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use arbiter_x_kernel::{Decider, Engine, ObjectId, Pending, PlayerId, Policy, Viewer};
use arbiter_x_kernel_lantern::bot::{Bot, EASY, HARD, bot};
use arbiter_x_kernel_lantern::cards::{self, Aim, Card, CardList, Kind, RULESET};
use arbiter_x_kernel_lantern::{
	Choice, End, Event, FIELD, LanternDuel, SHIELDS, SeatView, Setup, Target, Unit,
};
use arbiter_x_kit::draw::{fill, rounded, shadow, stroke};
use arbiter_x_kit::hits::Hits;
use arbiter_x_kit::input::Input;
use arbiter_x_kit::time::Instant;
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit_card::fx::{Effect, Lanes};
use arbiter_x_kit_card::hand::{self, Hand, Pose};
use arbiter_x_kit_card::hold::{Drop, Hold};
use arbiter_x_kit_card::stage::Stage;
use arbiter_x_kit_card::{sheet, spent};
#[cfg(target_arch = "wasm32")]
use arbiter_x_pack::Origin;
use arbiter_x_pack::PackKind;
use skia_safe::{Canvas, Color, Point, Rect};

use arbiter_x_kit::text::{Look, Text};
use arbiter_x_kit::theme::Theme;
use arbiter_x_kit::{theme, ui};
use arbiter_x_table::client::{Client, Key};
use arbiter_x_table::design::{HEIGHT, is_compact};
use arbiter_x_table::games::{Entry, Game};
use arbiter_x_table::packs::{self, Needs, PackSource};

const ME: PlayerId = PlayerId(0);
const BOT: PlayerId = PlayerId(1);
/// The time between two of the bot's answers, so each one is seen.
const BOT_PACE: Duration = Duration::from_millis(650);
const MARGIN: f32 = 16.0;
/// Lines of the log kept on screen.
const LOG_LINES: usize = 3;
/// A card of a pile or of the bot's hand, beside a card of a field.
const SMALL: f32 = 0.62;
const PILE_GAP: f32 = 12.0;

/// What moves or carries an effect on the table: a card, a player's plate, a player's
/// field, a player's deck (its pile, or on its plate: where a card drawn leaves from). An
/// effect follows it where it is drawn now.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Spot {
	Card(ObjectId),
	Plate(PlayerId),
	Field(PlayerId),
	Deck(PlayerId),
}

/// A card or a place of the table a press lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
	/// A card in the player's hand.
	Card(ObjectId),
	/// A unit on either field.
	Unit(ObjectId),
	/// A player's plate: the player itself, as a target.
	Face(PlayerId),
	/// A player's discard pile: its top card is read there.
	Discard(PlayerId),
}

/// A button of the table or of the panel at a game's end: the kit's widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
	EndTurn,
	Level,
	Again,
	Quit,
}

/// How a card is drawn.
#[derive(Clone, Copy, Default)]
struct Shown {
	damage: u8,
	/// Something can be done with it now.
	act: bool,
	hover: bool,
	/// A unit that has attacked, or cannot yet: it lies on its side.
	spent: bool,
}

/// Where the table's rows are, top to bottom: the bot's hand, its plate, its field, the log
/// and End turn, the player's field, the hint, the hand, the player's plate.
struct Rows {
	/// How much of the bot's hand shows under the window's top edge.
	peek: f32,
	top: f32,
	plate_h: f32,
	plate_w: f32,
	/// The room right of the bot's plate, for the buttons.
	side: f32,
	bot_field: f32,
	band: f32,
	band_h: f32,
	my_field: f32,
	hint: f32,
	hint_h: f32,
	hand: f32,
	my_plate: f32,
}

// ==================
// MARK: The shell's entry
// ==================

/// Lantern Duel for a program's list of games (`arbiter_x_table::games!`).
pub const ENTRY: Duel = Duel;

/// How each host opens Lantern Duel.
pub struct Duel;

/// The pack it needs, beside the program: its cards and the deck both players play.
const PACK: &str = "lantern.axpak";

/// The packs that come with the program, and this crate's own in a program run where it was built.
fn shipped() -> Vec<PathBuf> {
	let mut places = packs::beside_program();
	if !packs::has(&places, None, RULESET, PackKind::Cards) {
		places.extend(packs::in_checkout(&LanternDuel::packs_here()));
	}
	places
}

/// The game with these packs.
fn rules(packs: &[PackSource]) -> Result<LanternDuel, String> {
	let (list, troubles) = CardList::read(packs)?;
	for trouble in &troubles {
		arbiter_x_table::note(trouble);
	}
	Ok(LanternDuel::new(list))
}

/// The game with the packs beside the program and those the player installed.
#[cfg(not(target_arch = "wasm32"))]
fn found(user_dir: Option<&Path>) -> Result<LanternDuel, String> {
	let shelf = arbiter_x_pack::installed::Shelf::read(&shipped(), user_dir, RULESET)?;
	rules(&shelf.packs())
}

static GAME: Game = Game {
	id: RULESET,
	name: "Lantern Duel",
	line: "A small duel of units, spells and Shields: the example game.",
};

/// Lantern Duel's look: a pine-dark table lit by paper lanterns, copper frames, one amber
/// accent. Only what differs from Midnight gold is written; all of it is a constant.
pub const LANTERN_DUSK: Theme = Theme {
	name: "Lantern dusk",
	table: Color::from_rgb(9, 19, 18),
	table_light: Color::from_rgb(24, 52, 46),
	table_mid: Color::from_rgb(12, 28, 26),
	rail: Color::from_rgb(7, 15, 14),
	panel: Color::from_rgb(13, 27, 25),
	card_body: Color::from_rgb(17, 35, 32),
	glass: Color::from_argb(235, 9, 19, 18),
	strip: Color::from_argb(225, 7, 15, 14),
	scrim: Color::from_argb(175, 3, 9, 8),
	ink_on_ivory: Color::from_rgb(9, 19, 18),
	table_vignette: Color::from_argb(150, 2, 7, 6),
	accent: Color::from_rgb(240, 146, 72),
	on_accent: Color::from_rgb(36, 16, 6),
	frame: Color::from_argb(150, 196, 124, 84),
	frame_light: Color::from_rgb(255, 208, 160),
	frame_deep: Color::from_rgb(124, 70, 44),
	ink_label: Color::from_rgb(214, 160, 122),
	ember_gold: Color::from_rgb(255, 176, 96),
	ember_fire: Color::from_rgb(255, 112, 64),
	embers: 52,
	..theme::MIDNIGHT_GOLD
};

impl Entry for Duel {
	fn game(&self) -> &'static Game {
		&GAME
	}

	fn kernel(&self) -> arbiter_x_table::about::Library {
		arbiter_x_kernel_lantern::version_info()
	}

	fn libraries(&self) -> Vec<arbiter_x_table::about::Library> {
		vec![
			version_info(),
			arbiter_x_kernel_lantern::version_info(),
			arbiter_x_kit_card::version_info(),
		]
	}

	fn theme(&self) -> &'static Theme {
		&LANTERN_DUSK
	}

	fn pack_file(&self) -> Option<&'static str> {
		Some(PACK)
	}

	fn needs(&self) -> Option<Needs> {
		Some(Needs {
			ruleset: RULESET,
			kind: PackKind::Cards,
		})
	}

	fn shipped(&self) -> Vec<PathBuf> {
		shipped()
	}

	fn reads(&self, packs: &[PackSource]) -> Result<(), String> {
		// Decks alone wait for their cards.
		let cards = |pack: &PackSource| {
			(pack.manifest::<arbiter_x_pack::Unread>()).map(|head| head.kind == PackKind::Cards)
		};
		for pack in packs {
			if cards(pack)? {
				let (_, troubles) = CardList::read(packs)?;
				return troubles.into_iter().next().map_or(Ok(()), Err);
			}
		}
		Ok(())
	}

	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_main(&self, args: Vec<String>) -> Result<(), String> {
		desktop_main(args)
	}

	#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
	fn desktop_open(&self, _args: Vec<String>) -> Result<Box<dyn Client>, String> {
		let seed = arbiter_x_table::platform::entropy() % 10_000;
		Ok(Box::new(Table::new(
			found(arbiter_x_table::user_dir().as_deref())?,
			seed,
		)))
	}

	#[cfg(not(target_arch = "wasm32"))]
	fn phone_open(
		&self,
		_files: &Path,
		_shipped: &mut dyn FnMut() -> Result<PathBuf, String>,
	) -> Result<Box<dyn Client>, String> {
		let seed = arbiter_x_table::platform::entropy() % 10_000;
		Ok(Box::new(Table::new(
			found(arbiter_x_table::user_dir().as_deref())?,
			seed,
		)))
	}

	#[cfg(target_arch = "wasm32")]
	fn web_open(&self, pack: Vec<u8>, seed: u32) -> Result<Box<dyn Client>, String> {
		// The page's one file may hold the packs of several games.
		let files = arbiter_x_pack::read_zip_from("the page's packs", std::io::Cursor::new(pack))?;
		let mut packs = arbiter_x_pack::split_packs("the page's packs", files, |_| Origin::Memory);
		packs.retain(|pack| {
			(pack.manifest::<arbiter_x_pack::Unread>()).is_ok_and(|head| head.ruleset == RULESET)
		});
		Ok(Box::new(Table::new(rules(&packs)?, u64::from(seed))))
	}
}

pub struct Table {
	text: Text,
	engine: Engine<LanternDuel>,
	bot: Bot,
	hard: bool,
	seed: u64,
	width: f32,
	frame: Rect,
	safe: (f32, f32),
	hits: Hits<Hit>,
	/// The buttons' input: what is lit, pressed and clicked among them.
	input: Input<Button>,
	hover: Option<Hit>,
	/// The hand card or the unit held by the pointer, and where it may go.
	held: Option<(ObjectId, Hold<Choice>)>,
	/// Cards on their way to a new place, the effects playing (one on a card, a plate or a
	/// field follows it where it is drawn) and the hand cards not drawn yet: the card flying
	/// to each has not landed.
	stage: Stage<Spot, Kind>,
	/// Something moved at the last tick: its last frame is still owed.
	moving: bool,
	log: Vec<String>,
	ended: Option<End>,
	last_move: Instant,
	/// No waiting between the bot's answers (screenshots).
	still: bool,
	touch: bool,
	quit: bool,
	fullscreen: bool,
}

impl Table {
	pub fn new(rules: LanternDuel, seed: u64) -> Table {
		Table {
			text: Text::new(),
			bot: bot(&rules, HARD, seed),
			engine: Self::deal(rules, seed),
			hard: true,
			seed,
			width: 1600.0,
			frame: Rect::from_wh(1600.0, HEIGHT),
			safe: (0.0, 0.0),
			hits: Hits::default(),
			input: Input::default(),
			hover: None,
			held: None,
			stage: Stage::default(),
			moving: false,
			log: vec!["You play first.".into()],
			ended: None,
			last_move: Instant::now(),
			still: false,
			touch: false,
			quit: false,
			fullscreen: false,
		}
	}

	fn deal(rules: LanternDuel, seed: u64) -> Engine<LanternDuel> {
		match Engine::new(rules, Setup, seed, Policy::solo()) {
			Ok(engine) => engine,
			Err(never) => match never {},
		}
	}

	fn again(&mut self) {
		self.seed += 1;
		self.engine = Self::deal(self.engine.rules().clone(), self.seed);
		self.new_bot();
		self.held = None;
		self.stage.clear();
		self.ended = None;
		self.log = vec!["A new game. You play first.".into()];
	}

	fn new_bot(&mut self) {
		self.bot = bot(
			self.engine.rules(),
			if self.hard { HARD } else { EASY },
			self.seed,
		);
	}

	fn card_of(&self, kind: Kind) -> &Card {
		self.engine.rules().card(kind)
	}

	fn over(&self) -> Option<PlayerId> {
		self.engine.state().over
	}

	fn my_turn(&self) -> bool {
		matches!(self.engine.pending(), Pending::Awaiting { player, .. } if *player == ME)
	}

	/// What the rules let the player do now.
	fn legal(&self) -> Vec<Choice> {
		if self.my_turn() {
			self.engine.legal_choices(ME)
		} else {
			Vec::new()
		}
	}

	fn kind_of(&self, id: ObjectId) -> Option<Kind> {
		let state = self.engine.state();
		state.seats.iter().find_map(|seat| {
			seat.hand
				.iter()
				.chain(&seat.deck)
				.chain(&seat.discard)
				.copied()
				.chain(seat.field.iter().map(|unit| unit.card))
				.find(|card| card.id == id)
				.map(|card| card.kind)
		})
	}

	fn apply(&mut self, player: PlayerId, choice: Choice) {
		// Where every card is drawn now: the glides and the effects start from there.
		let places = self.places();
		let before = self.stage.drawn(
			places
				.into_iter()
				.map(|(id, rect)| (Spot::Card(id), rect, Some(id))),
		);
		let Ok(events) = self.engine.apply(player, choice) else {
			return;
		};
		let events = self.engine.events_for(&events, Viewer::Player(ME));
		for event in &events {
			if let Event::Won { how, .. } = event {
				self.ended = Some(*how);
			}
			if let Some(line) = self.narrate(event) {
				self.log.push(line);
			}
		}
		let extra = self.log.len().saturating_sub(LOG_LINES);
		self.log.drain(..extra);
		self.held = None;
		self.last_move = Instant::now();
		if !self.still {
			self.animate(&before, &events);
		}
	}

	/// The glides and effects of a change: `before`, where each card was drawn.
	fn animate(&mut self, before: &HashMap<Spot, (Rect, Option<ObjectId>)>, events: &[Event]) {
		let after = self.places();
		let now: Vec<(Spot, Rect, Option<ObjectId>)> = after
			.iter()
			.map(|(id, rect)| (Spot::Card(*id), *rect, Some(*id)))
			.collect();
		self.stage.change(before, &now, None);
		let rows = self.rows();
		let plates = [self.plate_rect(&rows, ME), self.plate_rect(&rows, BOT)];
		let plate = move |player: PlayerId| plates[player.index()];
		let decks = [self.deck_rect(&rows, ME), self.deck_rect(&rows, BOT)];
		let place = |target: Target| match target {
			Target::Player(player) => Some(plate(player)),
			Target::Unit(id) => before
				.get(&Spot::Card(id))
				.map(|(rect, _)| *rect)
				.or_else(|| {
					after
						.iter()
						.find(|(other, _)| *other == id)
						.map(|(_, rect)| *rect)
				}),
		};
		// What an effect is on, which it follows.
		let spot_of = |target: Target| match target {
			Target::Unit(id) => Spot::Card(id),
			Target::Player(player) => Spot::Plate(player),
		};
		let my_field = self.mat(&rows, ME);
		let mut lanes = Lanes::default();
		for event in events {
			let (rect, from, on, effect) = match *event {
				Event::TurnStarted { player: ME, .. } => {
					self.stage
						.fx
						.stamp_on(Some(Spot::Field(ME)), "Your turn", my_field);
					continue;
				}
				Event::Drew {
					player: ME,
					card: Some(card),
				} => {
					// It flies from the deck to its place in the hand, where it is drawn once
					// it lands; two cards drawn together leave one after the other.
					let Some((_, to)) = after.iter().find(|(id, _)| *id == card.id) else {
						continue;
					};
					let from = decks[ME.index()];
					self.stage.fly(
						&mut lanes,
						Some(Spot::Card(card.id)),
						Some(Spot::Deck(ME)),
						from,
						ME,
						*to,
						card.kind,
					);
					continue;
				}
				Event::Played {
					player,
					card,
					target,
				} => {
					let Some(target) = target else {
						continue;
					};
					let Some(rect) = place(target) else {
						continue;
					};
					// A unit aims from where it now stands, a spell from its player.
					let (from, start) = match place(Target::Unit(card.id)) {
						Some(stands) if !self.card_of(card.kind).spell => {
							(Spot::Card(card.id), stands)
						}
						_ => (Spot::Plate(player), plate(player)),
					};
					(
						rect,
						Some(from),
						Some(spot_of(target)),
						Effect::Aim(start.center()),
					)
				}
				Event::Attacked { unit, target, .. } => {
					let (Some(from), Some(rect)) = (place(Target::Unit(unit)), place(target))
					else {
						continue;
					};
					(
						rect,
						Some(Spot::Card(unit)),
						Some(spot_of(target)),
						Effect::Aim(from.center()),
					)
				}
				Event::Damaged { target, amount } => match place(target) {
					Some(rect) => (
						rect,
						None,
						Some(spot_of(target)),
						Effect::Damage(u32::from(amount)),
					),
					None => continue,
				},
				Event::Shielded { player, broke } => {
					let word = if broke { "Shield" } else { "Shielded" };
					self.stage
						.fx
						.stamp_on(Some(Spot::Plate(player)), word, plate(player));
					continue;
				}
				Event::Healed { player, amount } if amount > 0 => (
					plate(player),
					None,
					Some(Spot::Plate(player)),
					Effect::Gain(u32::from(amount), "life", None),
				),
				// It has left the table: it dies where it stood.
				Event::Died { card, .. } => match before.get(&Spot::Card(card.id)) {
					Some((rect, _)) => (*rect, None, None, Effect::Kill(card.kind)),
					None => continue,
				},
				_ => continue,
			};
			self.stage.fx.add_from(from, on, effect, rect);
		}
	}

	// ==================
	// MARK: The pointer
	// ==================

	/// The card or unit under a press, held with the places the rules let it go: a card
	/// without a target to the player's field, a card that aims or an attack to each of its
	/// targets.
	fn pick_up(&self, hit: Hit, point: Point) -> Option<(ObjectId, Hold<Choice>)> {
		let (Hit::Card(id) | Hit::Unit(id)) = hit else {
			return None;
		};
		let home = self.hits.rect_of(&hit)?;
		let rows = self.rows();
		let state = self.engine.state();
		let target_rect = |target: Target| match target {
			Target::Player(player) => Some(self.plate_rect(&rows, player)),
			Target::Unit(unit) => self.hits.rect_of(&Hit::Unit(unit)),
		};
		let mut drops = Vec::new();
		let (mut aim, mut attack) = (false, false);
		for choice in self.legal() {
			let (rect, ghost) = match choice {
				Choice::Play { card, target: None } if card == id => {
					// A unit will stand in the next free place of the field.
					let units = state.seat(ME).field.len();
					let ghost = self
						.kind_of(id)
						.filter(|kind| !self.card_of(*kind).spell)
						.and_then(|_| self.row(units + 1, rows.my_field).pop());
					(Some(self.mat(&rows, ME)), ghost)
				}
				Choice::Play {
					card,
					target: Some(target),
				} if card == id => {
					aim = true;
					(target_rect(target), None)
				}
				Choice::Attack { unit, target } if unit == id => {
					(aim, attack) = (true, true);
					(target_rect(target), None)
				}
				_ => continue,
			};
			if let Some(rect) = rect {
				drops.push(Drop::on(rect, choice).ghost(ghost));
			}
		}
		if drops.is_empty() {
			return None;
		}
		// A Guard closes its player to attacks: the plate says why.
		let mut refused = Vec::new();
		let guarded = |unit: &Unit| self.card_of(unit.card.kind).guard;
		if attack && state.seat(BOT).field.iter().any(guarded) {
			refused.push((
				self.plate_rect(&rows, BOT),
				"A Guard protects the bot".to_string(),
			));
		}
		let mut hold = Hold::new(home, point, drops).aimed(aim).refusing(refused);
		// A card aims once it leaves the hand; a unit aims from where it stands.
		if matches!(hit, Hit::Card(_)) {
			hold = hold.above(rows.hand - 8.0);
		}
		Some((id, hold))
	}

	/// The held card let go at `point`: what the drop under it sends, or back to its place.
	fn drop(&mut self, id: ObjectId, hold: &Hold<Choice>, point: Point) {
		let from = hold.rect();
		if let Some(target) = hold.target_at(point) {
			self.apply(ME, target.what);
		}
		if !self.still {
			self.stage.moves.glide(Spot::Card(id), from);
		}
	}

	fn narrate(&self, event: &Event) -> Option<String> {
		let who = |player: PlayerId| if player == ME { "You" } else { "The bot" };
		let name = |id: ObjectId| {
			self.kind_of(id)
				.map_or("a card", |kind| &*self.card_of(kind).name)
		};
		let aim = |target: Target| match target {
			Target::Player(ME) => "you".to_string(),
			Target::Player(_) => "the bot".to_string(),
			Target::Unit(id) => name(id).to_string(),
		};
		Some(match *event {
			Event::TurnStarted { player: ME, number } => format!("Turn {number}: yours."),
			Event::TurnStarted { number, .. } => format!("Turn {number}: the bot's."),
			Event::Drew {
				player: ME,
				card: Some(card),
			} => format!("You drew {}.", self.card_of(card.kind).name),
			Event::Played {
				player,
				card,
				target,
			} => match target {
				Some(target) => format!(
					"{} played {} on {}.",
					who(player),
					self.card_of(card.kind).name,
					aim(target)
				),
				None => format!("{} played {}.", who(player), self.card_of(card.kind).name),
			},
			Event::Attacked {
				player,
				unit,
				target,
			} => format!(
				"{} {} attacked {}.",
				if player == ME { "Your" } else { "The bot's" },
				name(unit),
				aim(target)
			),
			Event::Died { owner, card } => format!(
				"{} {} died.",
				if owner == ME { "Your" } else { "The bot's" },
				self.card_of(card.kind).name
			),
			Event::Shielded {
				player: ME,
				broke: true,
			} => "A Shield broke: you take no damage this turn.".into(),
			Event::Shielded { broke: true, .. } => {
				"A Shield broke: the bot takes no damage this turn.".into()
			}
			Event::Healed { player, amount } if amount > 0 => {
				format!("{} gained {amount} life.", who(player))
			}
			Event::Drew { .. }
			| Event::Damaged { .. }
			| Event::Shielded { .. }
			| Event::Healed { .. }
			| Event::Won { .. } => return None,
		})
	}

	/// The bot answers, one answer a call.
	fn bot_plays(&mut self) -> bool {
		if !matches!(self.engine.pending(), Pending::Awaiting { player, .. } if *player == BOT)
			|| !(self.still || self.last_move.elapsed() >= BOT_PACE)
		{
			return false;
		}
		let view = self.engine.view(Viewer::Player(BOT));
		let legal = self.engine.legal_choices(BOT);
		let engine = &self.engine;
		let index = self
			.bot
			.decide_with(&view, &legal, &|seed| engine.imagine(BOT, seed));
		if let Some(choice) = legal.get(index).copied() {
			self.apply(BOT, choice);
		}
		true
	}

	fn act(&mut self, button: Button) {
		match button {
			Button::EndTurn => {
				if self.my_turn() {
					self.apply(ME, Choice::EndTurn);
				}
			}
			Button::Level => {
				self.hard = !self.hard;
				self.new_bot();
			}
			Button::Again => self.again(),
			Button::Quit => self.quit = true,
		}
	}

	// ==================
	// MARK: Places
	// ==================

	fn rows(&self) -> Rows {
		let (_, card_h) = self.card_size();
		let peek = if is_compact(self.width) { 30.0 } else { 44.0 };
		let top = self.safe.0 + peek + 10.0;
		let bottom = HEIGHT - self.safe.1 - 14.0;
		let (plate_h, band_h, hint_h) = (52.0, 64.0, 30.0);
		let free = bottom - top - 2.0 * plate_h - band_h - hint_h - 3.0 * card_h;
		let gap = (free / 6.0).max(4.0);
		let bot_field = top + plate_h + gap;
		let band = bot_field + card_h + gap;
		let my_field = band + band_h + gap;
		let hint = my_field + card_h + gap;
		let side = if is_compact(self.width) { 150.0 } else { 220.0 };
		Rows {
			peek,
			top,
			plate_h,
			plate_w: (self.width - 2.0 * MARGIN - side).min(440.0),
			side,
			bot_field,
			band,
			band_h,
			my_field,
			hint,
			hint_h,
			hand: hint + hint_h + gap,
			my_plate: bottom - plate_h,
		}
	}

	fn plate_rect(&self, rows: &Rows, player: PlayerId) -> Rect {
		let top = if player == ME {
			rows.my_plate
		} else {
			rows.top
		};
		Rect::from_xywh(MARGIN, top, rows.plate_w, rows.plate_h)
	}

	/// Where a card drawn leaves from: the player's deck, or its plate where no pile shows.
	fn deck_rect(&self, rows: &Rows, player: PlayerId) -> Rect {
		match self.piles(rows, player) {
			Some([deck, _]) => deck,
			None => {
				let plate = self.plate_rect(rows, player);
				Rect::from_xywh(
					plate.right - 48.0,
					plate.top + 4.0,
					31.0,
					plate.height() - 8.0,
				)
			}
		}
	}

	/// A small card's size: one of a pile, or of the bot's hand.
	fn small(&self) -> (f32, f32) {
		let (width, height) = self.card_size();
		(width * SMALL, height * SMALL)
	}

	/// A player's deck and discard pile, at the right end of its field, where the window
	/// leaves them room beside a full field. Elsewhere the plate counts the cards.
	fn piles(&self, rows: &Rows, player: PlayerId) -> Option<[Rect; 2]> {
		let (width, height) = self.small();
		let (card, _) = self.card_size();
		let gap = arbiter_x_kit_card::sizes::CARD_GAP;
		let field = FIELD as f32 * (card + gap) - gap;
		let mat = self.mat(rows, player);
		if (mat.width() - field) / 2.0 < 2.0 * width + 3.0 * PILE_GAP {
			return None;
		}
		let deck = Rect::from_xywh(
			mat.right - PILE_GAP - width,
			mat.center_y() - height / 2.0,
			width,
			height,
		);
		Some([deck, deck.with_offset((-(width + PILE_GAP), 0.0))])
	}

	/// The bot's hand: as many backs as it holds, hanging from the window's top edge.
	fn their_hand(&self, rows: &Rows, count: usize) -> Vec<Rect> {
		let (width, height) = self.small();
		let area = Rect::from_xywh(
			MARGIN,
			rows.top - 10.0 - height,
			self.width - 2.0 * MARGIN,
			height,
		);
		hand::even_row(area, count, width, height, 6.0)
	}

	/// A player's field: the mat its units stand on.
	fn mat(&self, rows: &Rows, player: PlayerId) -> Rect {
		let top = if player == ME {
			rows.my_field
		} else {
			rows.bot_field
		};
		let (_, height) = self.card_size();
		Rect::from_xywh(MARGIN, top - 8.0, self.width - 2.0 * MARGIN, height + 16.0)
	}

	/// Every card on the table and where it stands: both fields' units and both hands.
	fn places(&self) -> Vec<(ObjectId, Rect)> {
		let rows = self.rows();
		let state = self.engine.state();
		let mut places = Vec::new();
		for (player, top) in [(BOT, rows.bot_field), (ME, rows.my_field)] {
			let units = &state.seat(player).field;
			let ids = units.iter().map(|unit| unit.card.id);
			places.extend(ids.zip(self.row(units.len(), top)));
		}
		let hand = &state.seat(ME).hand;
		places.extend(
			hand.iter()
				.map(|card| card.id)
				.zip(self.row(hand.len(), rows.hand)),
		);
		let theirs = &state.seat(BOT).hand;
		places.extend(
			theirs
				.iter()
				.map(|card| card.id)
				.zip(self.their_hand(&rows, theirs.len())),
		);
		places
	}

	// ==================
	// MARK: Drawing
	// ==================

	/// A card where it is now: on its way to `rest`, fading in, or faint under the pointer
	/// that holds it; a card picked up by a tap stands lifted.
	fn card_at(
		&self,
		canvas: &Canvas,
		hand: &Hand<ObjectId>,
		id: ObjectId,
		rest: Rect,
		kind: Kind,
		mut look: Shown,
	) {
		if self.stage.waiting(Spot::Card(id)) {
			return;
		}
		let tapped = self
			.held
			.as_ref()
			.filter(|(held, hold)| *held == id && hold.tapped);
		let (rect, alpha) = match tapped {
			Some((_, hold)) => {
				look.act = true;
				look.hover = true;
				(hold.rect(), 1.0)
			}
			None => (
				self.stage.rect(Spot::Card(id), rest),
				hand.alpha(id, self.stage.alpha(Spot::Card(id))),
			),
		};
		if alpha < 1.0 {
			canvas.save_layer_alpha_f(rect.with_outset((30.0, 30.0)), alpha);
		}
		if look.spent {
			// On its side, small enough to stay in its place of the row.
			let ratio = rect.width() / rect.height();
			let wide = rect.width() + arbiter_x_kit_card::sizes::CARD_GAP;
			let lying = Rect::from_xywh(
				rect.center_x() - wide / 2.0,
				rect.center_y() - wide * ratio / 2.0,
				wide,
				wide * ratio,
			);
			spent::draw(canvas, lying, ratio, |card| {
				self.card(canvas, card, kind, look)
			});
		} else {
			self.card(canvas, rect, kind, look);
		}
		if alpha < 1.0 {
			canvas.restore();
		}
	}

	/// How the hand stands this frame. On a wide window it is a fan, and the card under the
	/// pointer lifts out of it where the hint above leaves it room; a card being dragged is
	/// faint in its place.
	fn hand_look(&self, rows: &Rows, compact: bool) -> Hand<ObjectId> {
		let fan = !compact && self.held.is_none();
		let room = rows.hand - rows.hint - rows.hint_h >= arbiter_x_kit_card::sizes::HOVER_LIFT;
		Hand {
			fan,
			lifted: match self.hover {
				Some(Hit::Card(id)) if fan && room && !self.touch => Some(id),
				_ => None,
			},
			held: self
				.held
				.as_ref()
				.filter(|(_, hold)| hold.active)
				.map(|(id, _)| *id),
		}
	}

	/// The held card over the table: where it may go, the arrow when it aims, what the drop
	/// under it does.
	fn draw_held(&self, canvas: &Canvas) {
		let Some((id, hold)) = self.held.as_ref().filter(|(_, hold)| hold.active) else {
			return;
		};
		let Some(kind) = self.kind_of(*id) else {
			return;
		};
		let look = Shown::default();
		hold.draw_drops(canvas);
		hold.draw_ghost(canvas, |canvas, ghost| self.card(canvas, ghost, kind, look));
		if !hold.tapped {
			hold.draw_card(canvas, |canvas, rect| self.card(canvas, rect, kind, look));
		}
		hold.draw_label(&self.text, canvas, self.width, |drop| match drop.what {
			Choice::Attack { .. } => Cow::Borrowed("Attack"),
			_ => Cow::Owned(format!("Play {}", self.card_of(kind).name)),
		});
	}

	fn draw_fx(&self, canvas: &Canvas) {
		if self.stage.fx.is_empty() {
			return;
		}
		// An effect plays where what it is on is drawn now: a card still on the table, a
		// plate, a field.
		let places = self.places();
		let rows = self.rows();
		let place = |spot: &Spot| match *spot {
			Spot::Card(id) => places
				.iter()
				.find(|(other, _)| *other == id)
				.map(|(_, rect)| *rect),
			Spot::Plate(player) => Some(self.plate_rect(&rows, player)),
			Spot::Field(player) => Some(self.mat(&rows, player)),
			Spot::Deck(player) => Some(self.deck_rect(&rows, player)),
		};
		self.stage
			.draw(&self.text, canvas, place, |canvas, rect, kind| {
				self.card(canvas, rect, *kind, Shown::default());
			});
	}

	/// A card's width: the theme's hand card, smaller where five do not fit the window.
	fn card_size(&self) -> (f32, f32) {
		let width = ((self.width - 2.0 * MARGIN - 4.0 * arbiter_x_kit_card::sizes::CARD_GAP) / 5.0)
			.min(arbiter_x_kit_card::sizes::CARD_HAND_W);
		(
			width,
			width * arbiter_x_kit_card::sizes::CARD_HAND_H / arbiter_x_kit_card::sizes::CARD_HAND_W,
		)
	}

	/// `count` cards in a row centered in the window, overlapping where they do not fit.
	fn row(&self, count: usize, top: f32) -> Vec<Rect> {
		let (width, height) = self.card_size();
		let area = Rect::from_xywh(MARGIN, top, self.width - 2.0 * MARGIN, height);
		hand::even_row(
			area,
			count,
			width,
			height,
			arbiter_x_kit_card::sizes::CARD_GAP,
		)
	}

	fn card(&self, canvas: &Canvas, rect: Rect, kind: Kind, look: Shown) {
		let card = self.card_of(kind);
		let scale = rect.width() / arbiter_x_kit_card::sizes::CARD_HAND_W;
		let shape = rounded(rect, arbiter_x_kit_card::sizes::RADIUS_CARD_HAND * scale);
		shadow(canvas, shape, 8.0, 4.0, 0.35);
		if look.act {
			ui::act_ring(canvas, shape, look.hover);
		} else if look.hover {
			ui::hover_glow(canvas, shape);
		}
		canvas.draw_rrect(shape, &fill(theme::card_body()));
		// The picture's place: the strength for a unit, the effect for a spell.
		let art = Rect::from_xywh(
			rect.left + 8.0 * scale,
			rect.top + 34.0 * scale,
			rect.width() - 16.0 * scale,
			84.0 * scale,
		);
		let ground = if card.spell {
			arbiter_x_kit_card::theme::TAG_TIMING
		} else {
			arbiter_x_kit_card::theme::CARD_GROUND_NEUTRAL
		};
		canvas.draw_rrect(
			rounded(art, arbiter_x_kit_card::sizes::RADIUS_TAG),
			&fill(ground),
		);
		// A unit's strength; a spell's amount.
		let big = match card.effect {
			_ if !card.spell => card.strength.to_string(),
			Some(cards::Effect::Damage { amount, .. }) => amount.to_string(),
			Some(cards::Effect::Draw(count) | cards::Effect::Heal(count)) => format!("+{count}"),
			None => String::new(),
		};
		self.text.draw(
			canvas,
			&big,
			art,
			Look::new(theme::TEXT_HERO * scale, theme::ink())
				.display()
				.center(),
		);
		// The cost, top left, and the name beside it.
		let disc = Point::new(rect.left + 18.0 * scale, rect.top + 18.0 * scale);
		canvas.draw_circle(disc, 11.0 * scale, &fill(theme::table()));
		canvas.draw_circle(disc, 11.0 * scale, &stroke(theme::line_button(), 1.0));
		self.text.draw(
			canvas,
			&card.cost.to_string(),
			Rect::from_xywh(
				disc.x - 11.0 * scale,
				disc.y - 11.0 * scale,
				22.0 * scale,
				22.0 * scale,
			),
			Look::new(theme::TYPE_STAT * scale, theme::ink())
				.bold()
				.center(),
		);
		self.text.draw(
			canvas,
			&card.name,
			Rect::from_xywh(
				rect.left + 34.0 * scale,
				rect.top + 7.0 * scale,
				rect.width() - 40.0 * scale,
				22.0 * scale,
			),
			Look::new(
				arbiter_x_kit_card::sizes::TYPE_CARD_NAME_HAND * scale,
				theme::ink(),
			)
			.display(),
		);
		// What it is, in a word; a hurt unit says how much instead.
		let (word, ink) = if look.damage > 0 {
			(format!("{} damage", look.damage), theme::danger_ink())
		} else {
			(Self::word(card), arbiter_x_kit_card::theme::ink_tag())
		};
		Self::sacrifice(canvas, rect, card.sacrifice, scale);
		self.text.draw(
			canvas,
			&word.to_uppercase(),
			Rect::from_xywh(
				rect.left + 6.0 * scale,
				rect.top + 126.0 * scale,
				rect.width() - 12.0 * scale,
				20.0 * scale,
			),
			Look::new(theme::TYPE_LABEL * 1.2 * scale, ink)
				.bold()
				.center(),
		);
		self.text.draw(
			canvas,
			if card.spell { "Spell" } else { "Unit" },
			Rect::from_xywh(
				rect.left + 6.0 * scale,
				rect.top + 148.0 * scale,
				rect.width() - 12.0 * scale,
				18.0 * scale,
			),
			Look::new(
				arbiter_x_kit_card::sizes::TYPE_CARD_TEXT * scale,
				theme::ink_muted(),
			)
			.center(),
		);
		canvas.draw_rrect(
			shape,
			&stroke(theme::line_button(), arbiter_x_kit_card::sizes::CARD_EDGE_W),
		);
	}

	/// What a card does, in a word or two.
	fn word(card: &Card) -> String {
		let word = match card.effect {
			Some(cards::Effect::Damage { aim, .. }) if card.spell => match aim {
				Aim::Unit => "To a unit",
				Aim::Player => "To the player",
				Aim::Any => "To any",
			},
			Some(cards::Effect::Damage { amount, .. }) => return format!("Enter: {amount} damage"),
			Some(cards::Effect::Draw(_)) if card.spell => "Draw",
			Some(cards::Effect::Draw(count)) => return format!("Enter: draw {count}"),
			Some(cards::Effect::Heal(amount)) => return format!("Enter: +{amount} life"),
			None if card.guard => "Guard",
			None if card.swift => "Swift",
			None => "Strength",
		};
		word.to_string()
	}

	/// A card's Sacrifice, under its cost: one cracked Energy disc for each Energy its player's
	/// maximum loses.
	fn sacrifice(canvas: &Canvas, rect: Rect, lost: u8, scale: f32) {
		let radius = 8.0 * scale;
		for index in 0..lost {
			let disc = Point::new(
				rect.left + 18.0 * scale,
				rect.top + (42.0 + 19.0 * f32::from(index)) * scale,
			);
			canvas.draw_circle(disc, radius + 1.5 * scale, &fill(theme::table()));
			canvas.draw_circle(disc, radius, &fill(theme::danger_ink()));
			let at = |x: f32, y: f32| Point::new(disc.x + x * radius, disc.y + y * radius);
			let crack = skia_safe::Path::polygon(
				&[
					at(0.35, -1.2),
					at(-0.3, -0.25),
					at(0.35, 0.2),
					at(-0.3, 1.2),
				],
				false,
				None,
				None,
			);
			canvas.draw_path(&crack, &stroke(theme::table(), 2.0 * scale));
		}
	}

	/// A card's back: every card of the game has the same.
	fn back(canvas: &Canvas, rect: Rect) {
		let scale = rect.width() / arbiter_x_kit_card::sizes::CARD_HAND_W;
		let radius = arbiter_x_kit_card::sizes::RADIUS_CARD_HAND * scale;
		let shape = rounded(rect, radius);
		shadow(canvas, shape, 6.0, 3.0, 0.3);
		canvas.draw_rrect(shape, &fill(arbiter_x_kit_card::theme::CARD_GROUND_NEUTRAL));
		let inner = rect.with_inset((7.0 * scale, 7.0 * scale));
		canvas.draw_rrect(
			rounded(inner, radius * 0.6),
			&stroke(theme::line_button(), theme::LINE_HAIR_W),
		);
		// The lantern: a light in its ring.
		canvas.draw_circle(
			rect.center(),
			16.0 * scale,
			&stroke(theme::line_button(), theme::LINE_HAIR_W),
		);
		canvas.draw_circle(rect.center(), 5.0 * scale, &fill(theme::ink_muted()));
		canvas.draw_rrect(
			shape,
			&stroke(theme::line_button(), arbiter_x_kit_card::sizes::CARD_EDGE_W),
		);
	}

	/// A Shield's shape in a rect.
	fn shield(rect: Rect) -> skia_safe::Path {
		let waist = rect.top + rect.height() * 0.55;
		skia_safe::Path::polygon(
			&[
				Point::new(rect.left, rect.top),
				Point::new(rect.right, rect.top),
				Point::new(rect.right, waist),
				Point::new(rect.center_x(), rect.bottom),
				Point::new(rect.left, waist),
			],
			true,
			None,
			None,
		)
	}

	/// A card in full, as one line.
	fn describe(card: &Card) -> String {
		let mut line = format!("{} · {} Energy", card.name, card.cost);
		if !card.spell {
			line.push_str(&format!(" · Strength {}", card.strength));
		}
		if !card.text.is_empty() {
			line.push_str(" · ");
			line.push_str(&card.text);
		}
		line
	}

	/// What the line above the hand says: the card under the pointer, else what to do.
	fn hint(&self) -> String {
		let state = self.engine.state();
		let shown = match self.hover {
			Some(Hit::Card(id) | Hit::Unit(id)) => self.kind_of(id),
			Some(Hit::Discard(player)) => state.seat(player).discard.last().map(|card| card.kind),
			Some(Hit::Face(player)) => {
				let seat = state.seat(player);
				return format!(
					"{} · {} life · {} Shields: the first damage of a turn breaks one, and none \
					 is taken that turn.",
					if player == ME { "You" } else { "The bot" },
					seat.life.max(0),
					seat.shields
				);
			}
			None => None,
		};
		if let Some(kind) = shown {
			return Self::describe(self.card_of(kind));
		}
		let held = self.held.as_ref().and_then(|(id, hold)| {
			let kind = self.kind_of(*id)?;
			Some((&self.card_of(kind).name, hold))
		});
		match held {
			Some((name, hold)) if !hold.aim => format!("Drop {name} on your field."),
			Some((name, hold)) => match hold.targets.first().map(|drop| drop.what) {
				Some(Choice::Attack { .. }) => format!("Choose what {name} attacks."),
				_ => format!("Choose a target for {name}."),
			},
			None if self.my_turn() => {
				"Drag a card to your field or onto what it aims at, a unit onto what it attacks."
					.into()
			}
			None => "The bot is playing…".into(),
		}
	}

	/// A player's plate: the name, life, Shields, Energy, and the cards where no pile shows
	/// them. It is the player as a target.
	fn plate(&self, canvas: &Canvas, rect: Rect, player: PlayerId, seat: &SeatView, piles: bool) {
		ui::panel(canvas, rect, false);
		self.hits.add(rect, Hit::Face(player));
		let compact = is_compact(self.width);
		let turn = self.engine.state().turn == player;
		let mut left = rect.left + 8.0;
		if !compact {
			self.text.label(
				canvas,
				if player == ME { "You" } else { "Bot" },
				rect.left + 14.0,
				rect.center_y() + 4.0,
				theme::TYPE_LABEL * 1.2,
				if turn {
					theme::ink()
				} else {
					theme::ink_muted()
				},
			);
			left += 40.0;
		}
		// Life, in a Shield's outline the turn one broke: no damage is taken.
		let life = Rect::from_xywh(left, rect.top, 50.0, rect.height());
		if seat.shielded {
			canvas.draw_path(
				&Self::shield(life.with_inset((3.0, 4.0))),
				&stroke(theme::good(), 1.5),
			);
		}
		self.text.draw(
			canvas,
			&seat.life.max(0).to_string(),
			life,
			Look::new(
				theme::TEXT_DISPLAY,
				if turn || compact {
					theme::ink()
				} else {
					theme::ink_card()
				},
			)
			.display()
			.center(),
		);
		left = life.right + 6.0;
		for index in 0..SHIELDS {
			let pip = Self::shield(Rect::from_xywh(left, rect.center_y() - 9.0, 14.0, 18.0));
			if index < seat.shields {
				canvas.draw_path(&pip, &fill(theme::ink_card()));
			} else {
				canvas.draw_path(&pip, &stroke(theme::line_button(), theme::LINE_HAIR_W));
			}
			left += 18.0;
		}
		let (energy, most, deck) = (seat.energy, seat.energy_max, seat.deck);
		let stats = match (compact, piles) {
			(true, _) => format!("E {energy}/{most}  D {deck}"),
			(false, true) => format!("Energy {energy}/{most}"),
			(false, false) => format!(
				"Energy {energy}/{most}   Deck {deck}   Discard {}",
				seat.discard.len()
			),
		};
		self.text.draw(
			canvas,
			&stats,
			Rect::from_ltrb(left + 8.0, rect.top, rect.right - 8.0, rect.bottom),
			Look::new(
				if compact {
					theme::TEXT_NOTE
				} else {
					theme::TEXT_BODY
				},
				theme::ink_card(),
			),
		);
	}

	/// A player's deck and discard pile: a back and the top card, each with its count.
	fn draw_piles(&self, canvas: &Canvas, piles: [Rect; 2], player: PlayerId, seat: &SeatView) {
		let [deck, discard] = piles;
		let radius = arbiter_x_kit_card::sizes::RADIUS_CARD_SMALL;
		for (rect, name) in [(deck, "Deck"), (discard, "Discard")] {
			canvas.draw_rrect(
				rounded(rect, radius),
				&stroke(arbiter_x_kit_card::theme::line_mat(), theme::LINE_HAIR_W),
			);
			self.text.draw(
				canvas,
				name,
				rect,
				Look::new(theme::TEXT_XS, theme::ink_disabled()).center(),
			);
		}
		let count = |rect: Rect, cards: usize| {
			arbiter_x_kit_card::marks::medallion(
				&self.text,
				canvas,
				Point::new(rect.center_x(), rect.bottom - 2.0),
				12.0,
				&cards.to_string(),
			);
		};
		if arbiter_x_kit_card::piles::stack(canvas, deck, seat.deck, (0.0, 3.0), Self::back) {
			count(deck, seat.deck);
		}
		if let Some(top) = seat.discard.last() {
			let look = Shown {
				hover: self.hover == Some(Hit::Discard(player)),
				..Shown::default()
			};
			self.card(canvas, discard, top.kind, look);
			count(discard, seat.discard.len());
			self.hits.add(discard, Hit::Discard(player));
		}
	}

	fn field(&self, canvas: &Canvas, hand: &Hand<ObjectId>, mat: Rect, top: f32, units: &[Unit]) {
		canvas.draw_rrect(
			rounded(mat, arbiter_x_kit_card::sizes::RADIUS_MAT),
			&fill(arbiter_x_kit_card::theme::mat()),
		);
		canvas.draw_rrect(
			rounded(mat, arbiter_x_kit_card::sizes::RADIUS_MAT),
			&stroke(arbiter_x_kit_card::theme::line_mat(), theme::LINE_HAIR_W),
		);
		let legal = self.legal();
		for (unit, rect) in units.iter().zip(self.row(units.len(), top)) {
			let id = unit.card.id;
			let attacks = legal
				.iter()
				.any(|choice| matches!(choice, Choice::Attack { unit, .. } if *unit == id));
			let look = Shown {
				damage: unit.damage,
				act: attacks && self.held.is_none(),
				hover: self.hover == Some(Hit::Unit(id)),
				spent: !unit.ready,
			};
			self.card_at(canvas, hand, id, rect, unit.card.kind, look);
			self.hits.add(rect, Hit::Unit(id));
		}
	}

	fn game_over(&self, ui: &Ui<Button>, winner: PlayerId) {
		// Nothing under the dim answers the pointer: only the panel's buttons, added below.
		self.hits.clear();
		let buttons = [
			(Button::Again, "Play again", ui::Style::Primary),
			(Button::Quit, "Quit", ui::Style::Ghost),
		];
		let sheet = sheet::end(Rect::from_wh(self.width, HEIGHT), 56.0, buttons.len());
		let title = if winner == ME {
			"You win"
		} else {
			"The bot wins"
		};
		sheet.draw(ui, title, theme::ink(), None);
		let loser = if winner == ME { "The bot" } else { "You" };
		let why = match self.ended {
			Some(End::EmptyDeck) => format!("{loser} had no card left to draw."),
			Some(End::Conceded) => format!("{loser} gave up."),
			_ => format!("{loser} ran out of life."),
		};
		let look = Look::new(theme::TEXT_LEAD, theme::ink_muted());
		sheet.line(ui, 0, &why, look);
		for ((hit, label, style), button) in buttons.into_iter().zip(&sheet.buttons) {
			ui.button(*button, label, style, hit);
		}
	}

	fn paint(&self, canvas: &Canvas) {
		self.hits.clear();
		self.input.begin();
		let kit = Ui::new(canvas, &self.text, &self.input, self.frame);
		let view = self.engine.view(Viewer::Player(ME));
		let compact = is_compact(self.width);
		ui::background(&self.text, canvas, self.frame);
		let rows = self.rows();
		let Rows {
			peek,
			top,
			plate_h,
			side,
			band,
			band_h,
			hint,
			hint_h,
			hand,
			..
		} = rows;

		// ============
		//  The plates
		for player in [BOT, ME] {
			let piles = self.piles(&rows, player).is_some();
			let seat = &view.seats[player.index()];
			self.plate(canvas, self.plate_rect(&rows, player), player, seat, piles);
		}
		let small = theme::BUTTON_SECONDARY_H;
		let quit = Rect::from_xywh(
			self.width - MARGIN - 64.0,
			top + (plate_h - small) / 2.0,
			64.0,
			small,
		);
		kit.button(quit, "Quit", ui::Style::Ghost, Button::Quit);
		let level = Rect::from_ltrb(
			self.width - MARGIN - side + 8.0,
			quit.top,
			quit.left - 8.0,
			quit.bottom,
		);
		let label = match (self.hard, compact) {
			(true, false) => "Bot: hard",
			(false, false) => "Bot: easy",
			(true, true) => "Hard",
			(false, true) => "Easy",
		};
		kit.button(level, label, ui::Style::Normal, Button::Level);

		// ============
		//  The fields
		let shown = self.hand_look(&rows, compact);
		for (player, top) in [(BOT, rows.bot_field), (ME, rows.my_field)] {
			let units = &view.seats[player.index()].field;
			let mat = self.mat(&rows, player);
			self.field(canvas, &shown, mat, top, units);
			if let Some(piles) = self.piles(&rows, player) {
				self.draw_piles(canvas, piles, player, &view.seats[player.index()]);
			}
		}

		// ============
		//  The bot's hand
		let theirs = &view.seats[BOT.index()].hand;
		canvas.save();
		canvas.clip_rect(
			Rect::from_xywh(0.0, self.safe.0, self.width, peek),
			None,
			None,
		);
		for (card, rest) in theirs.iter().zip(self.their_hand(&rows, theirs.len())) {
			let spot = Spot::Card(card.id);
			let (rect, alpha) = (self.stage.rect(spot, rest), self.stage.alpha(spot));
			if alpha < 1.0 {
				canvas.save_layer_alpha_f(rect.with_outset((30.0, 30.0)), alpha);
			}
			Self::back(canvas, rect);
			if alpha < 1.0 {
				canvas.restore();
			}
		}
		canvas.restore();

		// ============
		//  The log and End turn
		let end_w = if compact { 120.0 } else { 170.0 };
		let end = Rect::from_xywh(
			self.width - MARGIN - end_w,
			band + (band_h - theme::BUTTON_PRIMARY_H) / 2.0,
			end_w,
			theme::BUTTON_PRIMARY_H,
		);
		let over = self.over().is_some();
		kit.disable(!self.my_turn() || over);
		kit.button(end, "End turn", ui::Style::Stop, Button::EndTurn);
		kit.disable(false);
		let line_h = band_h / LOG_LINES as f32;
		let from = LOG_LINES - self.log.len().min(LOG_LINES);
		for (index, line) in self.log.iter().enumerate() {
			let last = index + 1 == self.log.len();
			self.text.draw(
				canvas,
				line,
				Rect::from_ltrb(
					MARGIN + 8.0,
					band + (from + index) as f32 * line_h,
					end.left - 12.0,
					band + (from + index + 1) as f32 * line_h,
				),
				Look::new(
					theme::TEXT_BODY,
					if last {
						theme::ink()
					} else {
						theme::ink_muted()
					},
				)
				.weight(last),
			);
		}

		// ============
		//  The hint and the hand
		self.text.draw(
			canvas,
			&self.hint(),
			Rect::from_xywh(MARGIN, hint, self.width - 2.0 * MARGIN, hint_h),
			Look::new(theme::TEXT_BODY, theme::ink_card()).center(),
		);
		let legal = self.legal();
		let cards = &view.seats[ME.index()].hand;
		let slots: Vec<(usize, Rect)> = self
			.row(cards.len(), hand)
			.into_iter()
			.enumerate()
			.collect();
		for &(index, rect) in shown.order(&slots, |(index, _)| cards[*index].id) {
			let card = &cards[index];
			let Some(kind) = card.kind else { continue };
			let id = card.id;
			let playable = legal
				.iter()
				.any(|choice| matches!(choice, Choice::Play { card, .. } if *card == id));
			let look = Shown {
				act: playable && self.held.is_none(),
				hover: self.hover == Some(Hit::Card(id)),
				..Shown::default()
			};
			let pose = shown.pose(id, index, cards.len());
			canvas.save();
			hand::turn(canvas, rect, pose);
			if pose == Pose::Lifted && !self.stage.waiting(Spot::Card(id)) {
				hand::lifted_shadow(canvas, self.stage.rect(Spot::Card(id), rect));
			}
			self.card_at(canvas, &shown, id, rect, kind, look);
			canvas.restore();
			self.hits.add(rect, Hit::Card(id));
		}
		self.draw_fx(canvas);
		self.draw_held(canvas);
		if let Some(winner) = self.over() {
			self.game_over(&kit, winner);
		}
	}
}

/// The example game from the desktop's command line:
/// `[SEED] [--bot easy|hard] [--after N]`. A screenshot (`arbiter_x_table::shot`) is taken after
/// N of the player's decisions, which the bot answers.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn desktop_main(mut args: Vec<String>) -> Result<(), String> {
	let mut seed = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map_or(1, |elapsed| elapsed.as_secs() % 10_000);
	let shot = arbiter_x_table::shot::take(&mut args)?;
	let (mut after, mut hard) = (0usize, true);
	let mut rest = args.iter();
	while let Some(arg) = rest.next() {
		match arg.as_str() {
			"--after" => {
				after = rest
					.next()
					.and_then(|value| value.parse().ok())
					.ok_or("--after N")?;
			}
			"--bot" => {
				hard = match rest.next().map(String::as_str) {
					Some("hard") => true,
					Some("easy") => false,
					_ => return Err("--bot easy|hard".into()),
				};
			}
			other => {
				seed = other
					.parse()
					.map_err(|_| format!("unknown argument `{other}`"))?;
			}
		}
	}
	// A screenshot is the same for everyone: it reads none of the player's packs.
	let user_dir = shot.is_none().then(arbiter_x_table::user_dir).flatten();
	let mut table = Table::new(found(user_dir.as_deref())?, seed);
	table.hard = hard;
	table.new_bot();
	let Some(shot) = shot else {
		return arbiter_x_table::desktop::run_window(true, move || {
			Ok(Box::new(table) as Box<dyn Client>)
		});
	};
	table.still = true;
	let mut stand_in = bot(table.engine.rules(), HARD, seed + 1);
	for _ in 0..after {
		while table.bot_plays() {}
		if !table.my_turn() {
			break;
		}
		let view = table.engine.view(Viewer::Player(ME));
		let legal = table.legal();
		let engine = &table.engine;
		let index = stand_in.decide_with(&view, &legal, &|seed| engine.imagine(ME, seed));
		table.apply(ME, legal[index]);
	}
	while table.bot_plays() {}
	shot.write(&mut table)
}

impl Client for Table {
	fn quit(&self) -> bool {
		self.quit
	}

	fn close(&mut self) {
		self.quit = true;
	}

	fn fullscreen(&self) -> bool {
		self.fullscreen
	}

	fn toggle_fullscreen(&mut self) {
		self.fullscreen = !self.fullscreen;
	}

	fn set_size(&mut self, width: f32, _height: f32) {
		if width != self.width {
			self.width = width;
			self.frame = Rect::from_wh(width, HEIGHT);
			self.text.forget_layers();
		}
	}

	fn set_frame(&mut self, frame: Rect, safe: (f32, f32)) {
		self.frame = frame;
		self.safe = safe;
	}

	fn tick(&mut self) -> bool {
		let changed = self.bot_plays() | self.input.tick();
		self.stage.tick();
		// The frame after the last motion draws the table at rest.
		let moving = self.stage.animating();
		let ended = self.moving && !moving;
		self.moving = moving;
		changed || ended
	}

	fn draw(&self, canvas: &Canvas) {
		self.paint(canvas);
	}

	fn animating(&self) -> bool {
		// The bot's next answer is due, or something moves: frames go on.
		matches!(self.engine.pending(), Pending::Awaiting { player, .. } if *player == BOT)
			|| self.moving
			|| self.stage.animating()
			|| self.input.animating()
			|| self.held.as_ref().is_some_and(|(_, hold)| hold.active)
	}

	fn ambient_only(&self) -> bool {
		false
	}

	fn release_memory(&mut self) {
		self.text.forget_layers();
	}

	fn set_resizing(&mut self, on: bool) {
		self.text.set_passing(on);
	}

	fn mouse_moved(&mut self) {
		self.touch = false;
		self.input.touch = false;
	}

	fn pointer_moved(&mut self, x: f32, y: f32) -> bool {
		let point = Point::new(x, y);
		if let Some((_, hold)) = &mut self.held {
			hold.move_to(point);
			if hold.active {
				// A card held over a button does not light it.
				self.hover = None;
				self.input.gone();
				return true;
			}
		}
		let lit = self.input.moved(point);
		let hover = self.hits.at(point);
		let changed = hover != self.hover;
		self.hover = hover;
		changed || lit
	}

	fn pointer_gone(&mut self) {
		self.hover = None;
		self.input.gone();
	}

	fn pointer_canceled(&mut self) {
		self.held = None;
		self.hover = None;
		self.input.cancel_press();
		self.input.gone();
	}

	fn touched(&mut self, x: f32, y: f32) {
		self.touch = true;
		self.input.touch = true;
		self.hover = self.hits.at(Point::new(x, y));
		self.pressed(x, y);
	}

	fn pressed(&mut self, x: f32, y: f32) {
		let point = Point::new(x, y);
		// A card picked up by a tap: this press puts it on the drop under it, or back.
		if let Some((_, hold)) = self.held.take_if(|(_, hold)| hold.tapped) {
			if let Some(target) = hold.target_at(point) {
				self.apply(ME, target.what);
			}
			return;
		}
		self.input.press(point);
		self.held = self.hits.at(point).and_then(|hit| self.pick_up(hit, point));
	}

	fn released(&mut self, x: f32, y: f32) {
		let point = Point::new(x, y);
		// The button the press began on and ends on.
		let clicked = self.input.release(point);
		match self.held.take() {
			// Let go after a drag: dropped there.
			Some((id, hold)) if hold.active => self.drop(id, &hold, point),
			// Let go where it was pressed: picked up, its drops lit, for the next press.
			Some((id, mut hold)) => {
				hold.tap();
				self.held = Some((id, hold));
			}
			None => {
				if let Some(button) = clicked {
					self.act(button);
				}
			}
		}
	}

	fn right_click(&mut self, _x: f32, _y: f32) {
		self.held = None;
	}

	fn touch(&self) -> bool {
		self.touch
	}

	fn escape(&mut self) {
		self.held = None;
	}

	fn at_home(&self) -> bool {
		self.held.is_none()
	}

	fn key(&mut self, key: Key) -> bool {
		match key {
			Key::Confirm if self.over().is_some() => self.again(),
			Key::Confirm if self.my_turn() => self.apply(ME, Choice::EndTurn),
			_ => return false,
		}
		true
	}

	fn add_art(&mut self, _bytes: Vec<u8>) -> Result<usize, String> {
		// The example's cards are drawn, not pictured.
		Ok(0)
	}
}

// The tests link no program: they hold this game.
#[cfg(test)]
arbiter_x_table::games!(ENTRY);

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
	use super::*;

	impl Table {
		/// A press and a release at a point of the table as it is drawn.
		fn tap(&mut self, point: Point) {
			self.pressed(point.x, point.y);
			self.released(point.x, point.y);
		}

		fn spot(&mut self, hit: Hit) -> Point {
			arbiter_x_table::shot_png(self, 1600, 900, (0.0, 0.0));
			let rect = self.hits.rect_of(&hit).expect("on screen");
			// The left edge: a hand card under its neighbor still shows there.
			Point::new(rect.left + 4.0, rect.center_y())
		}

		/// The middle of a button, as it is drawn.
		fn button(&mut self, button: Button) -> Point {
			arbiter_x_table::shot_png(self, 1600, 900, (0.0, 0.0));
			self.input.rect_of(&button).expect("on screen").center()
		}

		fn spot_of(&mut self, target: Target) -> Point {
			self.spot(match target {
				Target::Unit(id) => Hit::Unit(id),
				Target::Player(player) => Hit::Face(player),
			})
		}

		/// The middle of the player's field, where no unit stands yet.
		fn my_field(&self) -> Point {
			let mat = self.mat(&self.rows(), ME);
			Point::new(mat.right - 20.0, mat.center_y())
		}

		/// A card or unit dragged to a point.
		fn drag(&mut self, hit: Hit, to: Point) {
			let from = self.spot(hit);
			self.pressed(from.x, from.y);
			assert!(self.held.is_some(), "nothing to pick up at {hit:?}");
			self.pointer_moved((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
			self.pointer_moved(to.x, to.y);
			arbiter_x_table::shot_png(self, 1600, 900, (0.0, 0.0));
			self.released(to.x, to.y);
		}
	}

	/// A browser's Back leaves the page from the table, the only screen, and first lets go of
	/// a card that is held.
	#[test]
	fn a_browsers_back_leaves_unless_a_card_is_held() {
		let mut table = Table::new(LanternDuel::here(), 3);
		table.still = true;
		assert!(table.at_home());
		while !table.my_turn() {
			table.tick();
		}
		let hand: Vec<ObjectId> = (table.engine.state().seat(ME).hand.iter())
			.map(|card| card.id)
			.collect();
		for card in hand {
			let from = table.spot(Hit::Card(card));
			table.pressed(from.x, from.y);
			if table.held.is_some() {
				break;
			}
			table.released(from.x, from.y);
		}
		assert!(table.held.is_some(), "a card can be played");
		assert!(!table.at_home());
		table.escape();
		assert!(table.at_home());
	}

	/// Whole games by the pointer only: every answer the rules list can be given on the
	/// table, by a drag one game and by taps the next, and the phone's shape draws.
	#[test]
	fn games_play_by_drags_and_taps() {
		let mut table = Table::new(LanternDuel::here(), 3);
		table.still = true;
		let mut stand_in = bot(table.engine.rules(), EASY, 5);
		for game in 0..4 {
			let taps = game % 2 == 1;
			let mut answers = 0;
			while table.over().is_none() {
				while table.tick() {}
				if !table.my_turn() {
					continue;
				}
				let view = table.engine.view(Viewer::Player(ME));
				let legal = table.legal();
				let before = table.engine.journal().len();
				let (hit, to) = match legal[stand_in.decide(&view, &legal)] {
					Choice::Play { card, target } => (
						Hit::Card(card),
						match target {
							Some(target) => table.spot_of(target),
							None => table.my_field(),
						},
					),
					Choice::Attack { unit, target } => (Hit::Unit(unit), table.spot_of(target)),
					Choice::EndTurn => {
						let end = table.button(Button::EndTurn);
						table.tap(end);
						assert_eq!(table.engine.journal().len(), before + 1);
						continue;
					}
				};
				if taps {
					let from = table.spot(hit);
					table.tap(from);
					assert!(table.held.as_ref().is_some_and(|(_, hold)| hold.tapped));
					arbiter_x_table::shot_png(&mut table, 390, 844, (0.0, 0.0));
					let to = match hit {
						Hit::Card(_) | Hit::Unit(_) => to,
						_ => unreachable!(),
					};
					table.pressed(to.x, to.y);
					table.released(to.x, to.y);
				} else {
					table.drag(hit, to);
				}
				assert_eq!(table.engine.journal().len(), before + 1, "nothing was sent");
				assert!(table.held.is_none());
				answers += 1;
				assert!(answers < 2_000, "the game does not end");
			}
			arbiter_x_table::shot_png(&mut table, 390, 844, (0.0, 0.0));
			let again = table.button(Button::Again);
			table.tap(again);
			assert!(table.over().is_none());
		}
	}

	/// A card let go nowhere goes back, and what happens is shown: cards glide, damage rises.
	#[test]
	fn a_change_is_animated() {
		let mut table = Table::new(LanternDuel::here(), 3);
		let playable = table
			.legal()
			.into_iter()
			.find_map(|choice| match choice {
				Choice::Play { card, .. } => Some(card),
				_ => None,
			})
			.expect("a card to play on the first turn");
		table.drag(Hit::Card(playable), Point::new(800.0, 5.0));
		assert_eq!(
			table.engine.journal().len(),
			0,
			"dropped nowhere: nothing is sent"
		);
		assert!(table.stage.moves.animating(), "it glides back");
		// The first legal play with a target, else any play: the table then moves.
		let choice = table
			.legal()
			.into_iter()
			.find(|choice| {
				matches!(
					choice,
					Choice::Play {
						target: Some(_),
						..
					}
				)
			})
			.or_else(|| {
				table
					.legal()
					.into_iter()
					.find(|choice| *choice != Choice::EndTurn)
			})
			.expect("a play");
		table.apply(ME, choice);
		assert!(table.animating());
		if matches!(
			choice,
			Choice::Play {
				target: Some(_),
				..
			}
		) {
			assert!(
				table
					.stage
					.fx
					.iter()
					.any(|fx| matches!(fx.effect, Effect::Damage(2)))
			);
			assert!(
				table
					.stage
					.fx
					.iter()
					.any(|fx| matches!(fx.effect, Effect::Aim(_)))
			);
		}
	}

	/// The card drawn at the start of a turn flies from the deck and is not in the hand
	/// until it lands; the turn is stamped on the player's field.
	#[test]
	fn a_card_drawn_flies_to_the_hand() {
		let mut table = Table::new(LanternDuel::here(), 3);
		table.apply(ME, Choice::EndTurn);
		while !table.my_turn() && table.over().is_none() {
			table.last_move -= BOT_PACE;
			table.bot_plays();
		}
		assert!(table.over().is_none());
		let flights = table
			.stage
			.fx
			.iter()
			.filter(|fx| matches!(fx.effect, Effect::Fly(..)))
			.count();
		assert_eq!(flights, 1, "one card drawn");
		assert!(
			table
				.stage
				.fx
				.iter()
				.any(|fx| matches!(fx.effect, Effect::Stamp("Your turn")))
		);
		let hand = &table.engine.state().seat(ME).hand;
		let drawn = hand.last().expect("a hand").id;
		assert!(
			table.stage.waiting(Spot::Card(drawn)),
			"it is not drawn in the hand yet"
		);
		assert!(
			table.stage.moves.progress(Spot::Card(drawn)).is_none(),
			"the flight is how it comes: it does not fade in too"
		);
		table.stage.age(arbiter_x_kit_card::fx::FLY_TIME);
		assert!(!table.stage.waiting(Spot::Card(drawn)), "it has landed");
	}
}
