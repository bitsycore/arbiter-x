//! Drawing on the GPU on Apple systems: Skia's Ganesh on Metal, in the Metal view SDL makes
//! for the window (macOS, iPad, iPhone; OpenGL is deprecated on all three). The same
//! `App::draw` runs on its canvas, as with `gl.rs`. `desktop::run_window` falls back to the
//! CPU raster when any step here fails.

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_metal::{
	MTLCommandBuffer, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable,
	MTLPixelFormat,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use skia_safe::gpu::{self, DirectContext, SurfaceOrigin, mtl};
use skia_safe::{Canvas, ColorType};

/// The window's Metal view and layer, the command queue frames are shown with, and Skia's GPU
/// context on the same device.
pub struct MetalTarget {
	view: sdl3::sys::metal::SDL_MetalView,
	layer: Retained<CAMetalLayer>,
	queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
	gr: DirectContext,
	/// Frames drawn so far.
	frames: u64,
}

impl MetalTarget {
	/// A GPU target on `window`, or `None` when there is no Metal device or Skia can't use it.
	pub fn new(window: &sdl3::video::Window) -> Option<MetalTarget> {
		let device = MTLCreateSystemDefaultDevice()?;
		let queue = device.newCommandQueue()?;
		// SAFETY: a live SDL window; the view is destroyed in `drop`, before the window (the
		// target is the second field of `Screen::Metal`).
		let view = unsafe { sdl3::sys::metal::SDL_Metal_CreateView(window.raw()) };
		if view.is_null() {
			return None;
		}
		// SAFETY: SDL returns the view's CAMetalLayer (or null), kept alive by the view;
		// retained here for as long as frames are drawn.
		let layer = unsafe {
			let layer = sdl3::sys::metal::SDL_Metal_GetLayer(view).cast::<CAMetalLayer>();
			Retained::retain(layer)
		};
		let Some(layer) = layer else {
			// SAFETY: the view made above, used by nothing else.
			unsafe { sdl3::sys::metal::SDL_Metal_DestroyView(view) };
			return None;
		};
		layer.setDevice(Some(&device));
		layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
		// Skia reads the frame back for some blends (and for `AX_GL_SHOT`).
		layer.setFramebufferOnly(false);
		// SAFETY: the device and the queue outlive Skia's context (Skia retains both).
		let backend = unsafe {
			mtl::BackendContext::new(
				Retained::as_ptr(&device) as mtl::Handle,
				Retained::as_ptr(&queue) as mtl::Handle,
			)
		};
		let gr = gpu::direct_contexts::make_metal(&backend, None)?;
		Some(MetalTarget {
			view,
			layer,
			queue,
			gr,
			frames: 0,
		})
	}

	/// Frees Skia's GPU resources (low memory, the app in the background).
	pub fn release_memory(&mut self) {
		self.gr.free_gpu_resources();
	}

	/// Draws one frame with `draw` on the layer's next drawable, then shows it. False when
	/// there was no drawable or Skia could not wrap it (the frame is lost). SDL keeps the
	/// drawable at the window's size in pixels.
	pub fn frame(&mut self, draw: impl FnOnce(&Canvas)) -> bool {
		// The drawable and the command buffer are autoreleased: freed at the end of each frame.
		autoreleasepool(|_| {
			let Some(drawable) = self.layer.nextDrawable() else {
				return false;
			};
			let size = self.layer.drawableSize();
			let texture = drawable.texture();
			// SAFETY: the drawable's texture, alive until the drawable is shown below.
			let info = unsafe { mtl::TextureInfo::new(Retained::as_ptr(&texture) as mtl::Handle) };
			let target = gpu::backend_render_targets::make_mtl(
				(size.width as i32, size.height as i32),
				&info,
			);
			let Some(mut surface) = gpu::surfaces::wrap_backend_render_target(
				&mut self.gr,
				&target,
				SurfaceOrigin::TopLeft,
				ColorType::BGRA8888,
				None,
				None,
			) else {
				return false;
			};
			draw(surface.canvas());
			self.frames += 1;
			// AX_GL_SHOT=FILE.png saves the 60th frame read back from the GPU, as the
			// OpenGL target does.
			if self.frames == 60
				&& let Some(path) = std::env::var_os("AX_GL_SHOT")
				&& let Some(png) = surface.image_snapshot().encode(
					Some(&mut self.gr),
					skia_safe::EncodedImageFormat::PNG,
					None,
				) {
				let _ = std::fs::write(path, png.as_bytes());
			}
			if self.gr.flush_and_submit().is_err() {
				return false;
			}
			drop(surface);
			let Some(commands) = self.queue.commandBuffer() else {
				return false;
			};
			let drawable: Retained<ProtocolObject<dyn MTLDrawable>> = (&drawable).into();
			commands.presentDrawable(&drawable);
			commands.commit();
			true
		})
	}
}

impl Drop for MetalTarget {
	fn drop(&mut self) {
		// SAFETY: the view made in `new`, destroyed once, while its window still exists.
		unsafe { sdl3::sys::metal::SDL_Metal_DestroyView(self.view) };
	}
}
