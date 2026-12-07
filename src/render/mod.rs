pub mod pipeline;
pub use pipeline::*;

use anyhow::Result;
use std::sync::Arc;
use wgpu::*;

/// Top-level renderer. Holds an Arc<Window> so the surface lifetime is 'static.
pub struct Renderer {
    pub device: Device,
    pub queue: Queue,
    // Surface<'static> requires the window to be kept alive for the same duration.
    // We store it in the struct so it's dropped together.
    _window: Arc<winit::window::Window>,
    pub surface: Surface<'static>,
    pub surface_config: SurfaceConfiguration,
    pub glass: pipeline::GlassPipeline,
}

impl Renderer {
    /// `window` must be wrapped in an Arc so we can extend its lifetime to 'static
    /// for the surface.  The window is kept alive by the Arc stored in `_window`.
    pub async fn new(
        window: Arc<winit::window::Window>,
        _glass_level: crate::config::GlassLevel,
    ) -> Result<Self> {
        let instance = Instance::new(InstanceDescriptor {
            backends: Backends::DX12 | Backends::VULKAN,
            dx12_shader_compiler: Dx12Compiler::Fxc,
            ..Default::default()
        });

        // SAFETY: Arc<Window> keeps the window alive for the entire lifetime of this
        // Renderer. We transmute the surface's borrow lifetime to 'static because the
        // window is stored in _window and will be dropped last (fields drop in order).
        let surface: Surface<'static> =
            unsafe { std::mem::transmute(instance.create_surface(window.as_ref())?) };

        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                power_preference: PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| anyhow::anyhow!("No GPU adapter found"))?;

        let (device, queue) = adapter
            .request_device(
                &DeviceDescriptor {
                    label: Some("isla-device"),
                    required_features: Features::empty(),
                    required_limits: Limits::downlevel_webgl2_defaults(),
                },
                None,
            )
            .await?;

        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let surface_config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width,
            height: size.height,
            present_mode: PresentMode::AutoVsync,
            alpha_mode: CompositeAlphaMode::PreMultiplied,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let glass = pipeline::GlassPipeline::new(&device, format, &_glass_level)?;

        Ok(Self {
            device,
            queue,
            _window: window,
            surface,
            surface_config,
            glass,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.surface_config.width = width;
        self.surface_config.height = height;
        self.surface.configure(&self.device, &self.surface_config);
    }

    /// Render one frame: glass pass, then `egui_pass` callback for the UI.
    pub fn render_frame(
        &mut self,
        uniforms: &pipeline::GlassUniforms,
        bg_view: Option<&TextureView>,
        blur_view: Option<&TextureView>,
        egui_pass: impl FnOnce(&mut CommandEncoder, &TextureView),
    ) -> Result<()> {
        let output = match self.surface.get_current_texture() {
            Ok(o) => o,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.surface_config);
                return Ok(());
            }
            Err(e) => anyhow::bail!("Surface error: {e}"),
        };
        let view = output
            .texture
            .create_view(&TextureViewDescriptor::default());

        let mut enc = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("isla-frame"),
            });

        self.glass.update_uniforms(&self.queue, uniforms);

        // Glass pass (clears to transparent, draws the glass material)
        {
            let mut rp = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("glass-pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.glass.draw(&mut rp, bg_view, blur_view);
        }

        // egui pass (loads existing colour, blends UI on top)
        egui_pass(&mut enc, &view);

        self.queue.submit(std::iter::once(enc.finish()));
        output.present();
        Ok(())
    }
}
