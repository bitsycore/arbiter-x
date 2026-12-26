//! arbiter-x-kit: the reusable layer under the graphical client, on Skia, with no game in it.
//!
//! The client draws in *design units*: a fixed design height (900 for AxTable) and a width
//! that follows the window's shape. Everything here works in those units.
//!
//! - [`place`]: where the design area goes in a window, and the window's insets (status and
//!   navigation bars, a camera cutout) handed to the layout as padding.
//! - [`cache`]: an image cache that draws a costly thing once at its size on screen and copies
//!   it at whole device pixels afterward; least recently used images go first.
//! - [`hits`]: clickable rects registered while drawing, looked up on a press, and the
//!   pointer's look over them (`Cursor`).
//! - [`edit`]: a text's caret and selection, the usual keys, undo (`History`), the blink.
//! - [`layout`]: boxes inside a box (centered, equal parts), a box cut piece by piece (`Cut`),
//!   parts of a rect by name (`Area`), boxes that wrap (`Flow`), cells in rows (`Grid`).
//! - [`para`]: text of several lines: wrapped, in runs, measured, read back for a selection.
//! - [`input`]: a screen's input in one place (`Input`): pointer, focus, the focused field,
//!   sliders, scroll areas, menus, toasts, animated values.
//! - [`keys`]: what a key means, in a text and on a screen, the same on every host.
//! - [`widgets`]: `Ui`, what a screen draws through: a widget is one call.
//! - [`scroll`]: a vertical scroll area with wheel easing, drag, fling, fading edges and a
//!   bar that is held.
//! - [`anim`]: easing curves, a spring and frame timing.
//! - [`draw`]: small drawing helpers (fills, strokes, rounded rects, gradients, shadows).
//! - [`time`]: a clock that also works in a browser.
//! - [`theme`]: the Midnight gold look: every color, size and type scale, in one place.
//! - [`fonts`], [`text`]: the theme's faces (shipped with every build) and text in them: a line
//!   that fits a box, measured widths, labels, a cache of drawn layers.
//! - [`ui`]: the shared elements (buttons, panels, tabs, fields, backdrops).
//!
//! A screen written with it keeps an `Input`, draws through a `Ui` (`input.begin()`, the
//! widgets, `ui.finish()`), hands the input the host's events and acts on the hit a
//! `release` returns; costly pieces go through `ImageCache::cached`, motion reads the clock.
//! Under that, the pieces stand alone: place the design area (`place::place`), register
//! hits while drawing (`Hits::add`), look a point up on input (`Hits::at`).

pub mod anim;
pub mod cache;
pub mod draw;
pub mod edit;
pub mod fonts;
pub mod hits;
pub mod input;
pub mod keys;
pub mod layout;
pub mod para;
pub mod place;
pub mod scroll;
pub mod sound;
pub mod text;
pub mod theme;
pub mod time;
pub mod ui;
pub mod widgets;
