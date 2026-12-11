//! GPU fixtures for the frame debugger's Pixel History contract.

use super::*;
use std::time::Duration;
use wgpu::{Color, LoadOp, StoreOp, TextureFormat, TextureUsages};

const SOURCE_SIZE: [u32; 2] = [8, 6];
const SOURCE_POINT: [u32; 2] = [5, 1];
const BLUE: Color = Color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 };
const SOURCE_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

pub fn verify_pixel_history_fixtures(gpu: &GpuDevice) -> Result<Vec<PixelHistoryResult>, String> {
    let order = verify_order(gpu)?;
    let (states, resolve, failure) = verify_unreadable(gpu)?;
    let budget = verify_budget(gpu)?;
    let formats = verify_formats(gpu)?;
    let no_copies = verify_no_readback(gpu)?;
    Ok(vec![order, states, resolve, failure, budget, formats, no_copies])
}

fn verify_order(gpu: &GpuDevice) -> Result<PixelHistoryResult, String> {
    let large = target(gpu, SOURCE_SIZE, SOURCE_FORMAT, 1, true);
    let medium = target(gpu, [3, 2], SOURCE_FORMAT, 1, true);
    let small = target(gpu, [5, 3], SOURCE_FORMAT, 1, true);
    let blended = draw_pipeline(gpu, Some(wgpu::BlendState::ALPHA_BLENDING), 1);
    let opaque = draw_pipeline(gpu, None, 1);
    let passes = [
        FixturePass::clear("Blue clear", &large, BLUE),
        FixturePass { load: LoadOp::Load, draw_pipeline: Some(&blended), draws: &[Draw([5, 1], 0), Draw([0, 0], 1)], ..FixturePass::clear("Mixed red", &large, BLUE) },
        FixturePass { load: LoadOp::Load, draw_pipeline: Some(&opaque), draws: &[Draw([0, 0], 2)], ..FixturePass::clear("Unchanged sample", &large, BLUE) },
        FixturePass { logical_id: 1, ..FixturePass::clear("Separate logical target reuses storage", &large, Color::WHITE) },
        FixturePass { submit: 1, draw_pipeline: Some(&opaque), draws: &[Draw([2, 0], 1)], ..FixturePass::clear("Resize to 3x2", &medium, Color::TRANSPARENT) },
        FixturePass { submit: 1, draw_pipeline: Some(&opaque), draws: &[Draw([3, 0], 2)], ..FixturePass::clear("Resize to 5x3", &small, Color::TRANSPARENT) },
    ];
    let result = sample(gpu, &passes, request(1), 0, false)?;
    let expectations = [
        (0, 0, 0, [5, 1], [0, 0, 255, 255]),
        (0, 1, 2, [5, 1], [64, 0, 191, 255]),
        (0, 2, 3, [5, 1], [64, 0, 191, 255]),
        (1, 4, 6, [2, 0], [0, 255, 0, 255]),
        (1, 5, 8, [3, 0], [255, 255, 0, 255]),
    ];
    require(result.rows.len() == expectations.len(), "FPH-01 target isolation or Pass grouping failed")?;
    for (row, (submit, pass, last, point, rgba)) in result.rows.iter().zip(expectations) {
        require((row.submit_index, row.pass_index, row.last_event, row.pixel) == (submit, pass, Some(last), Some(point)),
            format!("FPH-01/02 unexpected Pass, event or coordinate for {row:?}"))?;
        check_unorm(row, rgba, false, 0)?;
    }
    check_budget(&result, 5)?;
    Ok(result)
}

fn verify_unreadable(gpu: &GpuDevice) -> Result<(PixelHistoryResult, PixelHistoryResult, PixelHistoryResult), String> {
    let ordinary = target(gpu, SOURCE_SIZE, SOURCE_FORMAT, 1, true);
    let multisample = target(gpu, SOURCE_SIZE, SOURCE_FORMAT, 4, false);
    let resolve_source = target(gpu, SOURCE_SIZE, SOURCE_FORMAT, 4, false);
    let resolved = target(gpu, SOURCE_SIZE, SOURCE_FORMAT, 1, true);
    let packed = target(gpu, SOURCE_SIZE, TextureFormat::Rgb10a2Unorm, 1, true);
    let render_only = target(gpu, SOURCE_SIZE, SOURCE_FORMAT, 1, false);
    let msaa_draw = draw_pipeline(gpu, None, 4);
    let passes = [
        FixturePass::clear("Readable blue", &ordinary, BLUE),
        FixturePass { store: StoreOp::Discard, ..FixturePass::clear("Discarded", &ordinary, BLUE) },
        FixturePass { load: LoadOp::Load, ..FixturePass::clear("Undefined Load", &ordinary, BLUE) },
        FixturePass::clear("Unresolved MSAA", &multisample, BLUE),
        FixturePass::clear("Packed format", &packed, BLUE),
        FixturePass::clear("Render only", &render_only, BLUE),
        FixturePass::clear("Readable transparent black", &ordinary, Color::TRANSPARENT),
        FixturePass { logical_id: 1, resolve: Some(&resolved), store: StoreOp::Discard, draw_pipeline: Some(&msaa_draw), draws: &[Draw(SOURCE_POINT, 1)],
            ..FixturePass::clear("Single-sample resolve", &resolve_source, BLUE) },
    ];
    let states = sample(gpu, &passes, request(2), 0, false)?;
    require(states.rows.len() == 7, "FPH-03 unexpected unresolved target history length")?;
    check_unorm(&states.rows[0], [0, 0, 255, 255], false, 0)?;
    check_unorm(&states.rows[6], [0, 0, 0, 0], false, 0)?;
    let unreadable = [PixelHistoryStatus::Discarded, PixelHistoryStatus::UndefinedContents, PixelHistoryStatus::UnresolvedMsaa,
        PixelHistoryStatus::UnsupportedFormat, PixelHistoryStatus::ReadbackUnavailable];
    for (row, expected) in states.rows[1..6].iter().zip(&unreadable) {
        require(&row.status == expected, format!("FPH-03 expected {expected:?} for {row:?}"))?;
    }
    require(states.rows[2].last_event.is_none(), "FPH-03 eventless Load invented a final event")?;
    check_budget(&states, 2)?;

    let resolve = sample(gpu, &passes, request(3), 7, false)?;
    require(resolve.rows.len() == 1, "FPH-03 resolve target was merged with the MSAA source")?;
    check_unorm(&resolve.rows[0], [0, 255, 0, 255], false, 0)?;
    check_budget(&resolve, 1)?;

    let failure = sample(gpu, &passes, request(4), 0, true)?;
    require(failure.rows.len() == states.rows.len(), "FPH-03 map failure lost rows")?;
    for (row, original) in failure.rows.iter().zip(&states.rows) {
        let expected = match original.status { PixelHistoryStatus::Value(_) => &PixelHistoryStatus::ReadbackFailed, _ => &original.status };
        require(&row.status == expected, format!("FPH-03 map failure expected {expected:?} for {row:?}"))?;
    }
    Ok((states, resolve, failure))
}

fn verify_budget(gpu: &GpuDevice) -> Result<PixelHistoryResult, String> {
    let color = target(gpu, SOURCE_SIZE, SOURCE_FORMAT, 1, true);
    let mut passes = vec![FixturePass::clear("Readable", &color, BLUE); 130];
    for index in [0, 128] {
        passes.insert(index, FixturePass { store: StoreOp::Discard, ..FixturePass::clear("Discarded", &color, BLUE) });
    }
    let result = sample(gpu, &passes, request(5), 0, false)?;
    require(result.rows.len() == 132, "FPH-05 readback limit removed history rows")?;
    check_budget(&result, 128)?;
    for (index, row) in result.rows.iter().enumerate() {
        match index {
            0 | 128 => require(row.status == PixelHistoryStatus::Discarded, format!("FPH-05 lost discard status for {row:?}"))?,
            130 | 131 => require(row.status == PixelHistoryStatus::BudgetExceeded, format!("FPH-05 did not limit {row:?}"))?,
            _ => check_unorm(row, [0, 0, 255, 255], false, 0)?,
        }
    }
    Ok(result)
}

fn verify_formats(gpu: &GpuDevice) -> Result<PixelHistoryResult, String> {
    let bgra = target(gpu, SOURCE_SIZE, TextureFormat::Bgra8Unorm, 1, true);
    let rgba_srgb = target(gpu, SOURCE_SIZE, TextureFormat::Rgba8UnormSrgb, 1, true);
    let bgra_srgb = target(gpu, SOURCE_SIZE, TextureFormat::Bgra8UnormSrgb, 1, true);
    let float = target(gpu, SOURCE_SIZE, TextureFormat::Rgba16Float, 1, true);
    let srgb = Color { r: 0.5, g: 0.25, b: 0.0, a: 0.25 };
    let hdr = Color { r: -2.0, g: 0.25, b: 4.0, a: 0.5 };
    let passes = [
        FixturePass::clear("BGRA8", &bgra, BLUE), FixturePass::clear("RGBA8 sRGB", &rgba_srgb, srgb),
        FixturePass::clear("BGRA8 sRGB", &bgra_srgb, srgb), FixturePass::clear("RGBA16 Float", &float, hdr),
    ];
    let result = sample(gpu, &passes, request(6), 0, false)?;
    require(result.rows.len() == 4, "FPH-06 history lost per-Pass formats")?;
    check_unorm(&result.rows[0], [0, 0, 255, 255], false, 0)?;
    for row in &result.rows[1..3] {
        check_unorm(row, [188, 137, 0, 64], true, 1)?;
        require(matches!(&row.status, PixelHistoryStatus::Value(PixelHistoryValue::Unorm { linear, .. })
            if (linear[0] - 0.5).abs() <= 0.008 && (linear[1] - 0.25).abs() <= 0.008 && linear[2] == 0.0),
            format!("FPH-06 incorrect linear sRGB channel values: {row:?}"))?;
    }
    require(matches!(&result.rows[3].status, PixelHistoryStatus::Value(PixelHistoryValue::Float16 { bits, linear })
        if *bits == [0xc000, 0x3400, 0x4400, 0x3800] && *linear == [-2.0, 0.25, 4.0, 0.5]),
        format!("FPH-06 float16 channel bits or values changed: {:?}", result.rows[3]))?;
    let non_finite = decode(TextureFormat::Rgba16Float, &[0x00, 0x7c, 0x00, 0xfc, 0x01, 0x7e, 0x00, 0x80]);
    require(matches!(non_finite, PixelHistoryValue::Float16 { bits, linear }
        if bits == [0x7c00, 0xfc00, 0x7e01, 0x8000] && linear[0] == f32::INFINITY && linear[1] == f32::NEG_INFINITY
            && linear[2].is_nan() && linear[3].is_sign_negative() && linear[3] == 0.0),
        "FPH-06 float16 decoder lost a non-finite channel or signed zero")?;
    check_budget(&result, 4)?;
    Ok(result)
}

fn verify_no_readback(gpu: &GpuDevice) -> Result<PixelHistoryResult, String> {
    let color = target(gpu, SOURCE_SIZE, SOURCE_FORMAT, 1, true);
    let passes = [
        FixturePass { invalid_view: true, store: StoreOp::Discard, ..FixturePass::clear("Invalid view", &color, BLUE) },
        FixturePass { store: StoreOp::Discard, ..FixturePass::clear("Discarded", &color, BLUE) },
    ];
    let result = sample(gpu, &passes, request(7), 0, false)?;
    require(result.rows.len() == 2 && result.rows[0].status == PixelHistoryStatus::InvalidAttachment
        && result.rows[0].pixel.is_none() && result.rows[1].status == PixelHistoryStatus::Discarded
        && result.stats == PixelHistoryStats::default(), format!("FPH-03/05 unexpected all-unreadable result: {result:?}"))?;
    Ok(result)
}

fn request(request_id: u64) -> PixelHistoryQuery {
    PixelHistoryQuery { capture_id: 1, request_id, target_id: 0, pixel: SOURCE_POINT, source_size: SOURCE_SIZE }
}

fn require(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition { Ok(()) } else { Err(message.into()) }
}

fn check_unorm(row: &PixelHistoryRow, expected: [u8; 4], expect_srgb: bool, rgb_tolerance: u8) -> Result<(), String> {
    let PixelHistoryStatus::Value(PixelHistoryValue::Unorm { rgba, srgb, linear }) = &row.status else {
        return Err(format!("FPH expected a stored UNORM value for {row:?}"));
    };
    let close = rgba[..3].iter().zip(expected).all(|(&actual, expected)| actual.abs_diff(expected) <= rgb_tolerance);
    require(close && rgba[3] == expected[3] && *srgb == expect_srgb && linear[3] == f32::from(rgba[3]) / 255.0,
        format!("FPH expected RGBA {expected:?}, sRGB={expect_srgb}, got {row:?}"))
}

fn check_budget(result: &PixelHistoryResult, copies: u32) -> Result<(), String> {
    let stats = &result.stats;
    require((stats.replays, stats.copies, stats.readback_bytes, stats.maps) == (1, copies, copies * 256, 1),
        format!("FPH-05 expected one replay and map, {copies} copies, got {stats:?}"))
}

fn target(gpu: &GpuDevice, [width, height]: [u32; 2], format: TextureFormat, sample_count: u32, copy: bool) -> wgpu::TextureView {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("frame debugger pixel history fixture"), size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count, dimension: wgpu::TextureDimension::D2, format, view_formats: &[],
        usage: TextureUsages::RENDER_ATTACHMENT | if copy { TextureUsages::COPY_SRC } else { TextureUsages::empty() },
    }).create_view(&Default::default())
}

fn draw_pipeline(gpu: &GpuDevice, blend: Option<wgpu::BlendState>, samples: u32) -> wgpu::RenderPipeline {
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("frame debugger pixel history fixture"),
        source: wgpu::ShaderSource::Wgsl(r#"
            struct Vertex {
                @builtin(position) pos: vec4f,
                @location(0) @interpolate(flat) color: u32,
            }
            @vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) color: u32) -> Vertex {
                let pos = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
                return Vertex(vec4f(pos, 0.0, 1.0), color);
            }
            @fragment fn fs(input: Vertex) -> @location(0) vec4f {
                switch input.color {
                    case 0u: { return vec4f(1.0, 0.0, 0.0, 0.25); }
                    case 1u: { return vec4f(0.0, 1.0, 0.0, 1.0); }
                    default: { return vec4f(1.0, 1.0, 0.0, 1.0); }
                }
            }
        "#.into()),
    });
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("frame debugger pixel history fixture"), layout: None,
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: SOURCE_FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })] }),
        primitive: Default::default(), multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
        depth_stencil: None, multiview_mask: None, cache: None,
    })
}

#[derive(Clone, Copy)]
struct Draw([u32; 2], u32);

#[derive(Clone, Copy)]
struct FixturePass<'a> {
    label: &'static str,
    target: &'a wgpu::TextureView,
    resolve: Option<&'a wgpu::TextureView>,
    logical_id: u32,
    submit: u32,
    load: LoadOp<Color>,
    store: StoreOp,
    draw_pipeline: Option<&'a wgpu::RenderPipeline>,
    draws: &'a [Draw],
    invalid_view: bool,
}

impl<'a> FixturePass<'a> {
    fn clear(label: &'static str, target: &'a wgpu::TextureView, color: Color) -> Self {
        Self { label, target, resolve: None, logical_id: 0, submit: 0, load: LoadOp::Clear(color), store: StoreOp::Store, draw_pipeline: None, draws: &[], invalid_view: false }
    }

    fn describe<R>(&self, action: impl FnOnce(wgpu::RenderPassDescriptor<'_>, &DebugPass<'_>) -> R) -> R {
        let attachments = [Some(wgpu::RenderPassColorAttachment { view: self.target, resolve_target: self.resolve, depth_slice: None,
            ops: wgpu::Operations { load: self.load, store: self.store } })];
        let desc = wgpu::RenderPassDescriptor { label: Some(self.label), color_attachments: &attachments, ..Default::default() };
        let mut info = DebugPass::from_descriptor(&desc, None, "Fixture Color0", "", None);
        info.color_logical_id = Some(self.logical_id);
        action(desc, &info)
    }

    fn encode(&self, encoder: &mut wgpu::CommandEncoder, desc: wgpu::RenderPassDescriptor<'_>) {
        let mut pass = encoder.begin_render_pass(&desc);
        if let Some(pipeline) = self.draw_pipeline {
            pass.set_pipeline(pipeline);
            for &Draw([x, y], color) in self.draws {
                pass.set_scissor_rect(x, y, 1, 1);
                pass.draw(0..3, color..color + 1);
            }
        }
    }
}

fn sample(gpu: &GpuDevice, passes: &[FixturePass<'_>], mut query: PixelHistoryQuery, source: usize, fail_mapping: bool) -> Result<PixelHistoryResult, String> {
    let mut capture = PixelHistoryCapture::default();
    let mut records = Vec::with_capacity(passes.len());
    let mut next_event = 0;
    for (index, pass) in passes.iter().enumerate() {
        pass.describe(|_, info| capture.record(pass.submit, info, None));
        if pass.invalid_view {
            let color = capture.passes[index][0].as_mut().ok_or("fixture lost invalid output identity")?;
            color.size = [0, 0];
            color.status = Some(PixelHistoryStatus::InvalidAttachment);
        }
        let start = next_event;
        next_event += u32::from(matches!(pass.load, LoadOp::Clear(_))) + pass.draws.len() as u32;
        records.push(PassGroupRecord { pass_index: index as u32, submit_index: pass.submit, pass_label: pass.label.into(),
            graph_node: None, graph_submit_index: None, graph_node_id: None, graph_exec_step: None, color_target: None, depth_target: None,
            directional_targets: None, stencil_target: None, event_range: (start, next_event), gpu_time_ms: None, cpu_encode_us: 0.0, reads: Vec::new(), writes: Vec::new() });
    }
    query.target_id = capture.passes[source][0].as_ref().ok_or("fixture cannot identify the source output")?.id;
    let outputs = capture.passes.iter().zip(&records).filter_map(|(colors, record)| {
        let selected = colors.iter().flatten().find(|color| color.id == query.target_id)?;
        Some((record.pass_index, record, selected))
    });
    let mut batch = PixelBatch::new(gpu, query, outputs);
    if batch.buffer.is_none() { return Ok(batch.finish(false)); }
    let mut tracker = OutputTracker::default();
    let mut pass_index = 0;
    for submit in passes.chunk_by(|first, second| first.submit == second.submit) {
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Pixel History fixture replay") });
        for pass in submit {
            pass.describe(|desc, info| {
                pass.encode(&mut encoder, desc);
                batch.copy(&mut encoder, pass_index, &tracker.observe(pass.submit, info, None));
            });
            pass_index += 1;
        }
        me_gpu::submit_render_commands(&gpu.queue, [encoder.finish()]);
    }
    if fail_mapping { return Ok(batch.finish(false)); }
    let mut readback = batch.map();
    gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(5)) })
        .map_err(|error| format!("Pixel History fixture replay timed out: {error}"))?;
    readback.poll(gpu).ok_or("Pixel History fixture map callback did not finish".into())
}

#[cfg(test)]
#[test]
fn pixel_history_gpu_fixtures() {
    let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).unwrap();
    verify_pixel_history_fixtures(&gpu).unwrap();
}
