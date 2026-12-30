//! The desktop host: an SDL3 window whose frames Skia draws on the GPU or into a CPU raster
//! surface.

use sdl3::event::Event;
use sdl3::keyboard::Keycode;
use sdl3::mouse::MouseButton;
use sdl3::pixels::PixelFormat;
use skia_safe::{AlphaType, ColorType, ImageInfo, surfaces};

use crate::client::Client;
use crate::theme;

/// The window's drawing surface, in the byte order of the SDL texture it is copied into.
pub fn window_surface(width: i32, height: i32) -> Option<skia_safe::Surface> {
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

/// Where frames go: the SDL renderer (Skia on the CPU, copied into a texture), or the GPU
/// (Skia on the window's OpenGL context: `gl.rs`; on its Metal view on Apple systems:
/// `metal.rs`).
enum Screen {
	Raster(sdl3::render::WindowCanvas),
	// The target first: Skia's GPU resources and the OpenGL context go before the window (after
	// it, the driver never returns on Windows and the program stays running with no window).
	Gl(crate::gl::GlTarget, sdl3::video::Window),
	// The target first: its Metal view goes before the window.
	#[cfg(any(target_os = "macos", target_os = "ios"))]
	Metal(crate::metal::MetalTarget, sdl3::video::Window),
}

impl Screen {
	fn window(&self) -> &sdl3::video::Window {
		match self {
			Screen::Raster(canvas) => canvas.window(),
			Screen::Gl(_, window) => window,
			#[cfg(any(target_os = "macos", target_os = "ios"))]
			Screen::Metal(_, window) => window,
		}
	}

	/// Frees the GPU's cached textures and buffers (Skia makes them again when needed).
	fn release_memory(&mut self) {
		match self {
			Screen::Raster(_) => {}
			Screen::Gl(gl, _) => gl.release_memory(),
			#[cfg(any(target_os = "macos", target_os = "ios"))]
			Screen::Metal(metal, _) => metal.release_memory(),
		}
	}

	fn window_mut(&mut self) -> &mut sdl3::video::Window {
		match self {
			Screen::Raster(canvas) => canvas.window_mut(),
			Screen::Gl(_, window) => window,
			#[cfg(any(target_os = "macos", target_os = "ios"))]
			Screen::Metal(_, window) => window,
		}
	}
}

/// One frame of the loading screen, drawn before the app exists.
fn show_loading(
	screen: &mut Screen,
	creator: Option<&sdl3::render::TextureCreator<sdl3::video::WindowContext>>,
) -> Result<(), String> {
	let (pixel_w, pixel_h) = screen.window().size_in_pixels();
	let (width, height) = (pixel_w.max(1) as i32, pixel_h.max(1) as i32);
	let (canvas, creator) = match (screen, creator) {
		(Screen::Gl(gl, window), _) => {
			gl.frame(window, width, height, |canvas| {
				crate::loading::draw(canvas, width as f32, height as f32);
			});
			return Ok(());
		}
		#[cfg(any(target_os = "macos", target_os = "ios"))]
		(Screen::Metal(metal, _), _) => {
			metal.frame(|canvas| {
				crate::loading::draw(canvas, width as f32, height as f32);
			});
			return Ok(());
		}
		(Screen::Raster(canvas), Some(creator)) => (canvas, creator),
		(Screen::Raster(_), None) => return Ok(()),
	};
	let (Some(mut skia), Ok(mut texture)) = (
		window_surface(width, height),
		creator.create_texture_streaming(PixelFormat::ARGB8888, width as u32, height as u32),
	) else {
		return Ok(());
	};
	crate::loading::draw(skia.canvas(), width as f32, height as f32);
	if let Some(pixels) = skia.peek_pixels()
		&& let Some(bytes) = pixels.bytes()
	{
		texture
			.update(None, bytes, pixels.row_bytes())
			.map_err(|error| error.to_string())?;
	}
	canvas
		.copy(&texture, None, None)
		.map_err(|error| error.to_string())?;
	canvas.present();
	Ok(())
}

/// The window's icon (title bar, task bar): `assets/icon/icon.png`, built in.
fn set_icon(window: &mut sdl3::video::Window) {
	let Some(image) = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(include_bytes!(
		"../assets/icon/icon.png"
	))) else {
		return;
	};
	let (w, h) = (image.width(), image.height());
	let info = skia_safe::ImageInfo::new(
		(w, h),
		skia_safe::ColorType::RGBA8888,
		skia_safe::AlphaType::Unpremul,
		None,
	);
	let mut pixels = vec![0u8; (w * h * 4) as usize];
	if !image.read_pixels(
		&info,
		&mut pixels,
		(w * 4) as usize,
		(0, 0),
		skia_safe::image::CachingHint::Allow,
	) {
		return;
	}
	if let Ok(surface) = sdl3::surface::Surface::from_data(
		&mut pixels,
		w as u32,
		h as u32,
		(w * 4) as u32,
		sdl3::pixels::PixelFormat::RGBA32,
	) {
		window.set_icon(&surface);
	}
}

/// The time between frames while something moves, in milliseconds.
const FRAME: u32 = 16;
/// The time between frames when only ambient motion is left, in milliseconds (15 a second).
const AMBIENT_FRAME: u32 = 66;
/// The most pixels per design unit a frame is drawn with (`run_window`): a desktop window
/// stays under it; a phone's frame is drawn smaller and stretched by the GPU.
const MAX_RENDER_SCALE: f32 = 2.0;
/// How long frames go on after a window event (`run_window`).
const SETTLE: std::time::Duration = std::time::Duration::from_millis(600);
/// How far down a typed-in field may sit while a screen keyboard is up (share of the height).
const KEYBOARD_LINE: f32 = 0.55;

/// How long after the window's last change of size the game still draws without its kept
/// images (`Client::set_resizing`): each size wants every picture made again.
const RESIZING: std::time::Duration = std::time::Duration::from_millis(200);

/// The CPU path's picture: Skia draws into `surface`, copied into `texture` for the window.
struct Raster<'a> {
	creator: Option<&'a sdl3::render::TextureCreator<sdl3::video::WindowContext>>,
	texture: Option<sdl3::render::Texture<'a>>,
	surface: Option<skia_safe::Surface>,
	size: (i32, i32),
}

/// What a frame needs: the game, the window, the CPU path's picture. The loop holds it but
/// while it waits for events, so a frame can be drawn from inside the system's own loop too
/// (`Watch`).
struct Host<'a> {
	app: Box<dyn Client>,
	screen: Screen,
	raster: Raster<'a>,
	timing: arbiter_x_kit::anim::FrameStats,
	/// The window's size changed a moment ago: until then, and whether the game was told.
	resize_until: std::time::Instant,
	resizing: bool,
}

/// Where the table stands in the window: the window in pixels, pixels per window unit, and
/// the placement of the design in it.
struct Stand {
	pixels: (u32, u32),
	density: f32,
	placed: crate::Placement,
}

fn standing(screen: &Screen, canvas: &arbiter_x_kit::place::Canvas) -> Stand {
	let (window_w, _) = screen.window().size();
	let (pixel_w, pixel_h) = screen.window().size_in_pixels();
	let density = pixel_w as f32 / window_w.max(1) as f32;
	// The table stands in the safe area: on a phone drawn edge to edge, the status bar,
	// the navigation bar and any camera cutout keep only the background (the whole window
	// on a desktop).
	let insets = screen
		.window()
		.safe_area()
		.map_or((0.0, 0.0, 0.0, 0.0), |safe| {
			let (x, y) = (safe.x() as f32 * density, safe.y() as f32 * density);
			let right = (pixel_w as f32 - x - safe.width() as f32 * density).max(0.0);
			let bottom = (pixel_h as f32 - y - safe.height() as f32 * density).max(0.0);
			// Upright, the side insets are only the screen's rounded corners (the bars
			// and the cutout are above and below): the table keeps its full width.
			if pixel_h > pixel_w {
				(0.0, y, 0.0, bottom)
			} else {
				(x, y, right, bottom)
			}
		});
	Stand {
		pixels: (pixel_w, pixel_h),
		density,
		placed: crate::place(
			pixel_w as f32,
			pixel_h as f32,
			insets,
			// What the system says a density-independent pixel is here, in pixels.
			screen.window().display_scale().max(0.1),
			canvas,
		),
	}
}

/// Draws one frame of the game where `stand` places it, raised by `lift` pixels, and shows it.
fn draw_frame(host: &mut Host, stand: &Stand, lift: f32) -> Result<(), String> {
	let Host {
		app,
		screen,
		raster,
		timing,
		..
	} = host;
	let (pixel_w, pixel_h) = stand.pixels;
	let (scale, offset_x, offset_y) = (stand.placed.scale, stand.placed.x, stand.placed.y - lift);
	let drawing = std::time::Instant::now();
	let window_canvas = match screen {
		// On the GPU: every pixel, straight into the window's framebuffer.
		Screen::Gl(gl, window) => {
			let drawn = std::cell::Cell::new(std::time::Duration::ZERO);
			gl.frame(window, pixel_w as i32, pixel_h as i32, |frame| {
				frame.clear(theme::table());
				frame.save();
				frame.translate((offset_x, offset_y));
				frame.scale((scale, scale));
				app.draw(frame);
				frame.restore();
				drawn.set(drawing.elapsed());
			});
			log_frames(timing, drawn.get(), drawing.elapsed());
			return Ok(());
		}
		#[cfg(any(target_os = "macos", target_os = "ios"))]
		Screen::Metal(metal, _) => {
			let drawn = std::cell::Cell::new(std::time::Duration::ZERO);
			metal.frame(|frame| {
				frame.clear(theme::table());
				frame.save();
				frame.translate((offset_x, offset_y));
				frame.scale((scale, scale));
				app.draw(frame);
				frame.restore();
				drawn.set(drawing.elapsed());
			});
			log_frames(timing, drawn.get(), drawing.elapsed());
			return Ok(());
		}
		Screen::Raster(canvas) => canvas,
	};
	let Some(creator) = raster.creator else {
		return Ok(());
	};
	// On the CPU, frames are drawn at no more than `MAX_RENDER_SCALE` pixels per design
	// unit and the GPU stretches them to the window: a phone's screen has 3 or more, and
	// drawing them all on the CPU took 33 ms a frame.
	let render = (MAX_RENDER_SCALE / scale).min(1.0);
	let (width, height) = (
		(pixel_w as f32 * render).round().max(1.0) as i32,
		(pixel_h as f32 * render).round().max(1.0) as i32,
	);
	if raster.size != (width, height) {
		// BGRA explicitly, to match the SDL texture's ARGB8888 (bytes B, G, R, A): Skia's
		// native order is BGRA on Windows but RGBA on macOS, where red and blue swapped.
		raster.surface = window_surface(width, height);
		raster.texture = creator
			.create_texture_streaming(PixelFormat::ARGB8888, width as u32, height as u32)
			.ok();
		raster.size = (width, height);
	}
	let (Some(skia), Some(texture)) = (raster.surface.as_mut(), raster.texture.as_mut()) else {
		return Ok(());
	};
	let frame = skia.canvas();
	frame.clear(theme::table());
	frame.save();
	frame.translate((offset_x * render, offset_y * render));
	frame.scale((scale * render, scale * render));
	app.draw(frame);
	frame.restore();
	let drawn = drawing.elapsed();
	if let Some(pixels) = skia.peek_pixels()
		&& let Some(bytes) = pixels.bytes()
	{
		texture
			.update(None, bytes, pixels.row_bytes())
			.map_err(|error| error.to_string())?;
	}
	window_canvas
		.copy(texture, None, None)
		.map_err(|error| error.to_string())?;
	window_canvas.present();
	log_frames(timing, drawn, drawing.elapsed());
	Ok(())
}

/// What cannot wait for the loop to read its events, done from an SDL event watch, which is
/// called as the event comes. Frames while the window's edge is dragged: a desktop system
/// runs its own loop for the drag and the program's waits in it, so without them the window
/// shows its last frame, stretched, until the button is let go. And the running game put on
/// disk as a phone's system sends the app away or ends it: it may stop the app before the
/// loop reads another event.
struct Watch {
	/// The loop's `RefCell<Host>`, alive as long as the watch (`run_window` drops the watch
	/// first).
	host: *const (),
	/// The thread of the loop: the only one the host is touched from.
	thread: std::thread::ThreadId,
}

// SAFETY: the pointer is read only on the thread that made it (`thread` is checked first);
// SDL asks for `Send` because it may call a watch from the thread that pushes an event.
unsafe impl Send for Watch {}

impl Watch {
	/// The loop's host, on the loop's thread only.
	fn host(&self) -> Option<&std::cell::RefCell<Host<'_>>> {
		if std::thread::current().id() != self.thread {
			return None;
		}
		// SAFETY: `run_window` keeps the host alive and in place while the watch stands, and
		// this is its thread. The lifetime is the host's own (its texture borrows a creator
		// that outlives it); nothing is kept past the watch's call.
		Some(unsafe { &*self.host.cast::<std::cell::RefCell<Host<'_>>>() })
	}

	/// A frame at the window's new size.
	#[cfg(not(any(target_os = "android", target_os = "ios")))]
	fn resized(&self) {
		let Some(host) = self.host() else {
			return;
		};
		// The loop holds the host when it is not waiting: it draws its own frame then.
		let Ok(mut host) = host.try_borrow_mut() else {
			return;
		};
		if let Screen::Gl(gl, _) = &mut host.screen {
			gl.reset();
		}
		host.resize_until = std::time::Instant::now() + RESIZING;
		if !host.resizing {
			host.resizing = true;
			host.app.set_resizing(true);
		}
		let stand = standing(&host.screen, &host.app.canvas());
		crate::settle(host.app.as_mut(), &stand.placed);
		// A frame that could not be shown here is the loop's to report.
		let _ = draw_frame(&mut host, &stand, 0.0);
	}
}

impl sdl3::event::EventWatchCallback for Watch {
	fn callback(&mut self, event: Event) {
		match event {
			// The loop does the rest when it reads the event (and all of it when it holds
			// the host now, or when the system calls from another thread).
			Event::AppWillEnterBackground { .. } | Event::AppTerminating { .. } => {
				if let Some(host) = self.host()
					&& let Ok(host) = host.try_borrow()
				{
					host.app.flush_saves();
				}
			}
			#[cfg(not(any(target_os = "android", target_os = "ios")))]
			Event::Window {
				win_event:
					sdl3::event::WindowEvent::Resized(..)
					| sdl3::event::WindowEvent::PixelSizeChanged(..)
					| sdl3::event::WindowEvent::Exposed,
				..
			} => self.resized(),
			_ => {}
		}
	}
}

/// The window loop: Skia draws on the GPU (`gpu`, OpenGL: `gl.rs`), or into a CPU raster
/// surface copied into an SDL texture (when `gpu` is off or OpenGL can't be had). `load` makes
/// the app (reading the packs, which takes a while on a phone) once the window shows a
/// loading screen.
pub fn run_window(
	gpu: bool,
	load: impl FnOnce() -> Result<Box<dyn Client>, String>,
) -> Result<(), String> {
	// A phone: Back reaches the game (it is Esc), and the table stays upright.
	#[cfg(target_os = "android")]
	{
		sdl3::hint::set("SDL_ANDROID_TRAP_BACK_BUTTON", "1");
		sdl3::hint::set("SDL_ORIENTATIONS", "Portrait PortraitUpsideDown");
	}
	// The click that brings the window back to the front is a click too (macOS drops it).
	sdl3::hint::set("SDL_MOUSE_FOCUS_CLICKTHROUGH", "1");
	let sdl = sdl3::init().map_err(|error| error.to_string())?;
	let video = sdl.video().map_err(|error| error.to_string())?;
	// On Apple systems the GPU is Metal (AX_GL=1 asks for OpenGL, to compare the two).
	let metal = gpu
		&& cfg!(any(target_os = "macos", target_os = "ios"))
		&& std::env::var_os("AX_GL").is_none();
	let opengl = gpu && !metal;
	if opengl {
		crate::gl::request_context(&video);
	}
	let mut builder = video.window("AxTable", 1600, 900);
	builder.resizable().high_pixel_density().position_centered();
	if opengl {
		builder.opengl();
	}
	let mut window = builder.build().map_err(|error| error.to_string())?;
	set_icon(&mut window);
	// The GPU when asked and Metal or OpenGL works, else the CPU through SDL's renderer.
	let gl = if opengl {
		crate::gl::GlTarget::new(&video, &window)
	} else {
		None
	};
	#[cfg(any(target_os = "macos", target_os = "ios"))]
	let metal = if metal {
		crate::metal::MetalTarget::new(&window)
	} else {
		None
	};
	#[cfg(not(any(target_os = "macos", target_os = "ios")))]
	let metal = None::<std::convert::Infallible>;
	crate::about::set_drawing(if metal.is_some() {
		crate::about::Drawing::Metal
	} else if gl.is_some() {
		crate::about::Drawing::OpenGl
	} else {
		crate::about::Drawing::Cpu
	});
	crate::note(&format!("drawing on the {}", crate::about::drawing()));
	let mut screen = match (gl, metal) {
		(Some(gl), _) => Screen::Gl(gl, window),
		#[cfg(any(target_os = "macos", target_os = "ios"))]
		(None, Some(metal)) => Screen::Metal(metal, window),
		_ => Screen::Raster(window.into_canvas()),
	};
	let creator = match &screen {
		Screen::Raster(canvas) => Some(canvas.texture_creator()),
		_ => None,
	};
	let mut pump = sdl.event_pump().map_err(|error| error.to_string())?;
	// A few times: a phone's surface may not take the first frame yet.
	for _ in 0..3 {
		for _ in pump.poll_iter() {}
		show_loading(&mut screen, creator.as_ref())?;
	}
	// The loading screen is up: Android's splash may go (`android/java`, AxTableActivity).
	#[cfg(target_os = "android")]
	// SAFETY: a plain call into SDL once its Java side is up; 0x8000 is the first user command.
	unsafe {
		sdl3::sys::system::SDL_SendAndroidMessage(0x8000, 0);
	}
	let app = load()?;
	let host = std::cell::RefCell::new(Host {
		app,
		screen,
		raster: Raster {
			creator: creator.as_ref(),
			texture: None,
			surface: None,
			size: (0, 0),
		},
		timing: arbiter_x_kit::anim::FrameStats::default(),
		resize_until: std::time::Instant::now(),
		resizing: false,
	});
	let watch = sdl
		.event()
		.map_err(|error| error.to_string())?
		.add_event_watch(Watch {
			host: std::ptr::from_ref(&host).cast(),
			thread: std::thread::current().id(),
		});
	// The window size last logged (Android).
	#[cfg(target_os = "android")]
	let mut logged_size = (0, 0);
	let mut dirty = true;
	// The pointer's look as last set, and the system's cursor kept while it shows.
	let mut cursor = (
		arbiter_x_kit::hits::Cursor::Arrow,
		None::<sdl3::mouse::Cursor>,
	);
	let mut chime = crate::alert::Chime::new();
	let mut sounds = crate::sound::Player::new();
	let mut typing = false;
	let mut keyboard_shown = false;
	let mut fullscreen = false;
	let mut last_frame = std::time::Instant::now();
	// After the window is shown, resized, refocused or its renderer reset (a phone back from
	// the background or turned), frames go on for a moment: the first may be drawn before
	// the window can show it, and nothing else would draw again before the next touch.
	let mut settle_until = last_frame;
	// A phone or tablet showing another app: nothing is drawn (iOS ends an app that draws then).
	let mut background = false;
	// The window is minimized, hidden or wholly covered: nothing is drawn either.
	let mut unseen = false;
	// What ended the loop when it was not the player (a frame SDL could not show).
	let mut failure = None::<String>;
	loop {
		// The host is let go while the loop waits for events: a frame may be drawn from
		// inside the system's own loop meanwhile (`Watch`).
		let (wait, settling) = {
			let mut held = host.borrow_mut();
			let Host { app, screen, .. } = &mut *held;
			if app.quit() {
				break;
			}
			// The window follows the Fullscreen setting (F11 switches it).
			if app.fullscreen() != fullscreen {
				fullscreen = app.fullscreen();
				let _ = screen.window_mut().set_fullscreen(fullscreen);
			}
			// Text input only while a field has the keyboard (no IME popups otherwise).
			if app.wants_text() != typing {
				typing = app.wants_text();
				if typing {
					video.text_input().start(screen.window());
				} else {
					video.text_input().stop(screen.window());
				}
			}
			// While something moves, a frame every 16 ms: wait only for what is left of it (a
			// fixed wait on top of the drawing time makes the pace uneven).
			let settling = std::time::Instant::now() < settle_until;
			// Ambient motion alone (the menus' drifting wall) is drawn at a lower rate: it
			// follows no finger, and every frame costs a phone's CPU.
			let pace = if app.ambient_only() && !settling {
				AMBIENT_FRAME
			} else {
				FRAME
			};
			let wait = if app.animating() || settling {
				pace.saturating_sub(last_frame.elapsed().as_millis() as u32)
			} else {
				30
			};
			(wait, settling)
		};
		let mut events: Vec<Event> = if wait > 0 {
			pump.wait_event_timeout_ms(wait).into_iter().collect()
		} else {
			Vec::new()
		};
		events.extend(pump.poll_iter());
		let mut held = host.borrow_mut();
		// A size that stopped changing: the game keeps its pictures again.
		if held.resizing && std::time::Instant::now() >= held.resize_until {
			held.resizing = false;
			held.app.set_resizing(false);
			dirty = true;
		}
		let canvas = held.app.canvas();
		let stand = standing(&held.screen, &canvas);
		let Host {
			app,
			screen,
			raster,
			..
		} = &mut *held;
		let pixel_h = stand.pixels.1;
		let density = stand.density;
		#[cfg(target_os = "android")]
		if logged_size != stand.pixels {
			logged_size = stand.pixels;
			sdl3::log::log(&format!(
				"AxTable: window {:?} pixels {:?} density {density} safe {:?}",
				screen.window().size(),
				stand.pixels,
				screen.window().safe_area().ok(),
			));
		}
		let (scale, offset_x, offset_y) = (stand.placed.scale, stand.placed.x, stand.placed.y);
		// A screen keyboard covers the lower part of a phone: the table slides up so the field
		// being typed in stays above it (its height is not known; it rarely passes this line).
		let shown = typing && video.text_input().is_screen_keyboard_shown(screen.window());
		if shown != keyboard_shown {
			keyboard_shown = shown;
			dirty = true;
		}
		let lift = match app.text_focus_rect() {
			Some(field) if shown => {
				let bottom = offset_y + (field.bottom() + 12.0) * scale;
				(bottom - pixel_h as f32 * KEYBOARD_LINE).max(0.0)
			}
			_ => 0.0,
		};
		let offset_y = offset_y - lift;
		crate::settle(app.as_mut(), &stand.placed);
		let to_design = |x: f32, y: f32| {
			(
				(x * density - offset_x) / scale,
				(y * density - offset_y) / scale,
			)
		};
		let mut resized = false;
		for event in events {
			// Every event draws a frame, except a pointer move that changes nothing (which
			// must not cancel what an earlier event of the same batch asked for).
			let before = dirty;
			dirty = true;
			match event {
				Event::Quit { .. } => app.close(),
				// A phone's system ends the app: the running game goes to disk first.
				Event::AppTerminating { .. } => {
					app.flush_saves();
					app.close();
				}
				// A pack file dropped on the window is installed (Settings, Packs).
				Event::DropFile { filename, .. } => {
					app.files_opened(vec![std::path::PathBuf::from(filename)]);
				}
				Event::Window { win_event, .. } => {
					use sdl3::event::WindowEvent;
					settle_until = std::time::Instant::now() + SETTLE;
					match win_event {
						WindowEvent::Minimized | WindowEvent::Hidden | WindowEvent::Occluded => {
							unseen = true;
						}
						WindowEvent::Restored
						| WindowEvent::Shown
						| WindowEvent::Exposed
						| WindowEvent::Maximized
						| WindowEvent::FocusGained => unseen = false,
						// Nothing stays lit or zoomed where the pointer was.
						WindowEvent::MouseLeave => app.pointer_gone(),
						_ => {}
					}
					// A new size: the game draws without its kept pictures until it settles.
					if matches!(
						win_event,
						sdl3::event::WindowEvent::Resized(..)
							| sdl3::event::WindowEvent::PixelSizeChanged(..)
					) {
						resized = true;
					}
					// The window's framebuffer may be new (a phone back from the background, a
					// new size): the GPU surface is made again on the next frame.
					if let Screen::Gl(gl, _) = &mut *screen
						&& matches!(
							win_event,
							sdl3::event::WindowEvent::Shown
								| sdl3::event::WindowEvent::Restored
								| sdl3::event::WindowEvent::Exposed
								| sdl3::event::WindowEvent::PixelSizeChanged(..)
						) {
						gl.reset();
					}
				}
				// Leaving for another app: the running game goes to disk (the system may end
				// the app without a word), and drawing stops until it is back.
				Event::AppWillEnterBackground { .. } | Event::AppDidEnterBackground { .. } => {
					if !background {
						app.flush_saves();
						// What can be made again goes, so the system keeps the app longer.
						app.release_memory();
						screen.release_memory();
					}
					background = true;
				}
				// The system is short of memory: the caches go (art decodes again when drawn).
				Event::AppLowMemory { .. } => {
					crate::note("low memory: caches emptied");
					app.release_memory();
					screen.release_memory();
				}
				Event::AppWillEnterForeground { .. } | Event::AppDidEnterForeground { .. } => {
					background = false;
					settle_until = std::time::Instant::now() + SETTLE;
				}
				Event::RenderTargetsReset { .. } | Event::RenderDeviceReset { .. } => {
					// The texture's content (or the texture) is gone: made again.
					raster.texture = None;
					raster.size = (0, 0);
					settle_until = std::time::Instant::now() + SETTLE;
				}
				Event::MouseMotion { which, x, y, .. } => {
					let (x, y) = to_design(x, y);
					if which != sdl3::sys::touch::SDL_TOUCH_MOUSEID {
						app.mouse_moved();
					}
					dirty = app.pointer_moved(x, y) || before;
				}
				Event::MouseButtonDown {
					mouse_btn: MouseButton::Left,
					which,
					x,
					y,
					..
				} => {
					let (x, y) = to_design(x, y);
					if which == sdl3::sys::touch::SDL_TOUCH_MOUSEID {
						app.touched(x, y);
					} else {
						app.pressed(x, y);
					}
				}
				Event::MouseButtonUp {
					mouse_btn: MouseButton::Left,
					which,
					x,
					y,
					..
				} => {
					let (x, y) = to_design(x, y);
					app.released(x, y);
					// Tapping a field again brings back a keyboard the player put away.
					if app.wants_text()
						&& video.text_input().has_screen_keyboard_support()
						&& !video.text_input().is_screen_keyboard_shown(screen.window())
					{
						video.text_input().stop(screen.window());
						video.text_input().start(screen.window());
					}
					// A finger has no hover: nothing stays lit or zoomed where it lifted.
					if which == sdl3::sys::touch::SDL_TOUCH_MOUSEID {
						app.pointer_gone();
					}
				}
				Event::MouseButtonUp {
					mouse_btn: MouseButton::Right,
					x,
					y,
					..
				} => {
					let (x, y) = to_design(x, y);
					app.right_click(x, y);
				}
				Event::TextInput { text, .. } => app.text(&text),
				// Android's Back is Esc.
				Event::KeyDown {
					keycode: Some(Keycode::AcBack),
					repeat: false,
					..
				} => app.escape(),
				Event::KeyDown {
					keycode: Some(Keycode::F11),
					repeat: false,
					..
				} if !app.wants_text() => app.toggle_fullscreen(),
				// Every other key means what the kit says it does (`keys`): the focused
				// text's first, then the game's.
				Event::KeyDown {
					keycode: Some(key),
					scancode,
					keymod,
					repeat,
					..
				} => {
					let mods = mods(keymod);
					// A shortcut is its key's place on a layout that writes no Latin letter
					// there (Ctrl+C on a Cyrillic or Greek one).
					let named = named(key).or_else(|| {
						scancode
							.filter(|_| mods.command)
							.and_then(|code| arbiter_x_kit::keys::Named::of_letter(code.name()))
					});
					if let Some(named) = named
						&& (!repeat || repeats(named, app.wants_text()))
					{
						let _ = crate::client::key_down(&mut **app, named, mods);
					}
				}
				// The wheel as the system gives it: whole notches from a mouse, parts of one
				// from a touchpad, which then scrolls as far as the fingers went.
				Event::MouseWheel {
					y: turned,
					mouse_x,
					mouse_y,
					..
				} => {
					let (x, y) = to_design(mouse_x, mouse_y);
					app.wheel(x, y, turned);
				}
				// What the client does nothing with (a key let go, a finger's motion already
				// told as the pointer's) draws no frame.
				Event::Unknown { .. } => {}
				_ => dirty = before,
			}
		}
		let ticked = app.tick();
		let wanted = app.cursor();
		if wanted != cursor.0 {
			use arbiter_x_kit::hits::Cursor;
			use sdl3::mouse::SystemCursor;
			let system = match wanted {
				Cursor::Arrow => SystemCursor::Arrow,
				Cursor::Text => SystemCursor::IBeam,
				Cursor::Hand => SystemCursor::Hand,
			};
			let made = sdl3::mouse::Cursor::from_system(system).ok();
			if let Some(made) = &made {
				made.set();
			}
			cursor = (wanted, made);
		}
		if let Some(alert) = app.take_alert() {
			chime.call(screen.window().raw(), alert);
		}
		// What the game asked to be heard calls the player: it plays whether the window
		// shows or not, and the window's entry blinks while it is not in front.
		for cue in arbiter_x_kit::sound::take() {
			let window = screen.window().raw();
			if crate::sound::heard(cue, crate::alert::in_front(window)) {
				sounds.play(cue);
			}
			crate::alert::blink(window);
		}
		// The game chosen on the first screen takes the window, or that screen again (it is
		// sized at the loop's top).
		if let Some(next) = app.next() {
			*app = next;
			dirty = true;
			continue;
		}
		if ticked {
			dirty = true;
		}
		if background || unseen || !(dirty || app.animating() || settling) {
			continue;
		}
		dirty = false;
		last_frame = std::time::Instant::now();
		if resized {
			held.resize_until = std::time::Instant::now() + RESIZING;
			if !held.resizing {
				held.resizing = true;
				held.app.set_resizing(true);
			}
		}
		// The screen changed in this turn of the loop (a menu to its table): it is placed
		// again before it is drawn.
		let stand = if held.app.canvas() == canvas {
			stand
		} else {
			let stand = standing(&held.screen, &held.app.canvas());
			crate::settle(held.app.as_mut(), &stand.placed);
			stand
		};
		if let Err(error) = draw_frame(&mut held, &stand, lift) {
			failure = Some(error);
			break;
		}
	}
	// The watch goes before what it points at.
	drop(watch);
	let Host { app, screen, .. } = host.into_inner();
	// The running game is on disk before the app goes, even when a frame failed.
	app.flush_saves();
	// The GPU target goes while its window is still there (see `Screen`).
	drop(app);
	// What the thread keeps of pictures drawn on the GPU goes before the GPU does: left to the
	// thread's end, it would be freed with no OpenGL context, where Skia waits forever for
	// OpenGL to report no error (the program stayed, windowless, a core busy).
	arbiter_x_kit::cache::forget_thread();
	drop(screen);
	failure.map_or(Ok(()), Err)
}

/// Frame times on a phone, logged every 120 frames (`adb logcat -s SDL/APP`): the drawing,
/// and the whole frame with the copy to the screen (`arbiter_x_kit::anim::FrameStats`).
fn log_frames(
	stats: &mut arbiter_x_kit::anim::FrameStats,
	drawn: std::time::Duration,
	total: std::time::Duration,
) {
	if let Some(report) = stats.add(drawn, total, 120) {
		#[cfg(target_os = "android")]
		sdl3::log::log(&format!(
			"AxTable: frames drawn {:.1} ms, whole {:.1} ms, worst {:.1} ms",
			report.drawn_ms, report.total_ms, report.worst_ms,
		));
		// On a computer, only when asked: AX_FRAMES=1.
		#[cfg(not(target_os = "android"))]
		if std::env::var_os("AX_FRAMES").is_some() {
			eprintln!(
				"AxTable: frames drawn {:.1} ms, whole {:.1} ms, worst {:.1} ms",
				report.drawn_ms, report.total_ms, report.worst_ms,
			);
		}
	}
}

/// A key by what is written on it; none for one the client does nothing with.
fn named(key: Keycode) -> Option<arbiter_x_kit::keys::Named> {
	use arbiter_x_kit::keys::Named;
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

/// Whether `key` acts again while it is held down: every key but Escape in a text, and on
/// a screen only the keys that move (a held Return or letter acts once).
fn repeats(key: arbiter_x_kit::keys::Named, typing: bool) -> bool {
	use arbiter_x_kit::keys::Named;
	match key {
		Named::Escape => false,
		Named::Left
		| Named::Right
		| Named::Up
		| Named::Down
		| Named::PageUp
		| Named::PageDown
		| Named::Tab => true,
		_ => typing,
	}
}

/// What is held with a key.
fn mods(keymod: sdl3::keyboard::Mod) -> arbiter_x_kit::keys::Mods {
	use sdl3::keyboard::Mod;
	arbiter_x_kit::keys::Mods::of(
		keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD),
		keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD),
		keymod.intersects(Mod::LALTMOD | Mod::RALTMOD),
		keymod.intersects(Mod::LGUIMOD | Mod::RGUIMOD),
	)
}
