//! Canvases, steps that draw from one into the other, and the way back to the processor.
use crate::{facts::Facts, wgsl};
use g_render::gpu::*;
use wgpu::*;

/// The darker or lighter of what is there and what comes on top, and a product, for dyes that lie over each other
pub const MAX: BlendState = one(BlendOperation::Max);
pub const MIN: BlendState = one(BlendOperation::Min);
pub const TIMES: BlendState = { let c = BlendComponent { src_factor: BlendFactor::Dst, dst_factor: BlendFactor::Zero, operation: BlendOperation::Add }; BlendState { color: c, alpha: c } };
const fn one(operation: BlendOperation) -> BlendState { let c = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation }; BlendState { color: c, alpha: c } }

/// A texture to draw into and to read from. With 4 samples its edges are smooth, and `tex` holds the average.
pub struct Canvas { pub tex: Tex, fine: Option<Tex>, pub format: TextureFormat, pub samples: u32 }
impl Canvas {
    pub fn new(gpu: &Gpu, w: u32, h: u32, format: TextureFormat, samples: u32) -> Canvas {
        let make = |samples, copy| gpu.texture(w.max(1), h.max(1), format, TexOpts { samples, copy, ..TexOpts::default() });
        Canvas { tex: make(1, true), fine: (samples > 1).then(|| make(samples, false)), format, samples }
    }
    /// The finished picture of a look, which is what [`g_render::look::Look::output`] gives away
    pub fn output(gpu: &Gpu) -> Canvas { Canvas::new(gpu, gpu.width, gpu.height, TextureFormat::Rgba8Unorm, 1) }
    /// Start drawing: over one color, or over what is there already
    pub fn begin<'e>(&self, enc: &'e mut CommandEncoder, clear: Option<[f64; 4]>) -> RenderPass<'e> {
        let load = clear.map_or(LoadOp::Load, |[r, g, b, a]| LoadOp::Clear(Color { r, g, b, a }));
        let to = RenderPassColorAttachment { view: self.fine.as_ref().map_or(&self.tex.view, |f| &f.view), depth_slice: None, resolve_target: self.fine.as_ref().map(|_| &self.tex.view), ops: Operations { load, store: StoreOp::Store } };
        enc.begin_render_pass(&RenderPassDescriptor { color_attachments: &[Some(to)], ..Default::default() }).forget_lifetime()
    }
}

/// What gives a step its shape
pub enum Shape<'a> {
    /// The whole picture. The look writes `fs(i: Full)`: `i.pos.xy` are pixels of the canvas, `i.uv` goes from 0 to 1.
    Full,
    /// Everything on a [`crate::Pen`]. The look writes `fs(s: Stroke)`.
    Pen,
    /// The look's own vertices, for its own `vs` and `fs`
    Own(&'a [VertexBufferLayout<'a>]),
}

/// One way to draw into a canvas: a shader, how it blends, and the textures it reads
#[derive(Clone)]
pub struct Step { pipe: RenderPipeline, layout: BindGroupLayout, facts: BindGroup, from: BindGroup }
impl Step {
    /// Make a pass draw this way
    pub fn on(&self, pass: &mut RenderPass) { pass.set_pipeline(&self.pipe); pass.set_bind_group(0, &self.facts, &[]); pass.set_bind_group(1, &self.from, &[]); }
    /// Draw the whole picture, for [`Shape::Full`]
    pub fn fill(&self, pass: &mut RenderPass) { self.on(pass); pass.draw(0..3, 0..1); }
    /// The same step, reading other textures of the same kinds
    pub fn reading(&self, gpu: &Gpu, from: &[&Tex]) -> Step { Step { from: bind(gpu, &self.layout, from), ..self.clone() } }
}
fn bind(gpu: &Gpu, layout: &BindGroupLayout, from: &[&Tex]) -> BindGroup {
    let entries: Vec<_> = from.iter().enumerate().map(|(i, t)| BindGroupEntry { binding: i as u32, resource: BindingResource::TextureView(&t.view) }).collect();
    gpu.device.create_bind_group(&BindGroupDescriptor { label: None, layout, entries: &entries })
}
pub(crate) fn reads(gpu: &Gpu, binding: u32, t: &Tex) -> BindGroupLayoutEntry {
    let sample_type = t.texture.format().sample_type(None, Some(gpu.device.features())).unwrap_or(TextureSampleType::Float { filterable: false });
    BindGroupLayoutEntry { binding, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Texture { sample_type, view_dimension: TextureViewDimension::D2, multisampled: t.texture.sample_count() > 1 }, count: None }
}

impl Facts<'_> {
    /// Prepare a way to draw into `into`. `code` has the fragment shader `fs` and may use everything in [`crate::wgsl`].
    /// The textures in `from` are group 1, binding 0 and up, in this order. Mistakes in the code show up in [`Gpu::check`].
    pub fn step(&self, shape: Shape, code: &str, into: &Canvas, blend: Option<BlendState>, from: &[&Tex]) -> Step {
        let gpu = self.gpu;
        let entries: Vec<_> = from.iter().enumerate().map(|(i, t)| reads(gpu, i as u32, t)).collect();
        let layout = gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries });
        let both = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&self.layout), Some(&layout)], immediate_size: 0 });
        let module = gpu.shader(&[&wgsl::head(), FULLSCREEN, wgsl::STROKE, code].concat());
        let pen = [Some(crate::pen::LAYOUT)];
        let own: Vec<_>;
        let (vs, buffers) = match shape { Shape::Full => ("full", &[][..]), Shape::Pen => ("strokeVs", &pen[..]), Shape::Own(b) => { own = b.iter().cloned().map(Some).collect(); ("vs", &own[..]) } };
        let pipe = gpu.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None, layout: Some(&both),
            vertex: VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
            primitive: PrimitiveState::default(), depth_stencil: None,
            multisample: MultisampleState { count: into.samples, ..Default::default() },
            fragment: Some(FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(ColorTargetState { format: into.format, blend, write_mask: ColorWrites::ALL })] }),
            multiview_mask: None, cache: None,
        });
        Step { from: bind(gpu, &layout, from), pipe, layout, facts: self.bind.clone() }
    }
}

/// Two canvases that take turns: every [`Swap`] reads one and draws into the other. After two of them the picture is back where it was.
pub struct Pair { canvas: [Canvas; 2], now: usize }
/// A step that a [`Pair`] does with itself
pub struct Swap([Step; 2]);
impl Pair {
    pub fn new(gpu: &Gpu, w: u32, h: u32, format: TextureFormat) -> Pair { Pair { canvas: [0, 1].map(|_| Canvas::new(gpu, w, h, format, 1)), now: 0 } }
    /// The usual size for washes and anything else that is soft
    pub fn half(gpu: &Gpu, format: TextureFormat) -> Pair { Pair::new(gpu, gpu.width.div_ceil(2), gpu.height.div_ceil(2), format) }
    /// The canvas that holds the picture now
    pub fn now(&self) -> &Canvas { &self.canvas[self.now] }
    /// `code` finds the picture so far in group 1, binding 0, and the textures in `more` after it
    pub fn swap(&self, facts: &Facts, code: &str, more: &[&Tex]) -> Swap {
        let first = facts.step(Shape::Full, code, &self.canvas[1], None, &[&[&self.canvas[0].tex], more].concat());
        let second = first.reading(facts.gpu, &[&[&self.canvas[1].tex], more].concat());
        Swap([first, second])
    }
    pub fn run(&mut self, enc: &mut CommandEncoder, swap: &Swap) {
        swap.0[self.now].fill(&mut self.canvas[1 - self.now].begin(enc, Some([0.0; 4])));
        self.now = 1 - self.now;
    }
    /// Make it soft: two swaps, one along the rows of the picture and one along its columns. `radius` is in pixels at 1080 lines.
    /// `times` is WGSL that changes the radius from place to place, such as `0.5 + fibers(p)`, where `p` is in pixels at 1080 lines. `1.0` leaves it.
    pub fn blur(&self, facts: &Facts, radius: f64, times: &str) -> [Swap; 2] {
        [[1, 0], [0, 1]].map(|[x, y]| self.swap(facts, &format!("
@group(1) @binding(0) var was: texture_2d<f32>;
@fragment fn fs(i: Full) -> @location(0) vec4f {{
  let p = i.uv * F.size.xy / F.px.x; let radius = max({radius:?} * ({times}), 0.0) * F.px.x;
  let gap = vec2f({x}.0, {y}.0) * F.size.zw * radius / 10.0; var sum = vec4f(0.0); var all = 0.0;
  for (var k = -10; k <= 10; k++) {{ let w = exp(-f32(k * k) / 38.0); sum += w * textureSampleLevel(was, soft, i.uv + gap * f32(k), 0.0); all += w; }}
  return sum / all;
}}"), &[]))
    }
}

/// A buffer that grows when it has to
pub struct Store { buffer: Option<Buffer>, usage: BufferUsages }
impl Store {
    pub fn new(usage: BufferUsages) -> Store { Store { buffer: None, usage: usage | BufferUsages::COPY_DST } }
    /// Send this and get the buffer back. `None` when there is nothing to send.
    pub fn set<T: bytemuck::Pod>(&mut self, gpu: &Gpu, data: &[T]) -> Option<&Buffer> {
        if data.is_empty() { return None; }
        let need = std::mem::size_of_val(data) as u64;
        if self.buffer.as_ref().is_none_or(|b| b.size() < need) {
            self.buffer = Some(gpu.device.create_buffer(&BufferDescriptor { label: None, size: (need + need / 3).next_multiple_of(16), usage: self.usage, mapped_at_creation: false }));
        }
        let buffer = self.buffer.as_ref()?;
        gpu.queue.write_buffer(buffer, 0, bytemuck::cast_slice(data));
        Some(buffer)
    }
    pub fn get(&self) -> Option<&Buffer> { self.buffer.as_ref() }
}

/// Read a texture back, row after row. `T` is one pixel: `[u8; 4]` for Rgba8Unorm, `[u32; 2]` for Rg32Uint, `f32` for R32Float.
/// Whatever draws into it must have been submitted. This waits for the card, so ask for small textures.
pub fn read<T: bytemuck::Pod>(gpu: &Gpu, tex: &Tex) -> Res<Vec<T>> {
    let (w, h, size) = (tex.texture.width(), tex.texture.height(), std::mem::size_of::<T>() as u32);
    if tex.texture.format().block_copy_size(None) != Some(size) { return Err(format!("a pixel of {:?} doesn't have {size} bytes", tex.texture.format())); }
    let row = (w * size).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&BufferDescriptor { label: None, size: row as u64 * h as u64, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut enc = gpu.encoder();
    enc.copy_texture_to_buffer(tex.texture.as_image_copy(), TexelCopyBufferInfo { buffer: &buffer, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    gpu.queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.map_async(MapMode::Read, .., move |r| { let _ = tx.send(r); });
    gpu.device.poll(PollType::wait_indefinitely()).map_err(|e| format!("waiting for the graphics card: {e}"))?;
    gpu.check()?;
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("reading a texture back: {e}"))?;
    let mapped = buffer.get_mapped_range(..).map_err(|e| format!("reading a texture back: {e}"))?;
    let mut out = Vec::with_capacity((w * h) as usize);
    for line in mapped.chunks(row as usize) { out.extend_from_slice(bytemuck::cast_slice(&line[..(w * size) as usize])); }
    Ok(out)
}
