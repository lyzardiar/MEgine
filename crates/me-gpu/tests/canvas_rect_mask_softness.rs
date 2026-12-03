use std::sync::Arc;

use me_base::{Mat4, Vec3, Vec4};
use me_gpu::{BindlessTextureTable, CanvasEffect, CanvasEffectSource, CanvasMask, CanvasSoftClip, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget,
    OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadRenderer, OrderedQuadSpace, OrientedClip, ProjectedQuad, QuadFilter, wgpu};

const SIZE: [u32; 2] = [320, 180];
const RECT: [f32; 4] = [40.0, 32.0, 64.0, 48.0];
const WHITE: [f32; 4] = [1.0; 4];

struct Capture {
    gpu: Arc<GpuDevice>,
    target: OffscreenCaptureTarget,
    textures: BindlessTextureTable,
    renderer: OrderedQuadRenderer,
    space: OrderedQuadSpace,
    width: u32,
}

impl Capture {
    fn new([width, height]: [u32; 2]) -> Self {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
        let target = OffscreenCaptureTarget::new(&gpu, width, height);
        let textures = BindlessTextureTable::new(&gpu, 128);
        let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
        Self { gpu, target, textures, renderer, space: OrderedQuadSpace::Screen([width, height]), width }
    }

    fn draw(&mut self, primitives: &[OrderedPrimitive]) -> Vec<u8> {
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.renderer.render_primitives(&self.gpu, &mut encoder, &mut self.textures, OrderedPrimitivePass {
            target: &self.target.view, space: self.space, primitives, glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
        });
        self.gpu.queue.submit(Some(encoder.finish()));
        self.target.readback_rgba8(&self.gpu).unwrap()
    }

    fn gray(&self, pixels: &[u8], points: &[(usize, usize, u8)]) {
        for &(x, y, expected) in points {
            let actual = pixel(pixels, self.width as usize, x, y);
            let tolerance = u8::from(expected > 0 && expected < 255);
            assert!(actual[..3].iter().all(|&channel| channel.abs_diff(expected) <= tolerance) && actual[3] == 255,
                "({x}, {y}): expected gray {expected}, got {actual:?}");
        }
    }
}

fn pixel(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    let i = (y * width + x) * 4;
    pixels[i..i + 4].try_into().unwrap()
}

fn solid(rect: [f32; 4], color: [f32; 4]) -> OrderedQuad { OrderedQuad::solid(rect, color, 0.0, None) }

fn sprite(rect: [f32; 4], texture: u16) -> OrderedQuad {
    OrderedQuad::sprite(rect, [0.0, 0.0, 1.0, 1.0], WHITE, texture, QuadFilter::Nearest, None)
}

fn clips(layers: &[([f32; 4], [u32; 2])]) -> (Vec<OrientedClip>, Arc<[CanvasSoftClip]>) {
    let hard = layers.iter().map(|&(rect, _)| OrientedClip::new(rect, Mat4::IDENTITY)).collect();
    let soft = layers.iter().filter_map(|&([x, y, w, h], softness)| CanvasSoftClip::new([x, y], [x + w, y + h], softness)).collect();
    (hard, soft)
}

#[test]
fn rect_mask_softness_zero_axes_padding_and_nested_clips() {
    let mut capture = Capture::new(SIZE);
    let projection = capture.space.view_proj();
    // The trimmed polygon still has corners in the original, larger quad's space.
    let quad = solid([8.0, 10.0, 160.0, 102.0], WHITE);
    let project = |layers: &[([f32; 4], [u32; 2])]| {
        let (hard, soft) = clips(layers);
        OrderedPrimitive::Projected(ProjectedQuad::new(quad, Mat4::IDENTITY, projection, &hard, None).unwrap().with_canvas_soft_clips(soft))
    };
    let rotation = Mat4::from_translation(Vec3::new(82.0, 50.0, 0.0)) * Mat4::from_rotation_z(0.6_f32.atan2(0.8));
    let rotated_quad = solid([-24.0, -24.0, 48.0, 48.0], [0.0, 0.0, 1.0, 1.0]);
    let zero_clip = [OrientedClip::new(RECT, Mat4::IDENTITY)];
    let rotated = ProjectedQuad::new(rotated_quad, rotation, projection, &zero_clip, None).unwrap();
    let base = ProjectedQuad::new(quad, Mat4::IDENTITY, projection, &zero_clip, None).unwrap();
    // Compare explicit zero softness to the original submission for every channel.
    let baseline = capture.draw(&[OrderedPrimitive::Projected(base), OrderedPrimitive::Projected(rotated.clone())]);
    let zero = capture.draw(&[project(&[(RECT, [0, 0])]), OrderedPrimitive::Projected(rotated.with_canvas_soft_clips(clips(&[(RECT, [0, 0])]).1))]);
    let max_diff = baseline.iter().zip(&zero).map(|(&a, &b)| a.abs_diff(b)).max();
    assert_eq!(max_diff, Some(0), "explicit zero softness max channel delta");
    capture.gray(&zero, &[(39, 56, 0), (40, 56, 255)]);
    assert_eq!(pixel(&zero, 320, 82, 50), [0, 0, 255, 255]);

    let x = capture.draw(&[project(&[(RECT, [9, 0])])]);
    capture.gray(&x, &[(44, 56, 188), (99, 56, 188), (72, 32, 255)]);
    let y = capture.draw(&[project(&[(RECT, [0, 9])])]);
    capture.gray(&y, &[(72, 36, 188), (72, 75, 188), (40, 56, 255)]);
    let xy = capture.draw(&[project(&[(RECT, [9, 9])])]);
    capture.gray(&xy, &[(44, 36, 137), (49, 49, 255), (39, 36, 0)]);
    let cap = capture.draw(&[project(&[(RECT, [1024, 0])])]);
    capture.gray(&cap, &[(55, 56, 185)]);
    let padded = capture.draw(&[project(&[([48.0, 32.0, 56.0, 48.0], [9, 0])])]);
    capture.gray(&padded, &[(44, 56, 0), (52, 56, 188)]);

    // Inner rectangle is the effective AABB of a 20×10 rect rotated with cos=.8 and sin=.6.
    let rotated = capture.draw(&[project(&[([56.0, 32.0, 64.0, 48.0], [11, 0]), ([61.0, 46.0, 22.0, 20.0], [1, 0])])]);
    capture.gray(&rotated, &[(61, 56, 137), (60, 56, 0), (72, 56, 255)]);
    let nested = capture.draw(&[project(&[(RECT, [9, 0]); 4])]);
    capture.gray(&nested, &[(44, 56, 71)]);

    let (hard, soft) = clips(&[(RECT, [9, 0])]);
    let half = solid([40.0, 50.0, 16.0, 8.0], WHITE);
    let translated = Mat4::from_translation(Vec3::new(4.0, 10.0, 0.0));
    let halves = [Mat4::IDENTITY, translated].map(|transform| {
        OrderedPrimitive::Projected(ProjectedQuad::new(half, transform, projection, &hard, None).unwrap().with_canvas_soft_clips(soft.clone()))
    });
    let siblings = capture.draw(&halves);
    capture.gray(&siblings, &[(44, 54, 188), (44, 59, 0), (44, 64, 188)]);

    // These three projected draws share a run. The final hard draw must restore the original bindings.
    let hard_color = |rect, color| OrderedPrimitive::Projected(ProjectedQuad::new(solid(rect, color), Mat4::IDENTITY, projection, &hard, None).unwrap());
    let mixed = capture.draw(&[
        hard_color([44.0, 54.0, 1.0, 2.0], [1.0, 0.0, 0.0, 1.0]),
        project(&[(RECT, [9, 0])]),
        hard_color([44.0, 55.0, 1.0, 1.0], [0.0, 0.0, 1.0, 1.0]),
    ]);
    let over_red = pixel(&mixed, 320, 44, 54);
    let [r, g, b, a] = over_red;
    assert!(r == 255 && g.abs_diff(188) <= 1 && b.abs_diff(188) <= 1 && a == 255, "soft draw over hard red: {over_red:?}");
    assert_eq!(pixel(&mixed, 320, 44, 55), [0, 0, 255, 255]);

    // A fade in the final row proves the shader consumes the runtime count across row boundaries.
    let width = capture.gpu.device.limits().max_texture_dimension_2d as usize;
    let mut deep = vec![CanvasSoftClip::new([-100.0; 2], [200.0; 2], [1, 1]).unwrap(); width / 2];
    deep.push(CanvasSoftClip::new([40.0, 32.0], [104.0, 80.0], [9, 0]).unwrap());
    let single_pixel = ProjectedQuad::new(solid([44.0, 56.0, 1.0, 1.0], WHITE), Mat4::IDENTITY, projection, &zero_clip, None).unwrap();
    let deep_frame = capture.draw(&[OrderedPrimitive::Projected(single_pixel.with_canvas_soft_clips(deep.into()))]);
    capture.gray(&deep_frame, &[(44, 56, 188)]);
    eprintln!("{:?}: zero max delta 0, axes 188, corner/rotated nested 137, four layers 71, texture row crossing passed", capture.gpu.caps.backend);
}

#[test]
fn rect_mask_softness_uses_perspective_correct_plane_distance() {
    let mut capture = Capture::new(SIZE);
    // At (167.5, 89.5), u = 3.84 for w = 80 + u/2, Pxx = 1, Pyy = 16/9.
    let perspective = Mat4::from_cols(Vec4::new(1.0, 0.0, 0.25, 0.5), Vec4::new(0.0, 16.0 / 9.0, 0.0, 0.0), Vec4::Z, Vec4::new(0.0, 0.0, 40.0, 80.0));
    let (hard, soft) = clips(&[([0.0, -12.0, 40.0, 24.0], [8, 0])]);
    let quad = solid([-30.0, -30.0, 100.0, 60.0], WHITE);
    let projected = ProjectedQuad::new(quad, Mat4::IDENTITY, perspective, &hard, None).unwrap().with_canvas_soft_clips(soft);
    let frame = capture.draw(&[OrderedPrimitive::Projected(projected)]);
    capture.gray(&frame, &[(159, 89, 0), (167, 89, 184), (179, 89, 255)]);

    let mut doubled = Capture::new([640, 360]);
    let projection = doubled.space.view_proj() * Mat4::from_scale(Vec3::new(2.0, 2.0, 1.0));
    let (hard, soft) = clips(&[(RECT, [9, 0])]);
    let quad = ProjectedQuad::new(solid([0.0, 0.0, 160.0, 100.0], WHITE), Mat4::IDENTITY, projection, &hard, None).unwrap().with_canvas_soft_clips(soft);
    let frame = doubled.draw(&[OrderedPrimitive::Projected(quad)]);
    doubled.gray(&frame, &[(88, 112, 183)]);
    eprintln!("{:?}: perspective 184, 2× overlay 183", capture.gpu.caps.backend);
}

#[test]
fn rect_mask_softness_preserves_stencil_holes_and_later_siblings() {
    let mut capture = Capture::new(SIZE);
    let mut rgba = [[255, 255, 255, 191]; 48];
    rgba[28][3] = 0; // y=60: texture hole.
    rgba[29][3] = 127; // y=61: a nonzero texel below cutoff.
    let texture = capture.textures.upload_rgba8(&capture.gpu, 1, 48, rgba.as_flattened(), true);
    let opaque = capture.textures.upload_rgba8(&capture.gpu, 1, 1, &[255; 4], true);
    let projection = capture.space.view_proj();
    let (hard, soft) = clips(&[(RECT, [9, 0])]);
    let project = |quad, soft| ProjectedQuad::new(quad, Mat4::IDENTITY, projection, &hard, None).unwrap().with_canvas_soft_clips(soft);
    let scene = |show_graphic, mask_clips: Arc<[CanvasSoftClip]>, child_clips: Arc<[CanvasSoftClip]>| {
        let mask = CanvasMask::new(vec![project(sprite(RECT, texture), mask_clips)], 0.5).unwrap();
        let (push, pop) = mask.pair(0, show_graphic).unwrap();
        let child = OrderedPrimitive::Projected(project(solid([40.0, 54.0, 64.0, 8.0], WHITE), child_clips)).with_stencil_depth(1);

        // The next mask is narrower. Stale stencil outside it would let its red child leak.
        let second = CanvasMask::new(vec![project(sprite([48.0, 64.0, 4.0, 8.0], opaque), Arc::from([]))], 0.5).unwrap();
        let (next_push, next_pop) = second.pair(0, false).unwrap();
        let red = OrderedPrimitive::Projected(project(solid([40.0, 64.0, 24.0, 8.0], [1.0, 0.0, 0.0, 1.0]), Arc::from([]))).with_stencil_depth(1);
        let blue = OrderedPrimitive::Quad(solid([40.0, 72.0, 8.0, 4.0], [0.0, 0.0, 1.0, 1.0]));
        [push, child, pop, next_push, red, next_pop, blue]
    };

    let zero = capture.draw(&scene(false, Arc::from([]), Arc::from([])));
    let hidden = capture.draw(&scene(false, soft.clone(), Arc::from([])));
    assert!(hidden == zero, "hidden Push/Pop must keep the full stencil-dependent image pixel-identical");
    let applied = capture.draw(&scene(false, soft.clone(), soft.clone()));
    capture.gray(&applied, &[(44, 56, 188), (44, 60, 0), (44, 61, 0), (44, 66, 0)]);
    assert_eq!(pixel(&applied, 320, 49, 66), [255, 0, 0, 255]);
    assert_eq!(pixel(&applied, 320, 44, 73), [0, 0, 255, 255]);

    let visible = capture.draw(&scene(true, soft.clone(), soft));
    capture.gray(&visible, &[(44, 48, 165), (44, 56, 216), (44, 60, 0), (44, 61, 0), (44, 66, 165)]);
    assert_eq!(pixel(&visible, 320, 49, 66), [255, 0, 0, 255]);
    assert_eq!(pixel(&visible, 320, 44, 73), [0, 0, 255, 255]);
    eprintln!("{:?}: original alpha cutoff, visible mask 165, stencil pop and later siblings passed", capture.gpu.caps.backend);
}

#[test]
fn rect_mask_softness_applies_after_effect_coverage_and_tint() {
    let mut capture = Capture::new(SIZE);
    let (hard, soft) = clips(&[(RECT, [9, 0])]);
    let projection = capture.space.view_proj();
    let shadow = ProjectedQuad::new(solid(RECT, [1.0, 1.0, 1.0, 0.5]), Mat4::IDENTITY, projection, &hard, None).unwrap().with_canvas_soft_clips(soft);
    let effect = OrderedPrimitive::CanvasEffect(Arc::new(CanvasEffect {
        origin: [40.0, 32.0], size: [64, 48], paint_to_grid: Mat4::IDENTITY,
        source: vec![CanvasEffectSource { quad: solid(RECT, WHITE), sectors: None }], shadow: Some(shadow), outline: None,
    }));
    let frame = capture.draw(&[effect]);
    capture.gray(&frame, &[(44, 56, 137), (72, 56, 188), (39, 56, 0)]);
    eprintln!("{:?}: final effect alpha 0.5 × clip 0.5 gives 137", capture.gpu.caps.backend);
}
