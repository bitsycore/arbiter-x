//! The game's look, over the kit's theme: a room of old wood in firelight, brass
//! frames, one flame-orange accent. The colors of the four types of cards, and the sizes of
//! the table.

use arbiter_x_kernel_lantern::cards::Type;
use arbiter_x_kit::draw::rounded;
use arbiter_x_kit::theme::{MIDNIGHT_GOLD, Material, PLAQUE, Theme};
use skia_safe::{Color, RRect, Rect};

/// The ground: planks of walnut, each with its grain, lit from below by the fire.
const PLANKS: &str = "
uniform float2 size;
uniform half4 ground;
uniform half4 light;
uniform half4 accent;

float hash(float2 p) {
	return fract(sin(dot(p, float2(127.1, 311.7))) * 43758.5453);
}

float noise(float2 p) {
	float2 i = floor(p);
	float2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	return mix(
		mix(hash(i), hash(i + float2(1.0, 0.0)), f.x),
		mix(hash(i + float2(0.0, 1.0)), hash(i + float2(1.0, 1.0)), f.x),
		f.y);
}

half4 main(float2 p) {
	float row = floor(p.y / 112.0);
	float y = fract(p.y / 112.0) * 112.0;
	float along = p.x + hash(float2(row, 3.0)) * 900.0;
	float col = floor(along / 640.0);
	float x = fract(along / 640.0) * 640.0;
	float tone = hash(float2(row, col));
	float2 g = float2(along * 0.005 + tone * 40.0, y * 0.05 + tone * 17.0);
	float n = noise(g) * 0.65 + noise(g * float2(3.0, 2.6)) * 0.35;
	float rings = sin(n * 34.0) * 0.5 + 0.5;
	float fine = noise(float2(along * 0.03, p.y * 1.1));
	float lit = 0.22 + 0.34 * tone + 0.3 * n + 0.13 * rings + 0.12 * fine;
	float3 wood = mix(ground.rgb * 0.8, light.rgb, lit);
	float seam = min(min(y, 112.0 - y), min(x, 640.0 - x));
	wood *= 0.45 + 0.55 * smoothstep(0.0, 2.6, seam);
	float d = length((p - float2(size.x * 0.5, size.y * 1.04)) / float2(size.x * 0.72, size.y * 1.02));
	float fire = pow(1.0 - smoothstep(0.0, 1.0, d), 1.5);
	wood *= float3(0.62) + float3(1.05, 0.72, 0.45) * fire;
	wood += float3(0.17, 0.062, 0.012) * fire;
	return half4(half3(wood), 1.0);
}
";

const WOOD: Material = Material {
	raise_light: 0.07,
	raise_shade: 0.22,
	lip: 3.0,
	grain: 0.05,
	shader: Some(PLANKS),
	..PLAQUE
};

pub const FIRESIDE: Theme = Theme {
	name: "Fireside",
	table: Color::from_rgb(24, 15, 10),
	table_light: Color::from_rgb(76, 47, 29),
	table_mid: Color::from_rgb(38, 24, 15),
	rail: Color::from_rgb(22, 13, 9),
	panel: Color::from_rgb(40, 25, 17),
	card_body: Color::from_rgb(62, 40, 26),
	hover_fill: Color::from_argb(28, 255, 214, 160),
	ripple: Color::from_argb(48, 255, 190, 120),
	press_fill: Color::from_argb(50, 255, 200, 140),
	chip_fill: Color::from_argb(80, 12, 6, 3),
	control_fill: Color::from_argb(30, 255, 214, 160),
	glass: Color::from_argb(236, 24, 14, 9),
	strip: Color::from_argb(228, 20, 12, 8),
	scrim: Color::from_argb(178, 10, 5, 3),
	good: Color::from_rgb(158, 196, 104),
	edge_light: Color::from_argb(44, 255, 220, 170),
	edge_shade: Color::from_argb(110, 8, 3, 0),
	frame: Color::from_argb(165, 176, 116, 60),
	frame_light: Color::from_rgb(255, 212, 146),
	frame_deep: Color::from_rgb(106, 62, 30),
	frame_under: Color::from_argb(180, 10, 5, 2),
	ink_label: Color::from_rgb(226, 170, 106),
	embers: 44,
	ember_gold: Color::from_rgb(255, 196, 96),
	ember_fire: Color::from_rgb(255, 104, 36),
	table_vignette: Color::from_argb(130, 8, 4, 2),
	ink: Color::from_rgb(246, 233, 212),
	ink_muted: Color::from_rgb(188, 164, 136),
	ink_card: Color::from_rgb(224, 206, 180),
	ink_disabled: Color::from_rgb(146, 122, 98),
	ink_on_ivory: Color::from_rgb(34, 20, 12),
	accent: Color::from_rgb(255, 156, 58),
	on_accent: Color::from_rgb(46, 20, 4),
	damage: Color::from_rgb(198, 52, 34),
	danger_ink: Color::from_rgb(248, 146, 120),
	line_hair: Color::from_argb(24, 255, 220, 176),
	line_soft: Color::from_argb(46, 255, 220, 176),
	line_button: Color::from_argb(84, 255, 214, 164),
	material: WOOD,
	..MIDNIGHT_GOLD
};

/// What the player can use now, in the hand and on the field: a green no frame of a card has, and
/// far from the gold edge of a rare one.
pub const USABLE: Color = Color::from_rgb(92, 232, 112);

/// A side's color: the player's (`mine`) is the green of pine, the other one's is brick.
pub fn side(mine: bool) -> Color {
	if mine {
		Color::from_rgb(140, 196, 152)
	} else {
		Color::from_rgb(232, 116, 90)
	}
}

/// The color of a type of card: steel, fire, moss and lamplight.
pub fn hue(is: Type) -> Color {
	match is {
		Type::Unit => Color::from_rgb(70, 110, 150),
		Type::Spell => Color::from_rgb(168, 46, 50),
		Type::Gear => Color::from_rgb(92, 118, 56),
		Type::Lantern => Color::from_rgb(206, 142, 36),
	}
}

/// The parchment of a card, and the inks on it.
pub const PARCHMENT: Color = Color::from_rgb(236, 219, 184);
pub const PARCHMENT_DEEP: Color = Color::from_rgb(214, 190, 146);
pub const INK: Color = Color::from_rgb(52, 32, 20);
pub const IVORY: Color = Color::from_rgb(252, 242, 222);
pub const GOLD: Color = Color::from_rgb(244, 196, 92);

/// A card is drawn for this size, then scaled.
pub const CARD_W: f32 = 140.0;
pub const CARD_H: f32 = 196.0;
const CARD_ROUND: f32 = 9.0;
/// The rails at both sides, and what is drawn in them.
pub const RAIL_W: f32 = 250.0;
pub const RAIL_PAD: f32 = 15.0;
/// A card shown to be read.
pub const READ_W: f32 = 290.0;

/// A card's height for its width.
pub const fn tall(width: f32) -> f32 {
	width * CARD_H / CARD_W
}

/// A card's outline at `rect`, upright.
pub fn card_shape(rect: Rect) -> RRect {
	rounded(rect, CARD_ROUND * rect.width() / CARD_W)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ground_shader_compiles() {
		let area = Rect::from_wh(1600.0, 900.0);
		let made = arbiter_x_kit::ui::ground_shader(&FIRESIDE, area);
		made.expect("a shader").expect("which compiles");
	}
}
