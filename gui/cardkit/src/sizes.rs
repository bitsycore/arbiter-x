//! The sizes of a card table: a card small, in a hand and large, the gaps between cards, the
//! rows they sit in, a hand's fan, a card's corners and type. The table's colors are
//! `crate::theme`; every other color and size is the kit's (`theme`).

/// How far a tray reaches past the cards' row, above and below.
pub const TRAY_PAD: f32 = 6.0;
/// Card edge on the board (domain color) and on large cards.
pub const CARD_EDGE_W: f32 = 1.5;
pub const CARD_GAP: f32 = 10.0;
/// Units, gear and tokens on the board.
pub const CARD_SMALL_W: f32 = 80.0;
pub const CARD_SMALL_H: f32 = 111.5;
pub const CARD_SMALL_ART_H: f32 = 58.5;
/// Cards in your hand.
pub const CARD_HAND_W: f32 = 125.0;
pub const CARD_HAND_H: f32 = 176.5;
pub const CARD_HAND_ART_H: f32 = 80.0;
/// Hand fan: the rotation (degrees) of its last card; the first leans as far the other way.
pub const HAND_FAN_MAX_DEG: f32 = 4.0;
/// The card under the pointer: how far it lifts, and how much it grows.
pub const HOVER_LIFT: f32 = 21.5;
pub const HOVER_SCALE: f32 = 1.06;
/// A card's corner: on the board, in a hand, large.
pub const RADIUS_CARD_SMALL: f32 = 7.5;
pub const RADIUS_CARD_HAND: f32 = 10.0;
pub const RADIUS_CARD_LARGE: f32 = 13.5;
/// A mat's corner, and a keyword tag's.
pub const RADIUS_MAT: f32 = 15.0;
pub const RADIUS_TAG: f32 = 3.5;
/// A card's name in a hand and on the board, and its rules text.
pub const TYPE_CARD_NAME_HAND: f32 = 11.5;
pub const TYPE_CARD_NAME_SMALL: f32 = 9.0;
pub const TYPE_CARD_TEXT: f32 = 9.0;
