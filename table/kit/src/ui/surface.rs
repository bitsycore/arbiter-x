//! Surfaces and their light: the wall and the table's ground, raised and sunk faces, panels,
//! frames, rings and glows, lines.

use super::*;

pub fn lighter(color: Color, amount: f32) -> Color {
	let mix = |c: u8| (c as f32 + (255.0 - c as f32) * amount) as u8;
	Color::from_argb(color.a(), mix(color.r()), mix(color.g()), mix(color.b()))
}

pub(crate) fn darker(color: Color, amount: f32) -> Color {
	let mix = |c: u8| (c as f32 * (1.0 - amount)) as u8;
	Color::from_argb(color.a(), mix(color.r()), mix(color.g()), mix(color.b()))
}

/// The theme's mark for "you can act here": a gold line on a rounded rectangle's edge and a
/// tight halo outside it (`theme::material().glow` out under the pointer, `strong`; two thirds of it
/// else). The line keeps the mark readable on a bright picture, where a halo alone is lost.
pub fn act_ring(canvas: &Canvas, shape: RRect, strong: bool) {
	glow(
		canvas,
		shape,
		paint::with_alpha(theme::accent(), if strong { 0.7 } else { 0.45 }),
		theme::material().glow * if strong { 1.0 } else { 0.67 },
	);
	crate::draw::shape(
		canvas,
		shape.with_outset((1.0, 1.0)),
		&paint::stroke(theme::accent(), if strong { 3.0 } else { 2.0 }),
	);
}

/// The mark of what is picked: `act_ring`'s line, thicker and in ivory, with its halo.
pub fn pick_ring(canvas: &Canvas, shape: RRect) {
	glow(
		canvas,
		shape,
		paint::with_alpha(theme::ink(), 0.45),
		theme::material().glow * 0.67,
	);
	crate::draw::shape(
		canvas,
		shape.with_outset((1.5, 1.5)),
		&paint::stroke(theme::ink(), 3.0),
	);
}

/// The pointer over a card that can't be acted on: a faint ivory glow, the playable glow's
/// quiet sibling.
pub fn hover_glow(canvas: &Canvas, shape: RRect) {
	glow(
		canvas,
		shape,
		paint::with_alpha(theme::ink(), 0.28),
		theme::material().glow * 0.9,
	);
}

/// How many bytes of drawn halos are kept (`glow`); less on a phone, a tablet or a page.
pub(super) const GLOW_BYTES: usize = if cfg!(any(
	target_os = "android",
	target_os = "ios",
	target_arch = "wasm32"
)) {
	6 << 20
} else {
	12 << 20
};

/// A halo larger than this (design units, either side) is drawn each time: one shows at a
/// time (a place under the pointer), and its picture would take the room of many cards'.
pub(super) const GLOW_KEPT: f32 = 320.0;

thread_local! {
	/// Halos already drawn, by shape, color and reach: a blur costs as much as fifteen lines
	/// of text, and every card that can be played has one at every frame.
	static GLOWS: crate::cache::ImageCache = crate::cache::ImageCache::new(GLOW_BYTES);
}

/// Lets go of the drawn halos (`cache::forget_thread`).
pub(crate) fn forget_glows() {
	GLOWS.with(crate::cache::ImageCache::clear);
}

/// While on, no new halo is kept (a window being resized: `ImageCache::set_passing`).
pub fn set_glows_passing(on: bool) {
	GLOWS.with(|glows| glows.set_passing(on));
}

/// A soft halo of `color` reaching `reach` out of a rounded rectangle, outside its edge only
/// (clipped off the shape), so it never stacks on the shape's own border. Drawn once for a
/// shape's size and kept as a picture.
pub fn glow(canvas: &Canvas, shape: RRect, color: Color, reach: f32) {
	let rect = *shape.rect();
	if rect.width().max(rect.height()) > GLOW_KEPT {
		return blurred_halo(canvas, shape, color, reach);
	}
	let corner = shape.simple_radii();
	let key = crate::cache::key_of((
		("glow", crate::draw::rounds()),
		rect.width().to_bits(),
		rect.height().to_bits(),
		(corner.x.to_bits(), corner.y.to_bits()),
		(color.a(), color.r(), color.g(), color.b()),
		reach.to_bits(),
	));
	GLOWS.with(|glows| {
		// The stroke's half and its blur, on every side.
		glows.keyed_when(canvas, rect, reach * 2.0, key, |canvas, _| {
			blurred_halo(canvas, shape, color, reach);
			true
		});
	});
}

pub(super) fn blurred_halo(canvas: &Canvas, shape: RRect, color: Color, reach: f32) {
	canvas.save();
	crate::draw::clip_out(canvas, shape);
	let mut halo = paint::stroke(color, reach);
	halo.set_mask_filter(skia_safe::MaskFilter::blur(
		skia_safe::BlurStyle::Normal,
		reach * 0.45,
		None,
	));
	crate::draw::shape(canvas, shape, &halo);
	canvas.restore();
}

/// The screen background: the table, lit at its center (`TABLE_LIGHT` to `TABLE_MID` at 60% to
/// `TABLE`).
pub fn background(painter: &Text, canvas: &Canvas, rect: Rect) {
	table(painter, canvas, rect, rect);
}

/// The lit table in `area`, its light centered on `light`.
pub fn table(painter: &Text, canvas: &Canvas, area: Rect, light: Rect) {
	// A full-screen gradient costs about 11 ms a frame on the CPU at 2560 by 1440: it is drawn
	// once per window size and copied.
	let key = crate::cache::key_of_args(format_args!(
		"table|{:.0},{:.0},{:.0},{:.0}|{:.0},{:.0}",
		light.left, light.top, light.right, light.bottom, area.left, area.top
	));
	painter.layer_keyed(canvas, area, key, |canvas, area| {
		lit_table(canvas, area, light)
	});
}

pub(super) fn lit_table(canvas: &Canvas, area: Rect, light: Rect) {
	canvas.draw_rect(area, &paint::fill(theme::table()));
	let mut paint = Paint::default();
	paint.set_anti_alias(true);
	if let Some(shader) = crate::draw::radial(
		Point::new(light.center_x(), light.center_y()),
		light.width().max(light.height()) * 0.62,
		&[theme::table_light(), theme::table_mid(), theme::table()],
		Some(&[0.0, 0.6, 1.0]),
	) {
		paint.set_shader(shader);
		canvas.draw_rect(area, &paint);
	}
	// Grain, so the table is a material and not a gradient: fine noise, gray, laid softly.
	let grained = theme::material().grain > 0.0;
	if let Some(noise) = grained
		.then(|| skia_safe::shaders::fractal_noise((0.85, 0.85), 3, 7.0, None))
		.flatten()
	{
		let gray = [
			0.33, 0.33, 0.33, 0.0, 0.0, 0.33, 0.33, 0.33, 0.0, 0.0, 0.33, 0.33, 0.33, 0.0, 0.0,
			0.0, 0.0, 0.0, 0.0, 1.0,
		];
		let mut grain = Paint::default();
		grain
			.set_shader(noise)
			.set_color_filter(skia_safe::color_filters::matrix_row_major(&gray, None))
			.set_blend_mode(skia_safe::BlendMode::SoftLight)
			.set_alpha_f(theme::material().grain);
		canvas.draw_rect(area, &grain);
	}
	ground_effects(canvas, area);
	// The corners fall into the dark: the eye stays on the middle.
	let mut corners = Paint::default();
	corners.set_anti_alias(true);
	if let Some(shader) = crate::draw::radial(
		Point::new(light.center_x(), light.center_y()),
		(light.width().powi(2) + light.height().powi(2)).sqrt() * 0.62,
		&[theme::clear(), theme::clear(), theme::table_vignette()],
		Some(&[0.0, 0.62, 1.0]),
	) {
		corners.set_shader(shader);
		canvas.draw_rect(area, &corners);
	}
}

/// What a theme adds over its lit table: its own shader, a grid, dark lines across.
fn ground_effects(canvas: &Canvas, area: Rect) {
	let material = theme::material();
	if let Some(Ok(shader)) = ground_shader(theme::current(), area) {
		let mut paint = Paint::default();
		paint.set_shader(shader);
		canvas.draw_rect(area, &paint);
	}
	if let Some(grid) = material.grid.filter(|grid| grid.step >= 1.0) {
		let line = paint::stroke(grid.color, 1.0);
		let mut x = area.left + grid.step / 2.0;
		while x < area.right {
			canvas.draw_line((x, area.top), (x, area.bottom), &line);
			x += grid.step;
		}
		let mut y = area.top + grid.step / 2.0;
		while y < area.bottom {
			canvas.draw_line((area.left, y), (area.right, y), &line);
			y += grid.step;
		}
	}
	if material.scanlines > 0.0 {
		let line = paint::stroke(with_alpha(Color::BLACK, material.scanlines), 1.0);
		let mut y = area.top + 0.5;
		while y < area.bottom {
			canvas.draw_line((area.left, y), (area.right, y), &line);
			y += 3.0;
		}
	}
}

/// The shader `theme` adds over its table in `area`: none when it has none, what is wrong
/// when it does not compile. A theme's test asks for it.
pub fn ground_shader(
	theme: &theme::Theme,
	area: Rect,
) -> Option<Result<skia_safe::Shader, String>> {
	let source = theme.material.shader?;
	let effect = match skia_safe::RuntimeEffect::make_for_shader(source, None) {
		Ok(effect) => effect,
		Err(error) => return Some(Err(error)),
	};
	// The uniforms, in the order the effect lays them out.
	let mut values = vec![0u8; effect.uniform_size()];
	for uniform in effect.uniforms() {
		let color = |color: Color| {
			let color = skia_safe::Color4f::from(color);
			vec![color.r, color.g, color.b, color.a]
		};
		let floats = match uniform.name() {
			"size" => vec![area.width(), area.height()],
			"ground" => color(theme.table),
			"light" => color(theme.table_light),
			"accent" => color(theme.accent),
			other => return Some(Err(format!("a uniform nothing gives: {other}"))),
		};
		let bytes: Vec<u8> = floats.into_iter().flat_map(f32::to_ne_bytes).collect();
		if uniform.size_in_bytes() != bytes.len() {
			return Some(Err(format!("{}: another type than given", uniform.name())));
		}
		values[uniform.offset()..uniform.offset() + bytes.len()].copy_from_slice(&bytes);
	}
	let place = skia_safe::Matrix::translate((area.left, area.top));
	let shader = effect.make_shader(skia_safe::Data::new_copy(&values), &[], Some(&place));
	Some(shader.ok_or_else(|| "no shader from these uniforms".into()))
}

/// A raised surface of `color` in a rounded `rect`: lighter at its top and darker at its
/// bottom, with the edges' light and shade (`bevel`).
pub fn raised(canvas: &Canvas, rect: Rect, radius: f32, color: Color) {
	crate::draw::shape(
		canvas,
		paint::rounded(rect, radius),
		&paint::vertical(
			rect,
			lighter(color, theme::material().raise_light),
			darker(color, theme::material().raise_shade),
		),
	);
	bevel(canvas, rect, radius);
}

/// The light caught inside a raised surface's top edge, fading down its sides, and the
/// shade inside its bottom edge.
pub fn bevel(canvas: &Canvas, rect: Rect, radius: f32) {
	let strength = theme::material().bevel;
	if strength <= 0.0 {
		return;
	}
	let light = with_alpha(theme::edge_light(), strength);
	let dark = with_alpha(theme::edge_shade(), strength);
	let inner = paint::rounded(rect.with_inset((0.75, 0.75)), (radius - 0.75).max(0.0));
	let reach = (rect.height() * 0.5).min(26.0);
	let edge = |from: f32, to: f32, colors: [Color; 2]| {
		let mut line = paint::stroke(colors[0], 1.5);
		if let Some(shader) = crate::draw::linear(
			Point::new(rect.left, from),
			Point::new(rect.left, to),
			&colors,
			None,
		) {
			line.set_shader(shader);
		}
		line
	};
	crate::draw::shape(
		canvas,
		inner,
		&edge(rect.top, rect.top + reach, [light, light.with_a(0)]),
	);
	crate::draw::shape(
		canvas,
		inner,
		&edge(rect.bottom - reach, rect.bottom, [dark.with_a(0), dark]),
	);
}

/// A frame's metal around `shape`: the bronze line, set off by a dark one outside it.
pub fn frame(canvas: &Canvas, shape: RRect) {
	crate::draw::shape(
		canvas,
		shape.with_outset((1.0, 1.0)),
		&paint::stroke(theme::frame_under(), 1.5),
	);
	crate::draw::shape(
		canvas,
		shape,
		&paint::stroke(theme::frame(), theme::LINE_HAIR_W),
	);
}

/// A stroke of the frame's metal with a sheen across `rect`: light at one corner, deep past
/// the middle, light again.
pub(super) fn sheen(rect: Rect, width: f32, strength: f32) -> Paint {
	let mut line = paint::stroke(theme::frame(), width);
	let tone = |color: Color| with_alpha(color, strength);
	if let Some(shader) = paint::linear(
		Point::new(rect.left, rect.top),
		Point::new(rect.right, rect.bottom),
		&[
			tone(theme::frame_light()),
			tone(theme::frame().with_a(255)),
			tone(theme::frame_deep()),
			tone(theme::frame_light()),
		],
		Some(&[0.0, 0.35, 0.7, 1.0]),
	) {
		line.set_shader(shader);
	}
	line
}

/// The corners of `rect` with each corner cut at an angle, `cut` along each edge: clockwise
/// from the top edge's left end.
pub(super) fn chamfer_points(rect: Rect, cut: f32) -> [(f32, f32); 8] {
	let (l, t, r, b) = (rect.left, rect.top, rect.right, rect.bottom);
	[
		(l + cut, t),
		(r - cut, t),
		(r, t + cut),
		(r, b - cut),
		(r - cut, b),
		(l + cut, b),
		(l, b - cut),
		(l, t + cut),
	]
}

/// `rect` with each corner cut at an angle, `cut` along each edge.
pub(super) fn chamfered(rect: Rect, cut: f32) -> skia_safe::Path {
	let points = chamfer_points(rect, cut);
	let mut path = skia_safe::PathBuilder::new();
	path.move_to(points[0]);
	for point in &points[1..] {
		path.line_to(*point);
	}
	path.close();
	path.detach()
}

/// The frame's metal on a face that turns toward `(x, y)`, seen from above: the light
/// comes from the top, a little from the left, so no face of a frame lies flat to it.
pub(super) fn lit(x: f32, y: f32) -> Color {
	let light = -(x * 0.45 + y * 0.9) / (x * x + y * y).sqrt().max(0.001);
	let (from, to, share) = if light < 0.0 {
		(theme::frame().with_a(255), theme::frame_deep(), -light)
	} else {
		(theme::frame().with_a(255), theme::frame_light(), light)
	};
	let mix = |a: u8, b: u8| crate::anim::lerp(f32::from(a), f32::from(b), share) as u8;
	Color::from_rgb(
		mix(from.r(), to.r()),
		mix(from.g(), to.g()),
		mix(from.b(), to.b()),
	)
}

/// A line of the frame's metal around `rect` with cut corners, `width` wide, as a ridge
/// seen from above: each side has an outer face and an inner one, each lit by where it
/// turns (`lit`), meeting at a crest along the middle of the line.
pub(super) fn ridge(canvas: &Canvas, rect: Rect, cut: f32, width: f32) {
	let half = width / 2.0;
	// A cut corner keeps the line's width when the cut grows with the outset.
	let grow = half * (2.0 - std::f32::consts::SQRT_2);
	let outer = chamfer_points(rect.with_outset((half, half)), cut + grow);
	let crest = chamfer_points(rect, cut);
	let inner = chamfer_points(rect.with_inset((half, half)), cut - grow);
	for side in 0..8 {
		let next = (side + 1) % 8;
		// The side runs clockwise: its outer face turns to the left of its way.
		let (x, y) = (crest[next].1 - crest[side].1, crest[side].0 - crest[next].0);
		for (ring, color) in [(&outer, lit(x, y)), (&inner, lit(-x, -y))] {
			let mut face = skia_safe::PathBuilder::new();
			face.move_to(crest[side]);
			face.line_to(ring[side]);
			face.line_to(ring[next]);
			face.line_to(crest[next]);
			face.close();
			canvas.draw_path(&face.detach(), &paint::fill(color));
		}
	}
}

/// A diamond of the frame's metal, `size` across its sides, cut as a pyramid seen from
/// above: four faces, the light coming from the top left.
pub(super) fn gem(canvas: &Canvas, x: f32, y: f32, size: f32) {
	let reach = size * std::f32::consts::FRAC_1_SQRT_2;
	let (top, right) = ((x, y - reach), (x + reach, y));
	let (bottom, left) = ((x, y + reach), (x - reach, y));
	let mid = theme::frame().with_a(255);
	for (from, to, color) in [
		(left, top, theme::frame_light()),
		(top, right, mid),
		(bottom, left, mid),
		(right, bottom, theme::frame_deep()),
	] {
		let mut face = skia_safe::PathBuilder::new();
		face.move_to((x, y));
		face.line_to(from);
		face.line_to(to);
		face.close();
		canvas.draw_path(&face.detach(), &paint::fill(color));
	}
}

/// The shape of a tile of art in its frame (`art_frame`): `rect` with its corners cut. The
/// picture is clipped to it.
pub fn art_outline(rect: Rect) -> skia_safe::Path {
	chamfered(rect, theme::ART_FRAME_CUT)
}

/// The frame of a tile of art: a ridge of metal around its cut corners (`ridge`), a
/// shade over the picture's edge that fades toward a second, fainter line, and a gem where each
/// corner was.
pub fn art_frame(canvas: &Canvas, rect: Rect) {
	let cut = theme::ART_FRAME_CUT;
	let band = theme::ART_FRAME_BAND;
	let inner = rect.with_inset((band, band));
	let mut mat = skia_safe::PathBuilder::new();
	mat.add_path(&chamfered(rect, cut), None);
	mat.add_path(&chamfered(inner, cut - 2.0), None);
	mat.set_fill_type(skia_safe::PathFillType::EvenOdd);
	// The band: dark at the outer line, fading out toward the inner one.
	canvas.save();
	canvas.clip_path(&mat.detach(), None, true);
	let mut shade = paint::stroke(theme::art_frame_mat(), band * 2.0);
	shade.set_mask_filter(skia_safe::MaskFilter::blur(
		skia_safe::BlurStyle::Normal,
		band * 0.45,
		None,
	));
	canvas.draw_path(&chamfered(rect, cut), &shade);
	canvas.restore();
	canvas.draw_path(
		&chamfered(rect.with_outset((1.0, 1.0)), cut),
		&paint::stroke(theme::frame_under(), 3.0),
	);
	ridge(canvas, rect, cut, theme::ART_FRAME_LINE);
	canvas.draw_path(&chamfered(inner, cut - 2.0), &sheen(rect, 1.0, 0.6));
	for (x, y) in [
		(rect.left + 1.0, rect.top + 1.0),
		(rect.right - 1.0, rect.top + 1.0),
		(rect.left + 1.0, rect.bottom - 1.0),
		(rect.right - 1.0, rect.bottom - 1.0),
	] {
		gem(canvas, x, y, 7.0);
	}
}

/// A panel, as a plaque: a raised surface in a frame of the theme's metal with a second,
/// fainter line inside it (left out of strips too low for it). One that floats over the
/// board (`accent`) casts a shadow and wears the whole metal; one that stands on the page
/// has a quieter frame.
pub fn panel(canvas: &Canvas, rect: Rect, accent: bool) {
	let shape = paint::rounded(rect, theme::RADIUS_PANEL);
	if accent {
		shadow(canvas, shape, 18.0, 10.0, 0.45);
	} else {
		// It stands on the table: a thin dark under its bottom edge, no blur.
		crate::draw::shape(
			canvas,
			shape.with_offset((0.0, 1.5)),
			&paint::fill(theme::frame_under()),
		);
	}
	raised(canvas, rect, theme::RADIUS_PANEL, theme::panel());
	plaque(
		canvas,
		rect,
		theme::RADIUS_PANEL,
		if accent { 1.0 } else { theme::FRAME_QUIET },
	);
}

/// A plaque's lines around `rect`: the frame at `strength` of its metal, and inside it the
/// second line, when the rect is tall enough to hold one.
pub fn plaque(canvas: &Canvas, rect: Rect, radius: f32, strength: f32) {
	let shape = paint::rounded(rect, radius);
	crate::draw::shape(
		canvas,
		shape.with_outset((1.0, 1.0)),
		&paint::stroke(theme::frame_under(), 1.5),
	);
	crate::draw::shape(
		canvas,
		shape,
		&paint::stroke(with_alpha(theme::frame(), strength), theme::LINE_HAIR_W),
	);
	if theme::material().border == theme::Border::Brackets {
		return brackets(canvas, rect, strength);
	}
	if rect.height() < 96.0 || rect.width() < 96.0 {
		return;
	}
	let inset = theme::PLAQUE_INSET;
	crate::draw::shape(
		canvas,
		paint::rounded(rect.with_inset((inset, inset)), (radius - inset).max(1.0)),
		&paint::stroke(
			with_alpha(theme::frame(), strength * theme::PLAQUE_LINE),
			theme::LINE_HAIR_W,
		),
	);
}

/// The marks of a border in brackets: a thick angle in the two corners a theme leaves whole
/// (top right and bottom left), as long as the panel allows.
fn brackets(canvas: &Canvas, rect: Rect, strength: f32) {
	let reach = (rect.width().min(rect.height()) * 0.2).clamp(6.0, 22.0);
	let mark = paint::stroke(with_alpha(theme::frame_light(), strength), 2.0);
	let (l, t, r, b) = (rect.left, rect.top, rect.right, rect.bottom);
	for points in [
		[(r - reach, t), (r, t), (r, t + reach)],
		[(l, b - reach), (l, b), (l + reach, b)],
	] {
		let mut angle = skia_safe::PathBuilder::new();
		angle.move_to(points[0]);
		angle.line_to(points[1]);
		angle.line_to(points[2]);
		canvas.draw_path(&angle.detach(), &mark);
	}
}

/// A rule with a small diamond of the frame's metal at its middle, `width` wide around
/// `(x, y)`: under a panel's title, between two parts of a page.
pub fn ornament(canvas: &Canvas, x: f32, y: f32, width: f32) {
	let metal = with_alpha(theme::frame(), 0.9);
	let half = width / 2.0;
	for (from, to) in [(x - half, x - 9.0), (x + 9.0, x + half)] {
		let mut line = paint::stroke(metal, theme::LINE_HAIR_W);
		// Each side fades toward its far end.
		let far = if from < x { from } else { to };
		let near = if from < x { to } else { from };
		if let Some(shader) = crate::draw::linear(
			Point::new(near, y),
			Point::new(far, y),
			&[metal, metal.with_a(0)],
			None,
		) {
			line.set_shader(shader);
		}
		canvas.draw_line((from, y), (to, y), &line);
	}
	let mut gem = paint::fill(theme::frame().with_a(255));
	gem.set_anti_alias(true);
	canvas.save();
	canvas.rotate(45.0, Some(Point::new(x, y)));
	canvas.draw_rect(Rect::from_xywh(x - 3.5, y - 3.5, 7.0, 7.0), &gem);
	canvas.restore();
}

/// A sunk area (lists, fields): the rail's darker fill, shaded under its top edge, and a
/// hairline.
pub fn well(canvas: &Canvas, rect: Rect) {
	let shape = paint::rounded(rect, theme::RADIUS_BUTTON_SMALL);
	crate::draw::shape(canvas, shape, &paint::fill(theme::rail()));
	let reach = (rect.height() * 0.4).min(9.0);
	let shade = Rect::from_ltrb(rect.left, rect.top, rect.right, rect.top + reach);
	canvas.save();
	crate::draw::clip(canvas, shape);
	canvas.draw_rect(
		shade,
		&paint::vertical(shade, theme::edge_shade(), theme::edge_shade().with_a(0)),
	);
	canvas.restore();
	crate::draw::shape(
		canvas,
		shape,
		&paint::stroke(theme::line_hair(), theme::LINE_HAIR_W),
	);
}

/// Embers rising over `area`, `seconds` into their life: `count` small sparks that drift up,
/// sway, flicker and fade, each on its own path for good (nothing is kept between frames:
/// a spark's place is a function of the time).
pub fn embers(canvas: &Canvas, area: Rect, seconds: f32, count: usize) {
	// A number in 0..1 for spark `index`, a different one for each `salt`.
	let chance = |index: usize, salt: f32| {
		let turned = ((index as f32 + 1.0) * 12.9898 + salt * 78.233).sin() * 43758.547;
		turned - turned.floor()
	};
	let mut paint = Paint::default();
	paint.set_anti_alias(true);
	paint.set_blend_mode(skia_safe::BlendMode::Plus);
	for index in 0..count {
		let speed = 14.0 + 26.0 * chance(index, 1.0);
		let travel = area.height() * (0.45 + 0.5 * chance(index, 2.0));
		let life = (seconds * speed / travel + chance(index, 3.0)).fract();
		let sway = (seconds * (0.4 + 0.5 * chance(index, 4.0))
			+ chance(index, 5.0) * std::f32::consts::TAU)
			.sin();
		let x = area.left
			+ area.width() * chance(index, 6.0)
			+ sway * 16.0
			+ life * 40.0 * (chance(index, 7.0) - 0.5);
		let y = area.bottom + 12.0 - area.height() * 0.35 * chance(index, 8.0) - life * travel;
		let flicker =
			0.78 + 0.22 * (seconds * (5.0 + 6.0 * chance(index, 9.0)) + index as f32).sin();
		// Lit soon after it leaves, then dying slowly on the way up.
		let glow = (life * 8.0).min(1.0) * (1.0 - life).powf(1.4) * flicker;
		let strength = glow * (0.3 + 0.55 * chance(index, 10.0));
		if strength <= 0.01 {
			continue;
		}
		let radius = 0.8 + 1.5 * chance(index, 11.0);
		let (gold, fire, toward) = (
			theme::ember_gold(),
			theme::ember_fire(),
			chance(index, 12.0),
		);
		let mix = |from: u8, to: u8| (from as f32 + (to as f32 - from as f32) * toward) as u8;
		let color = Color::from_rgb(
			mix(gold.r(), fire.r()),
			mix(gold.g(), fire.g()),
			mix(gold.b(), fire.b()),
		);
		paint.set_color(with_alpha(color, strength * 0.16));
		canvas.draw_circle((x, y), radius * 3.6, &paint);
		paint.set_color(with_alpha(color, strength));
		canvas.draw_circle((x, y), radius, &paint);
	}
}

/// A modal sheet: the page under it dimmed (`SCRIM`), then a floating panel (the card sheet,
/// the game's end). Returns the panel's shape, for clipping its contents.
pub fn sheet(canvas: &Canvas, screen: Rect, rect: Rect) -> RRect {
	canvas.draw_rect(screen, &paint::fill(theme::scrim()));
	let shape = paint::rounded(rect, theme::RADIUS_PANEL * 1.4);
	shadow(canvas, shape, 24.0, 12.0, 0.6);
	raised(canvas, rect, theme::RADIUS_PANEL * 1.4, theme::panel());
	plaque(canvas, rect, theme::RADIUS_PANEL * 1.4, 1.0);
	shape
}

/// A hairline from `from` to `to`.
pub fn hairline(canvas: &Canvas, from: (f32, f32), to: (f32, f32)) {
	canvas.draw_line(
		from,
		to,
		&paint::stroke(theme::line_hair(), theme::LINE_HAIR_W),
	);
}

/// A horizontal hairline from `(x, y)` over `width` (separators between rows).
pub fn rule(canvas: &Canvas, x: f32, y: f32, width: f32) {
	hairline(canvas, (x, y), (x + width, y));
}

/// A dashed stroke (drop targets, planned moves, the New deck box).
pub fn dashed(color: Color, width: f32) -> Paint {
	let mut paint = paint::stroke(color, width);
	paint.set_path_effect(skia_safe::PathEffect::dash(&theme::TARGET_DASH, 0.0));
	paint
}
