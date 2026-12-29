//! Drawing on the GPU: Skia's Ganesh on the window's OpenGL context (OpenGL ES 3 on a phone,
//! a core profile on macOS, the default elsewhere). The same `App::draw` runs on its canvas;
//! only the target changes. `desktop::run_window` falls back to the CPU raster when any step
//! here fails, and the Settings page's "Drawing" row turns it off.

use skia_safe::gpu::{self, DirectContext, SurfaceOrigin};
use skia_safe::{Canvas, ColorType, Surface};

/// GL_FRAMEBUFFER_BINDING: the framebuffer the window's frames go to.
const FRAMEBUFFER_BINDING: u32 = 0x8CA6;
/// GL_RGBA8: the framebuffer's pixel format.
const RGBA8: u32 = 0x8058;

/// Asks for the OpenGL context Skia needs, before the window is made.
pub fn request_context(video: &sdl3::VideoSubsystem) {
	let attr = video.gl_attr();
	attr.set_stencil_size(8);
	attr.set_double_buffer(true);
	if cfg!(any(target_os = "android", target_os = "ios")) {
		attr.set_context_profile(sdl3::video::GLProfile::GLES);
		attr.set_context_version(3, 0);
	} else if cfg!(target_os = "macos") {
		attr.set_context_profile(sdl3::video::GLProfile::Core);
		attr.set_context_version(3, 3);
	}
}

/// The window's GL context and Skia's GPU context, and the surface on its framebuffer.
pub struct GlTarget {
	// In the order they go: the surface, Skia's GPU context, then the OpenGL context they
	// draw with.
	surface: Option<Surface>,
	gr: DirectContext,
	/// Kept alive as long as Skia draws with it.
	_context: sdl3::video::GLContext,
	size: (i32, i32),
	fboid: u32,
	/// Frames drawn so far.
	frames: u64,
}

impl Drop for GlTarget {
	/// Skia frees what it holds on the GPU while the OpenGL context is still there, then is
	/// cut from it: a picture that outlives the window frees nothing through OpenGL.
	fn drop(&mut self) {
		self.surface = None;
		self.gr.release_resources_and_abandon();
	}
}

impl GlTarget {
	/// A GPU target on `window` (made with `opengl()` after `request_context`), or `None`
	/// when the context, Skia's interface or its GPU context can't be made.
	pub fn new(video: &sdl3::VideoSubsystem, window: &sdl3::video::Window) -> Option<GlTarget> {
		let context = window.gl_create_context().ok()?;
		window.gl_make_current(&context).ok()?;
		// Frames wait for the screen's refresh (no tearing, no wasted frames).
		let _ = video.gl_set_swap_interval(sdl3::video::SwapInterval::VSync);
		let load = |name: &str| -> *const std::ffi::c_void {
			video
				.gl_get_proc_address(name)
				.map_or(std::ptr::null(), |function| {
					function as *const std::ffi::c_void
				})
		};
		let interface = gpu::gl::Interface::new_load_with(load)?;
		let gr = gpu::direct_contexts::make_gl(interface, None)?;
		// The framebuffer the window draws to (0 on most systems).
		let mut fboid: i32 = 0;
		if let Some(get) = video.gl_get_proc_address("glGetIntegerv") {
			// SAFETY: glGetIntegerv(GLenum, GLint*) from the current context, writing one int.
			unsafe {
				let get: unsafe extern "C" fn(u32, *mut i32) = std::mem::transmute(get);
				get(FRAMEBUFFER_BINDING, &mut fboid);
			}
		}
		Some(GlTarget {
			_context: context,
			gr,
			surface: None,
			size: (0, 0),
			fboid: fboid.max(0) as u32,
			frames: 0,
		})
	}

	/// Frees Skia's GPU resources (low memory, the app in the background).
	pub fn release_memory(&mut self) {
		self.gr.free_gpu_resources();
	}

	/// Draws one frame of `width` by `height` pixels with `draw`, then shows it. False when
	/// Skia could not make the surface (the frame is lost).
	pub fn frame(
		&mut self,
		window: &sdl3::video::Window,
		width: i32,
		height: i32,
		draw: impl FnOnce(&Canvas),
	) -> bool {
		if self.surface.is_none() || self.size != (width, height) {
			self.surface = self.make_surface(width, height);
			self.size = (width, height);
		}
		let Some(surface) = self.surface.as_mut() else {
			return false;
		};
		draw(surface.canvas());
		self.frames += 1;
		// AX_GL_SHOT=FILE.png saves the 60th frame read back from the GPU (a check that
		// the GPU path draws, without capturing the screen).
		if self.frames == 60
			&& let Some(path) = std::env::var_os("AX_GL_SHOT")
			&& let Some(png) = surface.image_snapshot().encode(
				Some(&mut self.gr),
				skia_safe::EncodedImageFormat::PNG,
				None,
			) {
			let _ = std::fs::write(path, png.as_bytes());
		}
		let _ = self.gr.flush_and_submit();
		window.gl_swap_window();
		true
	}

	/// Forgets the surface (the window's framebuffer may have changed: a phone back from the
	/// background); the next frame makes it again.
	pub fn reset(&mut self) {
		self.surface = None;
		self.gr.reset(None);
	}

	fn make_surface(&mut self, width: i32, height: i32) -> Option<Surface> {
		let info = gpu::gl::FramebufferInfo {
			fboid: self.fboid,
			format: RGBA8,
			..Default::default()
		};
		let target = gpu::backend_render_targets::make_gl((width, height), 0, 8, info);
		gpu::surfaces::wrap_backend_render_target(
			&mut self.gr,
			&target,
			SurfaceOrigin::BottomLeft,
			ColorType::RGBA8888,
			None,
			None,
		)
	}
}
