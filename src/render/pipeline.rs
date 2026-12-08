use crate::config::GlassLevel;
use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use wgpu::*;

/// Must match the layout in glass.wgsl
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GlassUniforms {
    pub island_rect: [f32; 4], // offset  0 — 16 bytes
    pub corner_radius: f32,    // offset 16 —  4 bytes
    pub blur_strength: f32,    // offset 20 —  4 bytes
    pub refraction_mag: f32,   // offset 24 —  4 bytes
    pub _pad0: f32,            // offset 28 —  4 bytes  (WGSL vec2 align=8 → pad to 32)
    pub cursor_pos: [f32; 2],  // offset 32 —  8 bytes
    pub _pad1: [f32; 2],       // offset 40 —  8 bytes  (WGSL vec4 align=16 → pad to 48)
    pub tint_color: [f32; 4],  // offset 48 — 16 bytes
    pub dark_mode: f32,        // offset 64 —  4 bytes
    pub island_aspect: f32,    // offset 68 —  pill_w / pill_h (screen-space aspect ratio)
    pub time: f32,             // offset 72 —  4 bytes
    pub glass_level: u32,      // offset 76 —  4 bytes
                               // Total: 80 bytes — matches GlassUniforms in glass.wgsl
}

impl Default for GlassUniforms {
    fn default() -> Self {
        Self {
            island_rect: [0.1, 0.1, 0.8, 0.8],
            corner_radius: 0.5,
            blur_strength: 12.0,
            refraction_mag: 0.015,
            _pad0: 0.0,
            cursor_pos: [0.5, 0.5],
            _pad1: [0.0, 0.0],
            tint_color: [0.1, 0.1, 0.12, 0.72],
            dark_mode: 1.0,
            island_aspect: 3.89, // compact pill default: 140/36
            time: 0.0,
            glass_level: 1,
        }
    }
}

/// Wraps the glass render pipeline + bind group.
pub struct GlassPipeline {
    pipeline: RenderPipeline,
    uniform_buf: Buffer,
    bind_group: BindGroup,
    // Kept alive so the bind group stays valid; never accessed directly.
    _fallback_tex: Texture,
    fallback_view: TextureView,
    fallback_smp: Sampler,
    bind_group_layout: BindGroupLayout,
}

impl GlassPipeline {
    pub fn new(device: &Device, format: TextureFormat, _level: &GlassLevel) -> Result<Self> {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("glass-shader"),
            source: ShaderSource::Wgsl(include_str!("shaders/glass.wgsl").into()),
        });

        let uniform_buf = device.create_buffer(&BufferDescriptor {
            label: Some("glass-uniforms"),
            size: std::mem::size_of::<GlassUniforms>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // 1×1 fallback texture
        let fallback_tex = device.create_texture(&TextureDescriptor {
            label: Some("glass-fallback"),
            size: Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let fallback_view = fallback_tex.create_view(&TextureViewDescriptor::default());
        let fallback_smp = device.create_sampler(&SamplerDescriptor {
            label: Some("glass-smp"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });

        let bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("glass-bgl"),
            entries: &[
                // binding 0: uniform
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 1: bg_tex
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 2: bg_smp
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
                // binding 3: blur_tex
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 4: blur_smp
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bind_group = Self::make_bind_group(
            device,
            &bgl,
            &uniform_buf,
            &fallback_view,
            &fallback_view,
            &fallback_smp,
        );

        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("glass-layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("glass-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[],
            },
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview: None,
        });

        Ok(Self {
            pipeline,
            uniform_buf,
            bind_group,
            bind_group_layout: bgl,
            _fallback_tex: fallback_tex,
            fallback_view,
            fallback_smp,
        })
    }

    pub fn update_uniforms(&self, queue: &Queue, u: &GlassUniforms) {
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(u));
    }

    /// Rebuild the bind group with actual captured textures.
    /// Call this once per frame before draw() when bg/blur are available.
    pub fn set_textures(&mut self, device: &Device, bg: &TextureView, blur: &TextureView) {
        self.bind_group = Self::make_bind_group(
            device,
            &self.bind_group_layout,
            &self.uniform_buf,
            bg,
            blur,
            &self.fallback_smp,
        );
    }

    /// Reset bind group back to fallback textures (e.g. when not High level).
    pub fn clear_textures(&mut self, device: &Device) {
        self.bind_group = Self::make_bind_group(
            device,
            &self.bind_group_layout,
            &self.uniform_buf,
            &self.fallback_view,
            &self.fallback_view,
            &self.fallback_smp,
        );
    }

    pub fn draw<'a>(&'a self, rp: &mut RenderPass<'a>) {
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &self.bind_group, &[]);
        rp.draw(0..3, 0..1);
    }

    fn make_bind_group(
        device: &Device,
        bgl: &BindGroupLayout,
        uniform_buf: &Buffer,
        bg_view: &TextureView,
        blur_view: &TextureView,
        smp: &Sampler,
    ) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some("glass-bg"),
            layout: bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(bg_view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Sampler(smp),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::TextureView(blur_view),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::Sampler(smp),
                },
            ],
        })
    }
}
