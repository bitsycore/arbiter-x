# AxTable: design

The rules every table of AxTable follows: the look, how a table lets a player act, what a
frame may cost, sound. Keep them when adding anything. A game's own screens and the
decisions taken while playing it are in that game's documents. How the client is built:
[CODE.md](CODE.md); its platforms: [PLATFORMS.md](PLATFORMS.md). A4, American English.

Contents:

1. [The look](#1-the-look)
2. [A table](#2-a-table)
3. [Code decisions](#3-code-decisions)
4. [Sound](#4-sound)

## 1. The look

The default theme is "Midnight gold" (the owner's choice of 2026-12-23): surfaces of a deep
night blue, ivory text, one gold accent, frames of a duller gold. A game may have its own
(`Entry::theme`): a `arbiter_x_kit::theme::Theme`, a constant of its crate that names what differs
(`..MIDNIGHT_GOLD` for the rest), set as the game opens. Lantern Duel's is "Fireside"
(planks of dark wood, copper frames, one ember accent, cards of parchment). The rules below hold for every theme:
one accent, a duller frame, ivory ink. Panels are plaques (`ui::panel`:
a frame and a fainter line inside it), one choice among a few is a row of segments on a sunk
track (`ui::segment`), a page's views are tabs on a rail (`ui::tab`), filters are chips.

- One dark table, lit at its center, with a fine grain and darker corners.
- Surfaces have depth, drawn in code, the light from above everywhere: a raised one
  (`ui::raised`: panels, filled buttons, sheets) is lighter at its top and catches a line of
  light inside its top edge, a shade inside its bottom one; a sunk one (`ui::well`) is shaded
  under its top edge; a filled button stands on a lip and sinks onto it when pressed. What
  floats over the table (accent panels, sheets) casts a shadow and wears the frame. The
  values are the theme's "Materials". No glow but the accent's.
- What a theme is made of is its `material` (`theme::Material`, `PLAQUE` by default), beside
  its colors: corners round or cut (`Corners`: which ones, how much), a panel's border
  (`Border`: a plaque, or a thin line with thick marks in the corners), how raised a surface
  is (`raise_light`, `raise_shade`, `bevel`, all 0 for a flat look), a button's lip, how far
  the accent's glow reaches, and the table's ground: grain, a grid, scanlines, and a shader of
  the theme's own in SkSL (`shader`, drawn once and kept; a theme's test compiles it with
  `ui::ground_shader`). `display` is the face of titles: the serif, or the text face in
  capitals. Shapes follow the corners because they are drawn with `draw::shape`, `draw::clip`
  and `draw::clip_out`, never `Canvas::draw_rrect`. A printed card is round in every theme, as
  its picture is: what draws one, its light and its marks is inside `draw::round`.
- The frame's metal is a duller gold than the accent (`theme::frame()`): it never says "you
  can act here".
- One gold accent (`theme::accent()`), only for "you can act here": a playable card's mark
  (`ui::act_ring`: a gold line on the card's edge and a tight halo outside it), a legal drop
  (dashed, solid under the pointer), the one primary button. What is picked takes the same
  line in ivory (`ui::pick_ring`); a hovered card that can't be acted on gets a faint ivory
  halo (`ui::hover_glow`). Selection is ivory; hover is `theme::hover_fill()`.
- Cards carry the color; the screens around them do not. Every card's edge is the same faint
  ivory line.
- No player colors: a filled dot is yours, an outline theirs or open.
- Faces: Fraunces semibold for titles and card names, Inter for the rest; both built in
  (`table/kit/assets/fonts/`, OFL).
- Colors and sizes come from a theme only: the kit's `theme.rs` for what any screen uses
  (its colors are read from the theme in use, `theme::ink()`; its sizes are constants),
  `arbiter_x_kit_card::theme` and `arbiter_x_kit_card::sizes` for what a card table adds, a game's own `theme.rs`
  and `sizes.rs` for what only it has. Text sizes come from the type scale (`TEXT_XS` to
  `TEXT_HERO`) and text is drawn with a named look (`theme::look`).
- Shared elements come from the kit's `ui` (panels, wells, buttons, chips, text fields,
  tooltips, banners, `sheet`, `section`, `rule`, `dashed`, `glass_chip`, `count_pill`,
  `slider`, `act_ring`). A new element that two screens need goes there first; what any card
  game would want on a table goes in the card layer; only what is one game's stays in its
  client ([CODE.md](CODE.md), section 2).

## 2. A table

Asked or approved by the owner while playing, most of it on a phone. A game's table keeps
these, and lists its own decisions beside them.

- **Two ways to act, no more.** A card action is a drag onto the table; everything else is
  a tap on a button. When more room is needed a dialog or a popup opens, never a new screen.
- **Every legal choice can be reached.** The engine lists the legal answers; each one has a
  place on the table or a button. The client never decides what is legal.
- **Gold means "you can act here"** and nothing else. What only opens something to look at
  glows ivory.
- **Little text; icons and arrows first.** Questions are short, never the rules text.
  Prompts, toasts and labels are a few words.
- **Motion tells what happened.** A card that changes place glides or flies there
  (`arbiter_x_kit_card::moves`, `arbiter_x_kit_card::fx`); nothing jumps.
- **Every small card opens** to a large view.
- **Nothing is lost.** A running game is saved after every change and taken up again at the
  next start.
- **No teaching** (2026-12-23): no tutorial, no first-game guide, no coach at the table.

## 3. Code decisions

- Nothing costly per frame: what is laid out, measured or filtered is kept until what it
  depends on changes. Caches are bounded, smaller on a phone or tablet (`platform::PHONE`),
  and emptied on the system's low memory event and when the app goes to the background.
- Errors leave a trace on every build: `note` lines, errors and panics also go to
  `AxTable.log` in the player's folder (past 512 KB it becomes `AxTable.log.1` and a new one
  starts; not for `--shot`), and a fatal error or a panic shows a system message box when no
  terminal shows stderr (the windowed Windows program, the macOS app opened from the Finder,
  a phone) (`logfile.rs`).
- Generic layout lives in the toolkit (`arbiter_x_kit::layout`).
- One UI code for every theme (decided 2026-12-26): the toolkit is compiled once and reads
  its colors from the theme in use, a `&'static Theme` kept per thread. Each theme is a
  constant, so nothing is built or looked up by name at run time; a read is one load. A
  toolkit generic over its theme would be compiled once a game, against small programs,
  for a cost no frame shows.
- A screen asks for its canvas (`Client::canvas`, asked before every frame). A table asks
  for one height (`design::TABLE`: 900 units, scaled to fit, as a table should), or says
  how much shorter and taller it can be laid out (`design::table(shortest, tallest)`): it
  then bends its height where a bar would stand, taller in a window narrower than its
  least width, shorter (and so larger) in one wider than its most. It may add a low
  layout (`Canvas::low`) for a window lower than a number of density-independent pixels
  (a phone on its side, whatever its resolution): a canvas of fewer units, so everything
  on it is larger. A page (a menu, a list,
  a form) asks for a range (`design::pages(size)`): a unit is a density-independent pixel
  times the player's UI size, so a larger window shows more of the page and a short one
  (a phone on its side) less of it, down to 560 units, never a smaller page; no bar is
  left between the wide and the upright layout. A page lays out from the canvas's width
  and height (`Client::set_size`), never from a constant, and picks its shape from a size
  class (`arbiter_x_kit::place::SizeClass`): a compact width is a phone's (under 600 units), a
  medium one an upright tablet's or a small window's (one column still, with room in a
  row), an expanded one the wide layout (from 1,000 units); a compact height is a window
  shorter than 800 units, where a page scrolls or drops what does not fit.
- A part that only its values change is not made again each frame: a layout in a `Memo`,
  plain drawing in a `Scene`, costly pixels in an image cache (`arbiter_x_kit::memo`,
  `arbiter_x_kit::cache`).

On the CPU path what costs is pixels touched per frame, not shapes. The rules:

- A full-screen gradient is costly: draw it once per window size and keep it as a layer.
- A picture that is drawn often is drawn once at its size on screen and kept
  (`cache::ImageCache`).
- A kept image that is not turned is copied at whole device pixels, one to one: one placed
  between pixels is filtered at every pixel each frame.
- No `save_layer` without bounds for one element: a layer is the size of what it fades
  (`draw::fade` opens one, and none while the thing is fully shown). A blur that repeats is
  kept as a picture (`ui::glow` does). Measure before and after (the gallery's
  `frame_allocations` and the kit's `text_speed`: `cargo test --release ... -- --ignored
  --nocapture`).
- The window waits only for what is left of a 16 ms frame while something moves.

## 4. Sound

Our own or licensed sounds only: none of a publisher's.

One sound, by the owner's decision of 2026-12-25 (more was too much): **the game calls
you**. A game plays it when it starts waiting for its player, and the window's entry blinks
while it is not in front (a browser: the page's title). The recording is HaelDB's, CC0,
10 KB built in (`table/assets/sounds/README.md`), chosen by ear.

How it is made, for the next sound:

- **The kit** (`kit/src/sound.rs`) plays nothing: a `Cue` is a number, `sound::play(cue)`
  asks for it, and the host takes what was asked once a frame (`sound::take`). A frame
  plays a cue once however many asked. `sound::set_level` is the player's volume (0:
  nothing is asked). Its widgets ask for none.
- **The program** (`src/sound.rs`) holds the bank: each cue's recording (`ASKED`) and its
  level. On a desktop or a phone, `sound::Player` plays through SDL's audio (two streams
  on the system's device, opened at the first sound). In a browser, the page plays with
  WebAudio (`hear` in `main.js`): it asks the module what to play each frame
  (`take_sounds`) and for a sound's samples once (`sound_samples`). A sound blinks what
  is not in front (`alert::blink`, the page's `call`).
- **The game** asks at its event, and keeps the player's settings for it (a volume, whether
  it plays only while the window is not in front: each host asks `sound::heard` with whether
  its window is in front).

Sounds are few on purpose: ask the owner before adding one.
