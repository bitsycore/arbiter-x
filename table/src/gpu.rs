//! GPU drawing in the browser: Skia's Graphite on a `wgpu` device, which runs on the browser's
//! WebGPU, else on WebGL2 (`skia-safe`'s `wgpu` feature; its shim `skia-wgpu` carries Skia's
//! Dawn backend over to `wgpu`). Set up as rust-skia's `wasm-wgpu-example` does. The page falls
//! back to the CPU raster (`web.rs`) when the browser has neither.

use std::cell::RefCell;
use std::collections::HashMap;

use skia_safe::gpu::{self, graphite};
use skia_safe::image::RequiredProperties;
use skia_safe::{AlphaType, Canvas, ColorType, Image, ImageInfo, wgpu};
use wasm_bindgen::prelude::*;

/// How many bytes of uploaded images stay on the GPU (card art: about 2 MB for a whole card
/// with its mipmaps, far less at the size of a hand or a grid). A phone's browser ends a
/// page that holds too much.
const IMAGE_BYTES: usize = 96 << 20;

/// Uploads the raster images Graphite draws (the card art) and keeps the most recent ones:
/// without a provider, Graphite drops draws of raster images.
#[derive(Default)]
struct Uploads {
	/// Texture images by (image id, mipmapped), with their bytes and the tick each was last
	/// used.
	cache: RefCell<HashMap<(u32, bool), (Image, usize, u64)>>,
	held: std::cell::Cell<usize>,
	tick: std::cell::Cell<u64>,
}

/// The bytes a texture of `image` takes, a third more with its mipmaps.
fn texture_bytes(image: &Image, mipmapped: bool) -> usize {
	let plain = image.width().max(0) as usize * image.height().max(0) as usize * 4;
	if mipmapped { plain + plain / 3 } else { plain }
}

impl graphite::ImageProvider for Uploads {
	fn find_or_create(
		&self,
		recorder: &graphite::BorrowedRecorder,
		image: &Image,
		required: RequiredProperties,
	) -> Option<Image> {
		let tick = self.tick.get() + 1;
		self.tick.set(tick);
		let key = (image.unique_id(), required.mipmapped);
		if let Some((cached, _, used)) = self.cache.borrow_mut().get_mut(&key) {
			*used = tick;
			return Some(cached.clone());
		}
		// Not borrowed across the upload: an upload may call the provider again.
		let bytes = texture_bytes(image, required.mipmapped);
		let uploaded = recorder.texture_from_image(image, required)?;
		let mut cache = self.cache.borrow_mut();
		let mut held = self.held.get() + bytes;
		// The least recently used go until the new one fits.
		while held > IMAGE_BYTES
			&& let Some(oldest) = cache
				.iter()
				.min_by_key(|(_, (_, _, used))| *used)
				.map(|(key, _)| *key)
			&& let Some((_, gone, _)) = cache.remove(&oldest)
		{
			held -= gone;
		}
		self.held.set(held);
		if let Some((_, old, _)) = cache.insert(key, (uploaded.clone(), bytes, tick)) {
			self.held.set(held - old);
		}
		Some(uploaded)
	}
}

/// The context's options: the recordings of the one recorder are played in the order they
/// were made, which lets Graphite keep its glyph and path atlases from a frame to the next
/// (it empties them after every frame otherwise, and fills them again); on WebGL2, no
/// multisampling inside Skia, as `make_wgpu` sets when it is given no options.
fn context_options(gl: bool) -> graphite::ContextOptions {
	let mut options = graphite::ContextOptions::new();
	// SAFETY: `ContextOptions` is a `repr(transparent)` handle over the bindings' struct
	// (skia-safe's `Handle`), which has no setter for these fields; `options` is ours alone.
	let native =
		unsafe { &mut *(&raw mut options).cast::<skia_bindings::skgpu_graphite_ContextOptions>() };
	native.fRequireOrderedRecordings = true;
	if gl {
		native.fInternalMultisampleCount = skia_bindings::skgpu_graphite_SampleCount::k1;
	}
	options
}

/// The image of a surface a cache finished drawing: the surface's own texture on Graphite
/// (its snapshot would copy it), a snapshot elsewhere.
fn whole_image(surface: &mut skia_safe::Surface) -> Image {
	graphite::surfaces::as_image(surface).unwrap_or_else(|| surface.image_snapshot())
}

/// A canvas that one Graphite context draws into through one `wgpu` device.
#[wasm_bindgen]
pub struct Gpu {
	surface: wgpu::Surface<'static>,
	device: wgpu::Device,
	queue: wgpu::Queue,
	config: wgpu::SurfaceConfiguration,
	context: graphite::Context,
	color_type: ColorType,
	/// Whether Skia may read and copy the canvas texture (not on WebGL2, whose canvas is only a
	/// render attachment); else it draws into `offscreen` and copies that onto the canvas.
	copyable: bool,
	/// Dropped before `recorder`, which made it.
	offscreen: Option<skia_safe::Surface>,
	recorder: graphite::Recorder,
	description: String,
}

#[wasm_bindgen]
impl Gpu {
	/// Sets up `backend` ("webgpu" or "webgl") on `canvas`, which must have no context yet.
	pub async fn create(canvas: web_sys::HtmlCanvasElement, backend: &str) -> Result<Gpu, String> {
		let backends = match backend {
			"webgpu" => wgpu::Backends::BROWSER_WEBGPU,
			"webgl" => wgpu::Backends::GL,
			other => return Err(format!("unknown backend `{other}`")),
		};
		let (width, height) = (canvas.width().max(1), canvas.height().max(1));
		let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
		descriptor.backends = backends;
		let instance = wgpu::Instance::new(descriptor);
		let surface = instance
			.create_surface(wgpu::SurfaceTarget::Canvas(canvas))
			.map_err(|error| error.to_string())?;
		let adapter = instance
			.request_adapter(&wgpu::RequestAdapterOptions {
				compatible_surface: Some(&surface),
				..Default::default()
			})
			.await
			.map_err(|error| error.to_string())?;
		let info = adapter.get_info();
		// WebGL2 cannot meet WebGPU's default limits.
		let required_limits = match info.backend {
			wgpu::Backend::Gl => {
				wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
			}
			_ => wgpu::Limits::default().using_resolution(adapter.limits()),
		};
		let (device, queue) = adapter
			.request_device(&wgpu::DeviceDescriptor {
				required_limits,
				..Default::default()
			})
			.await
			.map_err(|error| error.to_string())?;
		let mut config = surface
			.get_default_config(&adapter, width, height)
			.ok_or("the canvas does not support the adapter")?;
		// Skia renders into a texture without an sRGB view, as on the native backends.
		let capabilities = surface.get_capabilities(&adapter);
		if let Some(format) = capabilities.formats.iter().find(|f| !f.has_srgb_suffix()) {
			config.format = *format;
		}
		// Skia copies its target for layers and blend modes that read it. `wgpu` reports only
		// RENDER_ATTACHMENT for a WebGPU canvas, which also accepts these.
		let copy = wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING;
		config.usage |= match info.backend {
			wgpu::Backend::BrowserWebGpu => copy,
			_ => capabilities.usages & copy,
		};
		config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
		surface.configure(&device, &config);
		let color_type = match config.format {
			wgpu::TextureFormat::Bgra8Unorm => ColorType::BGRA8888,
			_ => ColorType::RGBA8888,
		};
		let description = format!("{:?} on {} ({:?})", info.backend, info.name, config.format);
		let options = context_options(info.backend == wgpu::Backend::Gl);
		let mut context = graphite::wgpu::context_factory::make_wgpu(&device, &queue, &options)
			.ok_or("no Graphite context for the device")?;
		arbiter_x_kit::cache::set_snapshot(whole_image);
		let mut options = graphite::RecorderOptions::new();
		options.set_image_provider(Uploads::default());
		let recorder = context.make_recorder(Some(&options)).ok_or("no recorder")?;
		let mut gpu = Gpu {
			copyable: config.usage.contains(copy),
			surface,
			device,
			queue,
			config,
			context,
			color_type,
			offscreen: None,
			recorder,
			description,
		};
		gpu.make_offscreen()?;
		Ok(gpu)
	}

	/// The backend, adapter and canvas format, for the console.
	pub fn description(&self) -> String {
		self.description.clone()
	}
}

impl Gpu {
	fn make_offscreen(&mut self) -> Result<(), String> {
		self.offscreen = None;
		if self.copyable {
			return Ok(());
		}
		let info = ImageInfo::new(
			(self.config.width as i32, self.config.height as i32),
			self.color_type,
			AlphaType::Premul,
			None,
		);
		self.offscreen = Some(
			graphite::surfaces::render_target(
				&mut self.recorder,
				&info,
				gpu::Mipmapped::No,
				None,
				Some("offscreen frame"),
			)
			.ok_or("no offscreen surface")?,
		);
		Ok(())
	}

	/// The canvas size in device pixels.
	pub fn resize(&mut self, width: u32, height: u32) {
		let (width, height) = (width.max(1), height.max(1));
		if (width, height) == (self.config.width, self.config.height) {
			return;
		}
		self.config.width = width;
		self.config.height = height;
		self.surface.configure(&self.device, &self.config);
		if let Err(error) = self.make_offscreen() {
			web_sys::console::error_1(&error.into());
		}
	}

	/// Draws one frame with `draw` and presents it. False when the canvas had no texture to draw
	/// in: it is set up again, and the frame is still to be drawn.
	pub fn frame(&mut self, draw: impl FnOnce(&Canvas)) -> Result<bool, String> {
		// A page cannot wait for the GPU: the context learns here which work has finished.
		self.context.check_async_work_completion();
		let (wgpu::CurrentSurfaceTexture::Success(frame)
		| wgpu::CurrentSurfaceTexture::Suboptimal(frame)) = self.surface.get_current_texture()
		else {
			// Lost or outdated (a resize, a `configure` the browser refused).
			self.surface.configure(&self.device, &self.config);
			return Ok(false);
		};
		let mut target = graphite::wgpu::surfaces::wrap_texture(
			&mut self.recorder,
			&frame.texture,
			self.color_type,
			None,
			None,
		)
		.ok_or("no Skia surface for the canvas texture")?;
		match &mut self.offscreen {
			Some(offscreen) => {
				draw(offscreen.canvas());
				// The offscreen texture itself, not a copy of it (`image_snapshot` copies).
				let image = graphite::surfaces::as_image(offscreen)
					.unwrap_or_else(|| offscreen.image_snapshot());
				target.canvas().draw_image(&image, (0, 0), None);
			}
			None => draw(target.canvas()),
		}
		let mut recording = self.recorder.snap().ok_or("no recording")?;
		self.context
			.insert_recording(&graphite::InsertRecordingInfo::new(&mut recording));
		self.context.submit(None);
		drop(target);
		self.queue.present(frame);
		Ok(true)
	}
}
