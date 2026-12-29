//! `AxKitDemo`: the gallery of the toolkit (AxKit) in a window.
//!
//! `AxKitDemo [--shot FILE.png [--size WxH] [--page N] [--dialog] [--over sheet|note|form]
//! [--boxes]]`. With `--shot`, a picture is written and no window opens. The pages are
//! counted from 0 (`Gallery::show`); the last one, the card layer's, is in a build with
//! `--features cards` only.
//!
//! This is all a program needs around the toolkit: a window, a Skia surface, the design
//! area placed in the window, and the system's events handed to the screen. Skia draws on
//! the CPU here and the picture is copied to the window: simple, and enough for menus (a
//! game's client draws on the GPU, see AxTable's hosts).

use arbiter_x_kit::hits::Cursor;
use arbiter_x_kit::keys::{self, Mods, Named, TextAsk};
use arbiter_x_kit::place::Canvas;
use arbiter_x_kit::text::Text;
use sdl3::event::Event;
use sdl3::keyboard::{Keycode, Mod};
use sdl3::mouse::{MouseButton, SystemCursor};
use sdl3::pixels::PixelFormat;
use skia_safe::{AlphaType, ColorType, ImageInfo, Point, Rect, Surface, surfaces};

mod gallery;

use gallery::{Gallery, Layer};

/// The gallery's canvas: a unit is a pixel while the window is between these sizes, so a
/// larger window shows more of the gallery; a smaller one scales it down, a larger one up.
const CANVAS: Canvas = Canvas {
	min: (400.0, 700.0),
	max: (2400.0, 1600.0),
	narrow: None,
	fit: None,
	low: None,
	size: 1.0,
};

/// Where the design area is in a window of `width` by `height` pixels: its width and height
/// in design units, pixels per unit, and its top left corner.
fn place(width: f32, height: f32) -> (f32, f32, f32, f32, f32) {
	arbiter_x_kit::place::fit(width, height, 1.0, &CANVAS)
}

/// A CPU surface in the byte order of the SDL texture it is copied into.
fn surface(width: i32, height: i32) -> Option<Surface> {
	surfaces::raster(
		&ImageInfo::new(
			(width, height),
			ColorType::BGRA8888,
			AlphaType::Premul,
			None,
		),
		None,
		None,
	)
}

/// Draws the gallery on a surface of `width` by `height` pixels.
fn draw(gallery: &Gallery, text: &Text, surface: &mut Surface, (width, height): (f32, f32)) {
	let (design, tall, scale, x, y) = place(width, height);
	let canvas = surface.canvas();
	canvas.clear(arbiter_x_kit::theme::table());
	canvas.save();
	canvas.translate((x, y));
	canvas.scale((scale, scale));
	// The whole window in design units: the background fills it, past the design area.
	let frame = Rect::from_xywh(-x / scale, -y / scale, width / scale, height / scale);
	gallery.draw(canvas, text, frame, Rect::from_wh(design, tall));
	canvas.restore();
}

fn main() -> Result<(), String> {
	let args: Vec<String> = std::env::args().skip(1).collect();
	let after = |name: &str| {
		let at = args.iter().position(|arg| arg == name)?;
		args.get(at + 1).cloned()
	};
	let has = |name: &str| args.iter().any(|arg| arg == name);
	let mut gallery = Gallery::default();
	let text = Text::new();
	if let Some(path) = after("--shot") {
		let (width, height): (i32, i32) = match after("--size") {
			Some(size) => {
				let (width, height) = size.split_once('x').ok_or("--size WxH")?;
				(
					width.parse().map_err(|_| "--size WxH")?,
					height.parse().map_err(|_| "--size WxH")?,
				)
			}
			None => (1600, 900),
		};
		let page = match after("--page") {
			Some(page) => page.parse().map_err(|_| "--page N")?,
			None => 0,
		};
		gallery.input.motion = false;
		gallery.input.debug = has("--boxes");
		gallery.show(page, has("--dialog"));
		match after("--over").as_deref() {
			Some("sheet") => gallery.lay(Layer::Sheet),
			Some("note") => gallery.lay(Layer::Note),
			Some("form") => gallery.lay(Layer::Form),
			Some(_) => return Err("--over sheet|note|form".into()),
			None => {}
		}
		let mut surface =
			surfaces::raster_n32_premul((width, height)).ok_or("no surface of that size")?;
		draw(&gallery, &text, &mut surface, (width as f32, height as f32));
		// A page that plays something is drawn again with it playing.
		if gallery.pose() {
			draw(&gallery, &text, &mut surface, (width as f32, height as f32));
		}
		let png = surface
			.image_snapshot()
			.encode(None, skia_safe::EncodedImageFormat::PNG, 100)
			.ok_or("the picture could not be written as PNG")?;
		std::fs::write(&path, png.as_bytes()).map_err(|error| error.to_string())?;
		println!("wrote {path}");
		return Ok(());
	}
	window(gallery, &text)
}

/// What a frame needs: the screen, the window, the picture Skia draws and SDL copies. The
/// loop holds it but while it waits for events, so a frame can be drawn from inside the
/// system's own loop too (`LiveResize`).
struct Stage<'a> {
	gallery: Gallery,
	text: &'a Text,
	screen: sdl3::render::WindowCanvas,
	creator: &'a sdl3::render::TextureCreator<sdl3::video::WindowContext>,
	picture: Option<(Surface, sdl3::render::Texture<'a>, (u32, u32))>,
}

impl Stage<'_> {
	/// Draws the gallery at the window's size and shows it.
	fn show(&mut self) -> Result<(), String> {
		let creator = self.creator;
		let (pixel_w, pixel_h) = self.screen.window().size_in_pixels();
		if pixel_w == 0 || pixel_h == 0 {
			return Ok(());
		}
		if self
			.picture
			.as_ref()
			.is_none_or(|(_, _, size)| *size != (pixel_w, pixel_h))
		{
			self.picture = match (
				surface(pixel_w as i32, pixel_h as i32),
				creator.create_texture_streaming(PixelFormat::ARGB8888, pixel_w, pixel_h),
			) {
				(Some(surface), Ok(texture)) => Some((surface, texture, (pixel_w, pixel_h))),
				_ => None,
			};
		}
		let Some((surface, texture, _)) = self.picture.as_mut() else {
			return Ok(());
		};
		draw(
			&self.gallery,
			self.text,
			surface,
			(pixel_w as f32, pixel_h as f32),
		);
		if let Some(pixels) = surface.peek_pixels()
			&& let Some(bytes) = pixels.bytes()
		{
			texture
				.update(None, bytes, pixels.row_bytes())
				.map_err(|error| error.to_string())?;
		}
		self.screen
			.copy(texture, None, None)
			.map_err(|error| error.to_string())?;
		self.screen.present();
		Ok(())
	}
}

/// Frames while the window's edge is dragged. A desktop system runs its own loop for the
/// drag and the program's waits in it: SDL then tells of each new size only through an event
/// watch, called from inside that loop. Without it the window shows its last frame,
/// stretched, until the button is let go.
struct LiveResize {
	/// The loop's `RefCell<Stage>`, alive as long as the watch (declared after it, the watch
	/// goes first).
	stage: *const (),
	/// The thread of the loop: the only one the stage is touched from.
	thread: std::thread::ThreadId,
}

// SAFETY: the pointer is read only on the thread that made it (`thread` is checked first);
// SDL asks for `Send` because it may call a watch from the thread that pushes an event.
unsafe impl Send for LiveResize {}

impl sdl3::event::EventWatchCallback for LiveResize {
	fn callback(&mut self, event: Event) {
		use sdl3::event::WindowEvent;
		let Event::Window { win_event, .. } = event else {
			return;
		};
		if !matches!(
			win_event,
			WindowEvent::Resized(..) | WindowEvent::PixelSizeChanged(..) | WindowEvent::Exposed
		) || std::thread::current().id() != self.thread
		{
			return;
		}
		// SAFETY: `window` keeps the stage alive and in place while the watch stands, and
		// this is its thread. The lifetime is the stage's own; nothing is kept past this call.
		let stage = unsafe { &*self.stage.cast::<std::cell::RefCell<Stage<'_>>>() };
		// The loop holds the stage when it is not waiting: it draws its own frame then. A
		// frame that could not be shown here is the loop's to report.
		if let Ok(mut stage) = stage.try_borrow_mut() {
			let _ = stage.show();
		}
	}
}

fn window(gallery: Gallery, text: &Text) -> Result<(), String> {
	let sdl = sdl3::init().map_err(|error| error.to_string())?;
	let video = sdl.video().map_err(|error| error.to_string())?;
	let window = video
		.window("AxKitDemo", 1280, 720)
		.resizable()
		.high_pixel_density()
		.position_centered()
		.build()
		.map_err(|error| error.to_string())?;
	let screen = window.into_canvas();
	let creator = screen.texture_creator();
	let mut pump = sdl.event_pump().map_err(|error| error.to_string())?;
	let clipboard = video.clipboard();
	let stage = std::cell::RefCell::new(Stage {
		gallery,
		text,
		screen,
		creator: &creator,
		picture: None,
	});
	// Dropped before the stage it points at (declared after it).
	let _live = sdl
		.event()
		.map_err(|error| error.to_string())?
		.add_event_watch(LiveResize {
			stage: std::ptr::from_ref(&stage).cast(),
			thread: std::thread::current().id(),
		});
	let mut cursor = (Cursor::Arrow, None::<sdl3::mouse::Cursor>);
	let (mut dirty, mut typing) = (true, false);
	loop {
		// Asleep until something happens, unless something moves. The stage is let go
		// meanwhile: a frame may be drawn from inside the system's own loop (`LiveResize`).
		let moving = stage.borrow().gallery.animating();
		let wait = if dirty {
			1
		} else if moving {
			16
		} else {
			// Often enough for a tooltip to come when it is due.
			100
		};
		let mut events: Vec<Event> = pump.wait_event_timeout_ms(wait).into_iter().collect();
		events.extend(pump.poll_iter());
		let mut held = stage.borrow_mut();
		let Stage {
			gallery, screen, ..
		} = &mut *held;
		let (pixel_w, pixel_h) = screen.window().size_in_pixels();
		let (window_w, _) = screen.window().size();
		// The pointer comes in window units; the design area is placed in pixels.
		let density = pixel_w as f32 / window_w.max(1) as f32;
		let (_, _, scale, left, top) = place(pixel_w as f32, pixel_h as f32);
		let design =
			|x: f32, y: f32| Point::new((x * density - left) / scale, (y * density - top) / scale);
		for event in events {
			dirty = true;
			match event {
				Event::Quit { .. } => return Ok(()),
				Event::MouseMotion { x, y, .. } => {
					gallery.input.touch = false;
					gallery.moved(design(x, y));
				}
				Event::MouseButtonDown {
					mouse_btn: MouseButton::Left,
					x,
					y,
					..
				} => gallery.press(design(x, y)),
				Event::MouseButtonUp {
					mouse_btn: MouseButton::Left,
					x,
					y,
					..
				} => gallery.release(design(x, y)),
				Event::MouseButtonUp {
					mouse_btn: MouseButton::Right,
					x,
					y,
					..
				} => gallery.right_click(design(x, y)),
				Event::MouseWheel {
					y,
					mouse_x,
					mouse_y,
					..
				} => gallery.wheel(design(mouse_x, mouse_y), y),
				Event::TextInput { text, .. } => gallery.typed(&text),
				Event::KeyDown {
					keycode: Some(key),
					keymod,
					..
				} => key_down(gallery, &clipboard, key, keymod),
				_ => {}
			}
		}
		dirty |= gallery.tick();
		// The system's keyboard types only while a field has it.
		if gallery.wants_text() != typing {
			typing = gallery.wants_text();
			if typing {
				video.text_input().start(screen.window());
			} else {
				video.text_input().stop(screen.window());
			}
		}
		let wanted = gallery.cursor();
		if wanted != cursor.0 {
			let made = sdl3::mouse::Cursor::from_system(match wanted {
				Cursor::Arrow => SystemCursor::Arrow,
				Cursor::Text => SystemCursor::IBeam,
				Cursor::Hand => SystemCursor::Hand,
			})
			.ok();
			if let Some(made) = &made {
				made.set();
			}
			cursor = (wanted, made);
		}
		if !dirty && !gallery.animating() {
			continue;
		}
		dirty = false;
		held.show()?;
	}
}

/// A key: Tab and Escape, the clipboard, the focused text's own keys, then the screen's;
/// what each means is the kit's to say (`keys`).
fn key_down(
	gallery: &mut Gallery,
	clipboard: &sdl3::clipboard::ClipboardUtil,
	key: Keycode,
	keymod: Mod,
) {
	let Some(key) = named(key) else {
		return;
	};
	let mods = Mods::of(
		keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD),
		keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD),
		keymod.intersects(Mod::LALTMOD | Mod::RALTMOD),
		keymod.intersects(Mod::LGUIMOD | Mod::RGUIMOD),
	);
	if !matches!(key, Named::Tab | Named::Escape) {
		let ask = keys::in_text(key, mods);
		match ask {
			// A text that is only read can be copied too.
			Some(TextAsk::Copy { cut }) => {
				if let Some(taken) = gallery.copy(cut)
					&& clipboard.set_clipboard_text(&taken).is_err()
				{
					gallery.input.toast("Can't copy");
				}
				return;
			}
			Some(TextAsk::Paste) => {
				if let Ok(pasted) = clipboard.clipboard_text() {
					gallery.typed(&pasted);
				}
				return;
			}
			_ => {}
		}
		if gallery.wants_text() {
			match ask {
				Some(TextAsk::Edit(edit)) => gallery.edit_key(edit, mods.shift),
				Some(TextAsk::Step { down }) => gallery.step(down, mods.shift),
				Some(TextAsk::Enter) => gallery.typed("\n"),
				_ => {}
			}
			return;
		}
	}
	if let Some(key) = keys::on_screen(key, mods) {
		gallery.key(key);
	}
}

/// A key by what is written on it; none for one the gallery does nothing with.
fn named(key: Keycode) -> Option<Named> {
	Some(match key {
		Keycode::Left => Named::Left,
		Keycode::Right => Named::Right,
		Keycode::Up => Named::Up,
		Keycode::Down => Named::Down,
		Keycode::Home => Named::Home,
		Keycode::End => Named::End,
		Keycode::PageUp => Named::PageUp,
		Keycode::PageDown => Named::PageDown,
		Keycode::Backspace => Named::Backspace,
		Keycode::Delete => Named::Delete,
		Keycode::Return | Keycode::KpEnter => Named::Return,
		Keycode::Space => Named::Space,
		Keycode::Tab => Named::Tab,
		Keycode::Escape => Named::Escape,
		key => return Named::of_letter(&key.name()),
	})
}
