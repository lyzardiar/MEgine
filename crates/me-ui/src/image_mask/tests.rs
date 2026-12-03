use super::*;

fn sampler(alpha: &[u8], size: [u32; 2], rect: [u32; 4], filter: QuadFilter) -> CpuMaskSampler {
    CpuMaskSampler::new(Arc::from(alpha), size, rect, filter).unwrap()
}

#[test]
fn point_and_bilinear_isolate_the_atlas_slice() {
    let pixels = [
        255, 255, 255, 255,
        255,   0,  64, 255,
        255, 128, 255, 255,
        255, 255, 255, 255,
    ];
    let make = |filter| sampler(&pixels, [4; 2], [1, 1, 2, 2], filter);
    let bounds = [0.0, 0.0, 2.0, 2.0];
    let point = make(QuadFilter::Nearest);
    assert_eq!(point.sample([0.999, 0.999], bounds), 0.0);
    assert_eq!(point.sample([1.0, 0.999], bounds), 64.0 / 255.0);
    assert_eq!(point.sample([0.999, 1.0], bounds), 128.0 / 255.0);
    assert_eq!(point.sample([2.0, 2.0], bounds), 1.0);
    let linear = make(QuadFilter::Linear);
    for sampler in [&point, &linear] {
        assert_eq!(sampler.sample([0.0, 0.0], bounds), 0.0);
        assert_eq!(sampler.sample([2.0, 0.0], bounds), 64.0 / 255.0);
        assert_eq!(sampler.sample([0.0, 2.0], bounds), 128.0 / 255.0);
    }
    assert!((linear.sample([1.0, 1.0], bounds) - 447.0 / 1020.0).abs() < 1e-6);
    assert_eq!(linear.sample([0.0, 2.0], [0.0, 0.0, 1.0, 1.0]), 0.0);
    assert_eq!(linear.sample([f32::NAN, 0.0], bounds), 0.0);
    assert!(CpuMaskSampler::new(Arc::from(pixels), [4; 2], [3, 1, 2, 2], QuadFilter::Linear).is_none());
    assert!(CpuMaskSampler::new(Arc::from(pixels), [4, 5], [1, 1, 2, 2], QuadFilter::Linear).is_none());
}

#[test]
fn aspect_fit_leaves_blank_bands_and_matches_snapped_draw_edges() {
    let sampler = sampler(&[255; 2], [2, 1], [0, 0, 2, 1], QuadFilter::Nearest);
    let outer = UiRect { x: -3.2, y: -5.1, width: 8.0, height: 8.0 };
    let geometry = canvas_mask_geometry(outer, SpriteDrawMode::Simple, [2, 1], [0.0; 4], [1.0; 2], true, true);
    assert_eq!(geometry.quads[0].target, [-3.0, -3.0, 5.0, 1.0]);
    for y in [-4.0, 1.0, 2.0] {
        assert!(!sampler.passes([0.0, y], &geometry.quads, 0.0));
    }
    assert_eq!(sampler.alpha_at([0.0, -3.0], &geometry.quads), 1.0);
    let collapsed = UiRect { width: 0.0, ..outer };
    assert!(canvas_mask_geometry(collapsed, SpriteDrawMode::Simple, [2, 1], [0.0; 4], [1.0; 2], true, false).quads.is_empty());
}

#[test]
fn tiled_tail_uses_the_whole_block_and_sliced_reuses_draw_fallback() {
    let sampler = sampler(&[255, 0, 128, 255], [4, 1], [0, 0, 4, 1], QuadFilter::Linear);
    let outer = UiRect { x: 0.0, y: 0.0, width: 7.0, height: 1.0 };
    let border = [1.0, 0.0, 1.0, 0.0];
    let build = |rect, mode| canvas_mask_geometry(rect, mode, [4, 1], border, [1.0; 2], false, false);
    let tiled = build(outer, SpriteDrawMode::Tiled);
    assert_eq!(tiled.quads[3].source, [1.0, 0.0, 2.0, 1.0]);
    assert_eq!(tiled.quads[3].sample, [1.0, 0.0, 3.0, 1.0]);
    for x in [1.0, 3.0, 5.0] { assert_eq!(sampler.alpha_at([x, 0.5], &tiled.quads), 0.0); }
    assert_eq!(sampler.alpha_at([5.75, 0.5], &tiled.quads), 32.0 / 255.0);
    assert_eq!(sampler.alpha_at([6.0, 0.5], &tiled.quads), 1.0);

    let large = UiRect { width: 10_000.0, ..outer };
    let fallback = build(large, SpriteDrawMode::Tiled);
    assert!(fallback.tile_limit);
    assert_eq!(fallback.quads, build(large, SpriteDrawMode::Sliced).quads);

    let hole = canvas_mask_geometry(outer, SpriteDrawMode::Sliced, [4, 1], [1.0, 0.0, 3.0, 0.0], [1.0; 2], false, false);
    assert_eq!(sampler.alpha_at([2.5, 0.5], &hole.quads), 0.0);
    let squeeze = build(UiRect { width: 1.0, ..outer }, SpriteDrawMode::Sliced);
    assert_eq!(squeeze.quads[0].target, [0.0, 0.0, 0.5, 1.0]);
    assert_eq!(squeeze.quads[1].target, [0.5, 0.0, 1.0, 1.0]);
    assert!((sampler.alpha_at([0.5, 0.5], &squeeze.quads) - 383.0 / 510.0).abs() < 1e-6);
    assert_eq!(sampler.alpha_at([0.75, 0.5], &squeeze.quads), 1.0);
}

#[test]
fn source_alpha_clamps_sliced_blocks_and_keeps_the_full_tiled_tail_block() {
    let sampler = sampler(&[255, 0, 128, 255, 0].repeat(5), [5; 2], [0, 0, 5, 5], QuadFilter::Linear);
    let outer = UiRect { x: 0.0, y: 0.0, width: 9.5, height: 5.0 };
    let build = |mode| canvas_mask_geometry(outer, mode, [5; 2], [1.0; 4], [1.0; 2], false, false);
    let sliced = build(SpriteDrawMode::Sliced);
    let point = [1.0, 2.5];
    let center = sliced.quads.iter().find(|quad| sampler.observe_quad(point, quad).is_some()).unwrap();
    assert_eq!(sampler.observe_quad(point, center).unwrap().alpha, 0.5);
    assert_eq!(sampler.observe_sliced_quad(point, center).unwrap().alpha, 0.0);

    let tiled = build(SpriteDrawMode::Tiled);
    assert_eq!(sampler.alpha_at([3.875, 2.5], &tiled.quads), 1.0);
    assert!((sampler.alpha_at([8.375, 2.5], &tiled.quads) - 112.0 / 255.0).abs() < 1e-6);
}

#[test]
fn cutoff_is_inclusive_for_positive_alpha_and_normalizes_invalid_values() {
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(effective_alpha_cutoff(invalid), DEFAULT_ALPHA_CUTOFF);
    }
    assert_eq!(effective_alpha_cutoff(-0.0).to_bits(), 0.0f32.to_bits());
    for cutoff in [-1.0, 0.0] {
        assert!(!mask_alpha_passes(0.0, cutoff));
        assert!(mask_alpha_passes(1.0 / 255.0, cutoff));
    }
    assert!(!mask_alpha_passes(12.0 / 255.0, DEFAULT_ALPHA_CUTOFF));
    assert!(mask_alpha_passes(13.0 / 255.0, DEFAULT_ALPHA_CUTOFF));
    assert!(mask_alpha_passes(13.0 / 255.0, 13.0 / 255.0));
    for cutoff in [1.0, 2.0] {
        assert!(!mask_alpha_passes(254.0 / 255.0, cutoff));
        assert!(mask_alpha_passes(1.0, cutoff));
    }
}
