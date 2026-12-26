//! A thin layer over wgpu. It removes ceremony and nothing else, so looks can still reach the real API.
use std::cell::RefCell;
use std::sync::{mpsc, Arc, Mutex};
use wgpu::*;

pub type Res<T> = Result<T, String>;

pub struct Gpu {
    pub device: Device,
    pub queue: Queue,
    pub width: u32,
    pub height: u32,
    /// The graphics card's name and driver kind, for messages
    pub name: String,
    errors: Arc<Mutex<Vec<String>>>,
}

pub struct Tex { pub texture: Texture, pub view: TextureView }

/// Extras for [`Gpu::texture`]. The default is a plain one that can be drawn into and sampled.
#[derive(Clone, Copy)]
pub struct TexOpts { pub layers: u32, pub samples: u32, pub mips: u32, /** can be read back */ pub copy: bool, pub usage: TextureUsages }
impl Default for TexOpts { fn default() -> Self { TexOpts { layers: 1, samples: 1, mips: 1, copy: false, usage: TextureUsages::empty() } } }

#[derive(Clone, Copy)]
pub struct Depth { pub write: bool, pub compare: CompareFunction }
impl Default for Depth { fn default() -> Self { Depth { write: true, compare: CompareFunction::Less } } }

pub struct Pipe<'a> {
    pub shader: &'a ShaderModule,
    pub vs: &'a str,
    pub fs: &'a str,
    /// Empty for depth-only passes such as shadow maps
    pub targets: &'a [(TextureFormat, Option<BlendState>)],
    pub buffers: &'a [VertexBufferLayout<'a>],
    pub depth: Option<Depth>,
    pub samples: u32,
    pub topology: PrimitiveTopology,
}
impl<'a> Pipe<'a> {
    pub fn new(shader: &'a ShaderModule) -> Self {
        Pipe { shader, vs: "vs", fs: "fs", targets: &[], buffers: &[], depth: None, samples: 1, topology: PrimitiveTopology::TriangleList }
    }
}

/// What goes into a bind group, in binding order. `Skip` leaves that number unused.
pub enum Bind<'a> { Buffer(&'a Buffer), Tex(&'a TextureView), Sampler(&'a Sampler), Skip }

pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;
/// Colors are premultiplied by their alpha everywhere in G
pub const OVER: BlendState = BlendState::PREMULTIPLIED_ALPHA_BLENDING;

/// Position, normal, color, material: see [`g_core::Mesh`]
pub const MESH_LAYOUT: VertexBufferLayout<'static> = VertexBufferLayout {
    array_stride: (g_core::STRIDE * 4) as u64,
    step_mode: VertexStepMode::Vertex,
    attributes: &vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32],
};

/// One triangle that covers the picture. `uv` starts at the top left.
pub const FULLSCREEN: &str = "
struct Full { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn full(@builtin(vertex_index) i: u32) -> Full {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Full(vec4f(p * 2.0 - 1.0, 0.0, 1.0), vec2f(p.x, 1.0 - p.y));
}";

impl Gpu {
    pub fn open(width: u32, height: u32) -> Res<Gpu> {
        let instance = Instance::new(InstanceDescriptor { backends: Backends::PRIMARY, ..InstanceDescriptor::new_without_display_handle() });
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions { power_preference: PowerPreference::HighPerformance, ..Default::default() }))
            .map_err(|e| format!("G needs a graphics card and found none it can use: {e}"))?;
        let (info, have) = (adapter.get_info(), adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("G"),
            required_features: adapter.features() & Features::FLOAT32_FILTERABLE,
            required_limits: Limits { max_buffer_size: have.max_buffer_size, max_storage_buffer_binding_size: have.max_storage_buffer_binding_size, ..Limits::default() },
            ..Default::default()
        })).map_err(|e| format!("{} refused to start: {e}", info.name))?;
        let errors = Arc::new(Mutex::new(Vec::new()));
        let (seen, lost) = (errors.clone(), errors.clone());
        device.on_uncaptured_error(Arc::new(move |e: Error| { let mut v = seen.lock().unwrap(); if v.len() < 4 { v.push(explain(&e)); } }));
        device.set_device_lost_callback(move |why, message| if why != DeviceLostReason::Destroyed { lost.lock().unwrap().push(format!("the graphics card stopped responding: {message}")) });
        Ok(Gpu { device, queue, width, height, name: format!("{} ({:?})", info.name, info.backend), errors })
    }

    /// Anything the graphics card complained about since the start
    pub fn check(&self) -> Res<()> {
        let errors = self.errors.lock().unwrap();
        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
    }

    pub fn texture(&self, w: u32, h: u32, format: TextureFormat, o: TexOpts) -> Tex {
        let mut usage = TextureUsages::RENDER_ATTACHMENT | o.usage;
        if o.samples == 1 { usage |= TextureUsages::TEXTURE_BINDING; if !format.is_depth_stencil_format() { usage |= TextureUsages::COPY_DST; } }
        if o.copy { usage |= TextureUsages::COPY_SRC; }
        let texture = self.device.create_texture(&TextureDescriptor {
            label: None, size: Extent3d { width: w, height: h, depth_or_array_layers: o.layers }, mip_level_count: o.mips, sample_count: o.samples,
            dimension: TextureDimension::D2, format, usage, view_formats: &[], texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        Tex { texture, view }
    }

    pub fn uniform(&self, floats: usize) -> Buffer {
        self.device.create_buffer(&BufferDescriptor { label: None, size: floats.div_ceil(4) as u64 * 16, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false })
    }
    pub fn write(&self, buffer: &Buffer, data: &[f32]) { self.queue.write_buffer(buffer, 0, bytemuck::cast_slice(data)); }

    /// Compile WGSL. Mistakes show up in [`Gpu::check`] with their line, next to the code that caused them.
    pub fn shader(&self, code: &str) -> ShaderModule {
        let module = self.device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(code.into()) });
        for m in pollster::block_on(module.get_compilation_info()).messages {
            if m.message_type != CompilationMessageType::Error { continue; }
            let line = m.location.map_or(0, |l| l.line_number as usize);
            let source = code.lines().nth(line.saturating_sub(1)).unwrap_or("").trim();
            self.errors.lock().unwrap().insert(0, format!("shader line {line}: {}\n  {source}", m.message.trim()));
        }
        module
    }
    /// Smooth sampling that clamps at the edges. Change fields for anything else.
    pub fn sampler(&self, change: impl FnOnce(&mut SamplerDescriptor)) -> Sampler {
        let mut d = SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, ..Default::default() };
        change(&mut d);
        self.device.create_sampler(&d)
    }

    pub fn pipeline(&self, p: Pipe) -> RenderPipeline {
        let buffers: Vec<_> = p.buffers.iter().cloned().map(Some).collect();
        let targets: Vec<_> = p.targets.iter().map(|&(format, blend)| Some(ColorTargetState { format, blend, write_mask: ColorWrites::ALL })).collect();
        self.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None, layout: None,
            vertex: VertexState { module: p.shader, entry_point: Some(p.vs), compilation_options: Default::default(), buffers: &buffers },
            primitive: PrimitiveState { topology: p.topology, ..Default::default() },
            depth_stencil: p.depth.map(|d| DepthStencilState { format: DEPTH, depth_write_enabled: Some(d.write), depth_compare: Some(d.compare), stencil: Default::default(), bias: Default::default() }),
            multisample: MultisampleState { count: p.samples, ..Default::default() },
            fragment: (!targets.is_empty()).then(|| FragmentState { module: p.shader, entry_point: Some(p.fs), compilation_options: Default::default(), targets: &targets }),
            multiview_mask: None, cache: None,
        })
    }

    pub fn bind(&self, pipeline: &RenderPipeline, group: u32, items: &[Bind]) -> BindGroup {
        let entries: Vec<_> = items.iter().enumerate().filter_map(|(i, b)| {
            let resource = match b {
                Bind::Buffer(b) => b.as_entire_binding(),
                Bind::Tex(v) => BindingResource::TextureView(v),
                Bind::Sampler(s) => BindingResource::Sampler(s),
                Bind::Skip => return None,
            };
            Some(BindGroupEntry { binding: i as u32, resource })
        }).collect();
        self.device.create_bind_group(&BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(group), entries: &entries })
    }

    pub fn encoder(&self) -> CommandEncoder { self.device.create_command_encoder(&CommandEncoderDescriptor { label: None }) }

    /// Read a finished picture back as tightly packed RGBA bytes
    pub fn read(&self, tex: &Tex) -> Res<Vec<u8>> {
        let (w, h) = (tex.texture.width(), tex.texture.height());
        let (row, tight) = ((w * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT), (w * 4) as usize);
        let buffer = self.device.create_buffer(&BufferDescriptor { label: None, size: row as u64 * h as u64, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = self.encoder();
        enc.copy_texture_to_buffer(tex.texture.as_image_copy(), TexelCopyBufferInfo { buffer: &buffer, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
            Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        self.queue.submit([enc.finish()]);
        let (tx, rx) = mpsc::channel();
        buffer.map_async(MapMode::Read, .., move |r| { let _ = tx.send(r); });
        self.device.poll(PollType::wait_indefinitely()).map_err(|e| format!("waiting for the graphics card: {e}"))?;
        self.check()?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("reading the picture back: {e}"))?;
        let mapped = buffer.get_mapped_range(..).map_err(|e| format!("reading the picture back: {e}"))?;
        let mut out = Vec::with_capacity(tight * h as usize);
        for line in mapped.chunks(row as usize) { out.extend_from_slice(&line[..tight]); }
        Ok(out)
    }
}

/// The whole story of an error. wgpu keeps the useful part, such as the shader line, in the causes.
fn explain(e: &dyn std::error::Error) -> String {
    let (mut out, mut next) = (e.to_string(), e.source());
    while let Some(cause) = next {
        let text = cause.to_string();
        if !out.contains(&text) { out.push_str("\n  "); out.push_str(&text); }
        next = cause.source();
    }
    out
}

/// A vertex buffer that grows when it has to
#[derive(Default)]
pub struct Stream(RefCell<Option<Buffer>>);
impl Stream {
    /// Upload and get the buffer back. `None` when there is nothing to draw.
    pub fn set(&self, gpu: &Gpu, data: &[f32]) -> Option<Buffer> {
        if data.is_empty() { return None; }
        let need = std::mem::size_of_val(data) as u64;
        let mut slot = self.0.borrow_mut();
        if slot.as_ref().is_none_or(|b| b.size() < need) {
            let size = (need + need / 3).next_multiple_of(16);
            *slot = Some(gpu.device.create_buffer(&BufferDescriptor { label: None, size, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false }));
        }
        let buffer = slot.clone()?;
        gpu.write(&buffer, data);
        Some(buffer)
    }
}
