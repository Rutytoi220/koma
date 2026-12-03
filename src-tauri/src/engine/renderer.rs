use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{ColorType, ImageEncoder};

use super::color::{load_image_to_linear_f16, EngineError};
use super::types::{
    Adjustments, CompareMode, ExportFormat, ExportOptions, HistogramData, ImageMetadata,
    ViewTransform, ViewportBounds,
};

const HISTOGRAM_SIZE: u32 = 256;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ShaderUniforms {
    transform_scale: [f32; 2],
    transform_offset: [f32; 2],
    tex_size: [f32; 2],
    compare_mode: u32,
    split_pos: f32,
    apply_srgb_encode: u32,
    exposure: f32,
    brilliance: f32,
    highlights: f32,
    shadows: f32,
    contrast: f32,
    brightness: f32,
    black_point: f32,
    saturation: f32,
    vibrance: f32,
    warmth: f32,
    tint: f32,
    sharpness: f32,
    vignette_intensity: f32,
    vignette_radius: f32,
    _pad: f32,
}

impl ShaderUniforms {
    fn from_params(
        adj: &Adjustments,
        transform_scale: [f32; 2],
        transform_offset: [f32; 2],
        tex_size: [f32; 2],
        compare_mode: CompareMode,
        split_pos: f32,
        apply_srgb_encode: bool,
    ) -> Self {
        Self {
            transform_scale,
            transform_offset,
            tex_size,
            compare_mode: compare_mode as u32,
            split_pos,
            apply_srgb_encode: u32::from(apply_srgb_encode),
            exposure: adj.exposure,
            brilliance: adj.brilliance,
            highlights: adj.highlights,
            shadows: adj.shadows,
            contrast: adj.contrast,
            brightness: adj.brightness,
            black_point: adj.black_point,
            saturation: adj.saturation,
            vibrance: adj.vibrance,
            warmth: adj.warmth,
            tint: adj.tint,
            sharpness: adj.sharpness,
            vignette_intensity: adj.vignette_intensity,
            vignette_radius: adj.vignette_radius,
            _pad: 0.0,
        }
    }
}

struct SurfaceState {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    cutout_only: bool,
}

struct LoadedGpuImage {
    metadata: ImageMetadata,
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

pub struct ApertureEngine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_state: Option<SurfaceState>,

    // Render pipeline for live surface (sRGB or non-sRGB depending on surface)
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buffer: wgpu::Buffer,
    surface_pipeline: Option<wgpu::RenderPipeline>,
    offscreen_pipeline: wgpu::RenderPipeline,

    // Histogram compute pipeline & resources
    _hist_render_tex: wgpu::Texture,
    hist_render_view: wgpu::TextureView,
    hist_compute_pipeline: wgpu::ComputePipeline,
    hist_bind_group: wgpu::BindGroup,
    hist_storage_buffer: wgpu::Buffer,
    hist_staging_buffer: wgpu::Buffer,

    // Currently loaded image
    loaded: Option<LoadedGpuImage>,
}

impl ApertureEngine {
    /// Initialize a headless `wgpu` engine (no window surface). Useful for tests and batch export.
    pub fn new_headless() -> Result<Self, EngineError> {
        let instance = Self::create_instance();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok_or(EngineError::NoAdapter)?;

        Self::init_with_adapter(adapter, None, false)
    }

    /// Initialize `wgpu` attached to a native window surface (Wayland / X11).
    pub fn new_with_surface(
        target: wgpu::SurfaceTarget<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, EngineError> {
        let instance = Self::create_instance();
        let surface = instance
            .create_surface(target)
            .map_err(|e| EngineError::SurfaceCreate(e.to_string()))?;

        Self::init_with_instance_and_surface(instance, surface, width, height, false)
    }

    /// Initialize `wgpu` from an unsafe raw surface target (e.g., a Wayland `wl_subsurface`).
    ///
    /// # Safety
    /// The caller must ensure the underlying display/window handles remain valid for the lifetime
    /// of the `ApertureEngine`.
    pub unsafe fn new_with_raw_surface(
        target: wgpu::SurfaceTargetUnsafe,
        width: u32,
        height: u32,
        cutout_only: bool,
    ) -> Result<Self, EngineError> {
        let instance = Self::create_instance();
        let surface = unsafe { instance.create_surface_unsafe(target) }
            .map_err(|e| EngineError::SurfaceCreate(e.to_string()))?;

        Self::init_with_instance_and_surface(instance, surface, width, height, cutout_only)
    }

    fn init_with_instance_and_surface(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
        cutout_only: bool,
    ) -> Result<Self, EngineError> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or(EngineError::NoAdapter)?;

        Self::init_with_adapter(adapter, Some((surface, width.max(1), height.max(1))), cutout_only)
    }

    fn create_instance() -> wgpu::Instance {
        wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        })
    }

    fn init_with_adapter(
        adapter: wgpu::Adapter,
        surface_init: Option<(wgpu::Surface<'static>, u32, u32)>,
        cutout_only: bool,
    ) -> Result<Self, EngineError> {
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("Aperture GPU Device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| EngineError::DeviceRequest(e.to_string()))?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Aperture Color Pipeline Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let hist_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Aperture Histogram Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("histogram.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Aperture Image BindGroupLayout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Aperture Render Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let offscreen_format = wgpu::TextureFormat::Rgba8Unorm;
        let offscreen_pipeline =
            Self::create_render_pipeline(&device, &pipeline_layout, &shader, offscreen_format);

        let surface_state;
        let surface_pipeline;
        if let Some((surface, w, h)) = surface_init {
            let caps = surface.get_capabilities(&adapter);
            let format = caps
                .formats
                .iter()
                .copied()
                .find(|f| f.is_srgb())
                .unwrap_or(caps.formats[0]);

            let alpha_mode = caps
                .alpha_modes
                .iter()
                .copied()
                .find(|m| *m == wgpu::CompositeAlphaMode::PreMultiplied)
                .or_else(|| {
                    caps.alpha_modes
                        .iter()
                        .copied()
                        .find(|m| *m == wgpu::CompositeAlphaMode::PostMultiplied)
                })
                .unwrap_or(caps.alpha_modes[0]);

            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: w.max(1),
                height: h.max(1),
                present_mode: wgpu::PresentMode::Fifo,
                alpha_mode,
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
            };
            surface.configure(&device, &config);
            surface_pipeline = Some(Self::create_render_pipeline(
                &device,
                &pipeline_layout,
                &shader,
                format,
            ));
            surface_state = Some(SurfaceState {
                surface,
                config,
                cutout_only,
            });
        } else {
            surface_state = None;
            surface_pipeline = None;
        }

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Aperture Linear Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let initial_uniforms = ShaderUniforms::from_params(
            &Adjustments::default(),
            [1.0, 1.0],
            [0.0, 0.0],
            [1.0, 1.0],
            CompareMode::Edited,
            0.5,
            false,
        );
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Aperture Uniform Buffer"),
            size: std::mem::size_of::<ShaderUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&initial_uniforms));

        // Histogram offscreen 256x256 render target + compute pipeline
        let hist_render_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Aperture Histogram Target"),
            size: wgpu::Extent3d {
                width: HISTOGRAM_SIZE,
                height: HISTOGRAM_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: offscreen_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let hist_render_view = hist_render_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let hist_buf_size = (1024 * std::mem::size_of::<u32>()) as u64;
        let hist_storage_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Aperture Histogram Storage Buffer"),
            size: hist_buf_size,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hist_staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Aperture Histogram Staging Buffer"),
            size: hist_buf_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let hist_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Aperture Histogram BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let hist_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Aperture Histogram BindGroup"),
            layout: &hist_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&hist_render_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: hist_storage_buffer.as_entire_binding(),
                },
            ],
        });

        let hist_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Aperture Histogram Pipeline Layout"),
            bind_group_layouts: &[&hist_bgl],
            push_constant_ranges: &[],
        });

        let hist_compute_pipeline =
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Aperture Histogram Compute Pipeline"),
                layout: Some(&hist_pl),
                module: &hist_shader,
                entry_point: Some("cs_main"),
                compilation_options: Default::default(),
                cache: None,
            });

        Ok(Self {
            device,
            queue,
            surface_state,
            bind_group_layout,
            sampler,
            uniform_buffer,
            surface_pipeline,
            offscreen_pipeline,
            _hist_render_tex: hist_render_tex,
            hist_render_view,
            hist_compute_pipeline,
            hist_bind_group,
            hist_storage_buffer,
            hist_staging_buffer,
            loaded: None,
        })
    }

    fn create_render_pipeline(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Aperture Render Pipeline"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    }

    /// Resize the native window surface safely (guards against zero-sized Wayland/X11 surfaces).
    pub fn resize_surface(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        if let Some(ss) = &mut self.surface_state {
            if ss.config.width != width || ss.config.height != height {
                ss.config.width = width;
                ss.config.height = height;
                ss.surface.configure(&self.device, &ss.config);
            }
        }
    }

    /// Load an image from disk once into a GPU `Rgba16Float` texture in linear color space.
    pub fn load_image(&mut self, path: &Path) -> Result<ImageMetadata, EngineError> {
        let loaded = load_image_to_linear_f16(path)?;
        let width = loaded.metadata.width;
        let height = loaded.metadata.height;

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Aperture Source Rgba16Float Texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&loaded.rgba16f),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 8), // 4 channels * 2 bytes (f16)
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Aperture Source BindGroup"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
            ],
        });

        let metadata = loaded.metadata.clone();
        self.loaded = Some(LoadedGpuImage {
            metadata: loaded.metadata,
            _texture: texture,
            bind_group,
        });

        Ok(metadata)
    }

    pub fn metadata(&self) -> Option<&ImageMetadata> {
        self.loaded.as_ref().map(|l| &l.metadata)
    }

    /// Render the edited image directly onto the native window surface inside the HTML cutout.
    pub fn render_to_surface(
        &mut self,
        adj: &Adjustments,
        viewport: &ViewportBounds,
        transform: &ViewTransform,
    ) -> Result<(), EngineError> {
        let Some(ss) = &mut self.surface_state else {
            return Ok(());
        };
        let Some(pipeline) = &self.surface_pipeline else {
            return Ok(());
        };
        if ss.cutout_only && self.loaded.is_none() {
            return Ok(());
        }

        let target_w = if ss.cutout_only {
            (viewport.width.round() as u32).max(1)
        } else {
            viewport.window_width.max(1)
        };
        let target_h = if ss.cutout_only {
            (viewport.height.round() as u32).max(1)
        } else {
            viewport.window_height.max(1)
        };

        if ss.config.width != target_w || ss.config.height != target_h {
            ss.config.width = target_w;
            ss.config.height = target_h;
            ss.surface.configure(&self.device, &ss.config);
        }

        let frame = match ss.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                ss.surface.configure(&self.device, &ss.config);
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(EngineError::SurfaceCreate(e.to_string())),
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Aperture Surface Render Encoder"),
            });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Aperture Surface Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.004,
                            g: 0.004,
                            b: 0.005,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            if let Some(loaded) = &self.loaded {
                let surf_w = ss.config.width as f32;
                let surf_h = ss.config.height as f32;
                let (vx, vy, vw, vh) = if ss.cutout_only {
                    (0.0, 0.0, surf_w.max(1.0), surf_h.max(1.0))
                } else {
                    let vx = viewport.x.clamp(0.0, surf_w);
                    let vy = viewport.y.clamp(0.0, surf_h);
                    let vw = viewport.width.clamp(1.0, (surf_w - vx).max(1.0));
                    let vh = viewport.height.clamp(1.0, (surf_h - vy).max(1.0));
                    (vx, vy, vw, vh)
                };

                let img_w = loaded.metadata.width as f32;
                let img_h = loaded.metadata.height as f32;
                let img_aspect = img_w / img_h.max(1.0);
                let vp_aspect = vw / vh.max(1.0);

                let (fit_x, fit_y) = if img_aspect > vp_aspect {
                    (1.0, vp_aspect / img_aspect)
                } else {
                    (img_aspect / vp_aspect, 1.0)
                };

                let scale = [fit_x * transform.zoom, fit_y * transform.zoom];
                let offset = [
                    (transform.pan_x * 2.0) / vw.max(1.0),
                    -(transform.pan_y * 2.0) / vh.max(1.0),
                ];

                let uniforms = ShaderUniforms::from_params(
                    adj,
                    scale,
                    offset,
                    [img_w, img_h],
                    transform.compare_mode,
                    transform.split_pos,
                    !ss.config.format.is_srgb(),
                );
                self.queue
                    .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

                rpass.set_pipeline(pipeline);
                rpass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
                rpass.set_scissor_rect(
                    vx.floor() as u32,
                    vy.floor() as u32,
                    vw.ceil() as u32,
                    vh.ceil() as u32,
                );
                rpass.set_bind_group(0, &loaded.bind_group, &[]);
                rpass.draw(0..6, 0..1);
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        Ok(())
    }

    /// Compute a 256-bin RGB + Luminance histogram on the GPU via a downsampled pass + compute shader.
    pub fn compute_histogram(&mut self, adj: &Adjustments) -> Result<HistogramData, EngineError> {
        let Some(loaded) = &self.loaded else {
            return Ok(HistogramData::default());
        };

        let uniforms = ShaderUniforms::from_params(
            adj,
            [1.0, 1.0],
            [0.0, 0.0],
            [loaded.metadata.width as f32, loaded.metadata.height as f32],
            CompareMode::Edited,
            0.5,
            true,
        );
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        // Zero the atomic histogram buffer
        let zeros = [0u32; 1024];
        self.queue
            .write_buffer(&self.hist_storage_buffer, 0, bytemuck::cast_slice(&zeros));

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Aperture Histogram Encoder"),
            });

        // 1. Render downsampled 256x256 edited image
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Aperture Histogram Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hist_render_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&self.offscreen_pipeline);
            rpass.set_bind_group(0, &loaded.bind_group, &[]);
            rpass.draw(0..6, 0..1);
        }

        // 2. Dispatch compute shader (256 / 16 = 16 workgroups per axis)
        {
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Aperture Histogram Compute Pass"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&self.hist_compute_pipeline);
            cpass.set_bind_group(0, &self.hist_bind_group, &[]);
            let wg = HISTOGRAM_SIZE.div_ceil(16);
            cpass.dispatch_workgroups(wg, wg, 1);
        }

        // 3. Copy storage buffer to staging buffer for readback
        encoder.copy_buffer_to_buffer(
            &self.hist_storage_buffer,
            0,
            &self.hist_staging_buffer,
            0,
            (1024 * std::mem::size_of::<u32>()) as u64,
        );

        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = self.hist_staging_buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|_| EngineError::BufferMap)?
            .map_err(|_| EngineError::BufferMap)?;

        let data = slice.get_mapped_range();
        let bins: &[u32] = bytemuck::cast_slice(&data);
        let r = bins[0..256].to_vec();
        let g = bins[256..512].to_vec();
        let b = bins[512..768].to_vec();
        let luma = bins[768..1024].to_vec();
        let max_count = r
            .iter()
            .chain(g.iter())
            .chain(b.iter())
            .chain(luma.iter())
            .copied()
            .max()
            .unwrap_or(1)
            .max(1);

        drop(data);
        self.hist_staging_buffer.unmap();

        Ok(HistogramData {
            r,
            g,
            b,
            luma,
            max_count,
        })
    }

    /// Render the edited image at full native resolution to an offscreen RGBA8 buffer.
    pub fn render_full_res_rgba8(
        &mut self,
        adj: &Adjustments,
    ) -> Result<(u32, u32, Vec<u8>), EngineError> {
        let Some(loaded) = &self.loaded else {
            return Err(EngineError::NoImageLoaded);
        };
        let width = loaded.metadata.width;
        let height = loaded.metadata.height;

        let uniforms = ShaderUniforms::from_params(
            adj,
            [1.0, 1.0],
            [0.0, 0.0],
            [width as f32, height as f32],
            CompareMode::Edited,
            0.5,
            true,
        );
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        let target_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Aperture Full-Res Export Target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let unpadded_bytes_per_row = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;

        let staging_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Aperture Export Staging Buffer"),
            size: (padded_bytes_per_row * height) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Aperture Full-Res Export Encoder"),
            });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Aperture Full-Res Export Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&self.offscreen_pipeline);
            rpass.set_bind_group(0, &loaded.bind_group, &[]);
            rpass.draw(0..6, 0..1);
        }

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = staging_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|_| EngineError::BufferMap)?
            .map_err(|_| EngineError::BufferMap)?;

        let mapped = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((unpadded_bytes_per_row * height) as usize);
        for row in 0..height as usize {
            let start = row * padded_bytes_per_row as usize;
            let end = start + unpadded_bytes_per_row as usize;
            pixels.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        staging_buf.unmap();

        Ok((width, height, pixels))
    }

    /// Export the edited image at original native resolution to PNG, JPEG, or WebP.
    pub fn export_full_res(
        &mut self,
        adj: &Adjustments,
        options: &ExportOptions,
    ) -> Result<(), EngineError> {
        let (width, height, rgba) = self.render_full_res_rgba8(adj)?;
        let out_path = Path::new(&options.path);
        let file = File::create(out_path)?;
        let writer = BufWriter::new(file);

        match options.format {
            ExportFormat::Png => {
                let encoder = PngEncoder::new(writer);
                encoder.write_image(&rgba, width, height, ColorType::Rgba8.into())?;
            }
            ExportFormat::Jpeg => {
                // Convert RGBA to RGB for JPEG
                let mut rgb = Vec::with_capacity((width * height * 3) as usize);
                for chunk in rgba.chunks_exact(4) {
                    rgb.push(chunk[0]);
                    rgb.push(chunk[1]);
                    rgb.push(chunk[2]);
                }
                let quality = options.quality.clamp(1, 100);
                let encoder = JpegEncoder::new_with_quality(writer, quality);
                encoder.write_image(&rgb, width, height, ColorType::Rgb8.into())?;
            }
            ExportFormat::Webp => {
                let encoder = WebPEncoder::new_lossless(writer);
                encoder.write_image(&rgba, width, height, ColorType::Rgba8.into())?;
            }
        }

        Ok(())
    }
}
