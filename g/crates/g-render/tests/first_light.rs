//! Draw something known on the real graphics card, read it back, and check the pixels.
use g_render::gpu::*;
use wgpu::*;

fn draw(gpu: &Gpu, code: &str) -> Res<Vec<u8>> {
    let shader = gpu.shader(&format!("{FULLSCREEN}\n{code}"));
    let format = TextureFormat::Rgba8Unorm;
    let pipe = gpu.pipeline(Pipe { vs: "full", targets: &[(format, None)], ..Pipe::new(&shader) });
    let out = gpu.texture(gpu.width, gpu.height, format, TexOpts { copy: true, ..Default::default() });
    let mut enc = gpu.encoder();
    {
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment { view: &out.view, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store } })],
            ..Default::default()
        });
        pass.set_pipeline(&pipe);
        pass.draw(0..3, 0..1);
    }
    gpu.queue.submit([enc.finish()]);
    gpu.read(&out)
}

#[test]
fn a_gradient_comes_back_exactly() {
    // 250 wide on purpose: rows then need padding on the graphics card, which read() must remove
    let gpu = Gpu::open(250, 40).unwrap();
    println!("drawing on {}", gpu.name);
    let px = draw(&gpu, "@fragment fn fs(i: Full) -> @location(0) vec4f { return vec4f(floor(i.pos.x) / 255.0, floor(i.pos.y) / 255.0, select(0.0, 1.0, i.uv.y < 0.5), 1.0); }").unwrap();
    assert_eq!(px.len(), 250 * 40 * 4);
    for y in 0..40usize { for x in 0..250usize {
        let at = (y * 250 + x) * 4;
        assert_eq!(px[at..at + 4], [x as u8, y as u8, if y < 20 { 255 } else { 0 }, 255], "pixel {x},{y}");
    } }
}

#[test]
fn a_broken_shader_is_reported_not_ignored() {
    let gpu = Gpu::open(16, 16).unwrap();
    let result = draw(&gpu, "@fragment fn fs(i: Full) -> @location(0) vec4f { return missing_function(i.uv); }");
    let message = result.unwrap_err();
    assert!(message.contains("missing_function"), "{message}");
}
