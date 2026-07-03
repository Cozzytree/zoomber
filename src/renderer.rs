use std::rc::Rc;
use image::RgbaImage;
use winit::window::Window;
use crate::modes::ZoomMode;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    screen_size: [f32; 2],
    mouse: [f32; 2],
    zoom: f32,
    mode: u32,
    radius: f32,
    feather: f32,
    circle_center: [f32; 2],
    zoom_center: [f32; 2],
    border_color: [f32; 4],
    has_border: u32,
    has_overlay: u32,
    dim_factor: f32,
    _pad: f32,
    tex_size: [f32; 2],
    _pad2: [f32; 2],
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    texture: Option<(wgpu::Texture, wgpu::BindGroup)>,
    sampler: wgpu::Sampler,
    width: u32,
    height: u32,
    window: Rc<Window>,
}

impl Renderer {
    pub fn new(window: Rc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());

        // We use unsafe here to extend the lifetime of the window reference.
        // This is safe because Renderer holds the Rc<Window> keeping it alive.
        let target = unsafe { wgpu::SurfaceTargetUnsafe::from_window(&*window) }
            .map_err(|e| e.to_string())?;
        let surface = unsafe { instance.create_surface_unsafe(target) }
            .map_err(|e| e.to_string())?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })).ok_or("No wgpu adapter found")?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: None,
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))?;

        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps.formats.iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(surface_caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: 1920, // dummy, will be resized
            height: 1080, // dummy, will be resized
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Zoomer Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Params Buffer"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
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
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
            label: Some("bind_group_layout"),
        });

        let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Render Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        });

        Ok(Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            uniform_buffer,
            bind_group_layout,
            texture: None,
            sampler,
            width: 0,
            height: 0,
            window,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.width = width;
            self.height = height;
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn color_to_vec4(color: Option<u32>) -> [f32; 4] {
        if let Some(c) = color {
            let r = ((c >> 16) & 0xFF) as f32 / 255.0;
            let g = ((c >> 8) & 0xFF) as f32 / 255.0;
            let b = (c & 0xFF) as f32 / 255.0;
            [r, g, b, 1.0]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        }
    }

    /// Uploads the screenshot to the GPU if it has changed
    pub fn update_screenshot(&mut self, source: &RgbaImage) {
        let (width, height) = source.dimensions();
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Screenshot Texture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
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
            source.as_raw(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            size,
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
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
            label: Some("bind_group"),
        });

        self.texture = Some((texture, bind_group));
    }

    /// Fast path: update existing texture data without recreating the bind group
    pub fn update_texture_data(&self, source: &RgbaImage) {
        if let Some((texture, _)) = &self.texture {
            let (width, height) = source.dimensions();
            let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                source.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * width),
                    rows_per_image: Some(height),
                },
                size,
            );
        }
    }

    pub fn render(
        &mut self,
        source: &RgbaImage,
        mode: &ZoomMode,
        mouse_x: i32,
        mouse_y: i32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if self.width == 0 || self.height == 0 {
            return Ok(());
        }

        // Only upload the screenshot if it's the first frame or if we add dirty-tracking later.
        // For simplicity, we can recreate the texture on every call if needed, but doing it only once
        // is better for performance. To support refresh ('R'), we should check if the image matches.
        // For now, let's just upload it once or when the size changes, but since `app.rs` manages the
        // source image, we'll expose `update_screenshot` for it to call explicitly.
        if self.texture.is_none() {
            self.update_screenshot(source);
        }

        let bind_group = match &self.texture {
            Some((_, bg)) => bg,
            None => return Ok(()),
        };

        let mut params = Params {
            screen_size: [self.width as f32, self.height as f32],
            mouse: [mouse_x as f32, mouse_y as f32],
            zoom: 1.0,
            mode: 0,
            radius: 0.0,
            feather: 20.0,
            circle_center: [mouse_x as f32, mouse_y as f32],
            zoom_center: [mouse_x as f32, mouse_y as f32],
            border_color: [0.0, 0.0, 0.0, 0.0],
            has_border: 0,
            has_overlay: 0,
            dim_factor: 1.0,
            _pad: 0.0,
            tex_size: [source.width() as f32, source.height() as f32],
            _pad2: [0.0, 0.0],
        };

        match mode {
            ZoomMode::Screen { zoom, radius: None, .. } => {
                params.mode = 0;
                params.zoom = *zoom;
            }
            ZoomMode::Screen { zoom, radius: Some(r), border_color, overlay } => {
                params.mode = 1;
                params.zoom = *zoom;
                params.radius = *r as f32;
                params.border_color = Self::color_to_vec4(*border_color);
                params.has_border = if border_color.is_some() { 1 } else { 0 };
                params.has_overlay = if *overlay { 1 } else { 0 };
            }
            ZoomMode::Cursor { radius, zoom, border_color, overlay } => {
                params.mode = 1;
                params.zoom = *zoom;
                params.radius = *radius as f32;
                params.border_color = Self::color_to_vec4(*border_color);
                params.has_border = if border_color.is_some() { 1 } else { 0 };
                params.has_overlay = if *overlay { 1 } else { 0 };
            }
            ZoomMode::Region { x, y, radius, zoom, border_color, overlay } => {
                params.mode = 1;
                params.zoom = *zoom;
                params.radius = *radius as f32;
                params.circle_center = [*x as f32, *y as f32];
                params.zoom_center = [*x as f32, *y as f32];
                params.border_color = Self::color_to_vec4(*border_color);
                params.has_border = if border_color.is_some() { 1 } else { 0 };
                params.has_overlay = if *overlay { 1 } else { 0 };
            }
            ZoomMode::Focus { zoom, base_radius, min_radius, max_radius, border_color } => {
                params.mode = if *zoom <= 1.001 { 0 } else { 2 };
                params.zoom = *zoom;
                
                // Dynamic radius calculation
                // For zoom <= 1.0, radius is at least base_radius
                // For zoom > 1.0, radius scales proportionally, bounded by [min_radius, max_radius]
                let dynamic_radius = (*base_radius as f32 * *zoom).clamp(*min_radius as f32, *max_radius as f32);
                params.radius = dynamic_radius;
                
                params.border_color = Self::color_to_vec4(*border_color);
                params.has_border = if border_color.is_some() { 1 } else { 0 };
                // Dimming decreases extremely fast with zoom, capping at a minimum of 0.05 and a maximum of 1.0
                params.dim_factor = (1.0 / (1.0 + (*zoom - 1.0) * 8.0)).clamp(0.05, 1.0);
            }
            ZoomMode::Pan { zoom } => {
                params.mode = 0; // Same shader as screen mode, just different mouse coordinates passed from app
                params.zoom = *zoom;
            }
        }

        self.queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&[params]));

        let output = self.surface.get_current_texture()?;
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Render Encoder"),
        });

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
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

            render_pass.set_pipeline(&self.pipeline);
            render_pass.set_bind_group(0, bind_group, &[]);
            render_pass.draw(0..3, 0..1); // 3 vertices for fullscreen triangle
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();

        Ok(())
    }
}
