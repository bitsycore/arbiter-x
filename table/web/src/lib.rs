//! AxTable in a browser, with Lantern Duel: the module exports the client's `WebApp` (and
//! its start function), which `main.js` drives from the page. On any other system this crate
//! is empty.

#![cfg(target_arch = "wasm32")]

pub use arbiter_x_table::web::*;

arbiter_x_table::games!(arbiter_x_table_lantern::ENTRY);
