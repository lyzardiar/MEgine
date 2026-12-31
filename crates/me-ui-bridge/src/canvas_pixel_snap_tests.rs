use super::{CanvasRawImageAssets, QuadFilter};
use crate::{CanvasRuntime, CanvasScreenPresentation, CanvasViewport, PointerAction};
use bevy_ecs::prelude::*;
use me_asset::{AssetMeta, CookedTexture, CookedTextureFormat, ImporterKind, MipSlice, SpriteFilterMode};
use me_ecs::{ParentEntity, SiblingIndex};
use me_gpu::{GlyphAtlas, GpuDevice, GpuDeviceConfig, wgpu};
use me_platform::MouseButton::Left;
use me_render::{CameraClearFlags, CameraStack2D, CameraStackTarget2D, CanvasDraw, ExtractedScene, SceneRenderer};
use me_scene::{CanvasScaleMode, CanvasScaler, RawImageTexture, RectMask2D, RectTransform, UiButton, UiCanvas, UiImage, UiRawImage};
use me_ui::{TextEngine, UiRect};
use std::{fs, path::Path};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

fn corner(x: f32, y: f32, width: f32, height: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: [x, -y], size_delta: [width, height], ..Default::default() }
}

fn canvas(world: &mut World) -> Entity {
    world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ScaleWithScreenSize,
        reference_resolution: [320.0, 180.0], match_width_or_height: 0.0, ..Default::default() })).id()
}

fn image() -> UiImage { UiImage { color: [1.0, 0.0, 0.0, 1.0], ..Default::default() } }

fn button() -> UiButton {
    UiButton { normal_color: [1.0; 4], hovered_color: [1.0; 4], focused_color: [1.0; 4], pressed_color: [1.0; 4], ..Default::default() }
}

fn check_hits(runtime: &mut CanvasRuntime, world: &mut World, points: &[([f32; 2], Option<Entity>)]) {
    for &(point, expected) in points {
        assert_eq!(runtime.frame().hit_test_detail(point).map(|hit| hit.entity), expected, "hit {point:?}");
        assert!(runtime.handle_pointer(world, Some(point), PointerAction::Press(Left)).is_none());
        assert_eq!(runtime.handle_pointer(world, Some(point), PointerAction::Release(Left)).map(|click| click.button), expected, "Click {point:?}");
    }
}

fn check_pixels(rgba: &[u8], width: u32, pixels: &[(u32, u32, [u8; 4])]) {
    for &(x, y, expected) in pixels {
        let start = ((y * width + x) * 4) as usize;
        assert_eq!(&rgba[start..start + 4], &expected, "pixel {x},{y}");
    }
}

fn edges(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height] }

#[test]
fn raw_image_filter_updates_sampling_without_changing_pixels_or_scene() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let mut text = TextEngine::new();
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/raw-image-filter");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let project = stage.path();
    fs::create_dir(project.join("assets")).unwrap();
    let mut world = World::new();
    world.spawn(CameraStack2D::default());
    let root = canvas(&mut world);
    let rgb = image::RgbaImage::from_raw(2, 1, [RED, [0, 0, 255, 255]].concat()).unwrap();
    let [a, b] = [("assets/a.png", 10.0), ("assets/b.png", 40.0)].map(|(relative, x)| {
        let path = project.join(relative);
        rgb.save(&path).unwrap();
        let meta = AssetMeta::for_path(relative, ImporterKind::TextureColor);
        fs::write(AssetMeta::sidecar_path(&path), ron::to_string(&meta).unwrap()).unwrap();
        let image = UiRawImage { texture: RawImageTexture { path: relative.into(), guid: Some(meta.guid) }, ..Default::default() };
        world.spawn((ParentEntity(root), corner(x, 10.0, 20.0, 10.0), image)).id()
    });
    let authored = world.get::<UiRawImage>(a).unwrap().clone();
    let mut scene = ExtractedScene::default();
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
    let [w, h] = [320, 180];
    let viewport = CanvasViewport::from_target(w, h, 1.0);
    let presentation = CanvasScreenPresentation::build(&mut world, &scene, CameraStackTarget2D { size: [w, h], has_depth: true, max_texture_side: 4096 }).unwrap();
    let mut runtime = CanvasRuntime::default();
    runtime.layout_screen(&mut world, 1, viewport, presentation.canvas_plan());
    let mut capture = |renderer: &mut SceneRenderer, world: &World| {
        let mut primitives = Vec::new();
        runtime.append_screen_primitives(world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut primitives, &mut Vec::new());
        renderer.render_headless_capture_with_draws(&scene, w, h, CanvasDraw { primitives: &primitives, glyph_atlas: Some(&atlas) }).unwrap().0
    };

    CanvasRawImageAssets::sync(&mut world, &mut renderer, project);
    let first = CanvasRawImageAssets::binding(&world, a).unwrap();
    let second = CanvasRawImageAssets::binding(&world, b).unwrap();
    assert_eq!((first.1, second.1), (QuadFilter::Nearest, QuadFilter::Nearest));
    let before = capture(&mut renderer, &world);
    check_pixels(&before, w, &[(18, 15, RED), (48, 15, RED)]);

    let relative = "assets/a.png";
    let mut meta = AssetMeta::for_path(relative, ImporterKind::TextureColor);
    meta.texture.raw_image_filter = SpriteFilterMode::Linear;
    fs::write(AssetMeta::sidecar_path(&project.join(relative)), meta.encode_bin().unwrap()).unwrap();
    CanvasRawImageAssets::sync(&mut world, &mut renderer, project);
    assert_eq!(CanvasRawImageAssets::binding(&world, a), Some((first.0, QuadFilter::Linear)));
    assert_eq!(CanvasRawImageAssets::binding(&world, b), Some(second));
    assert_eq!(world.get::<UiRawImage>(a), Some(&authored));
    let after = capture(&mut renderer, &world);
    check_pixels(&after, w, &[(48, 15, RED)]);
    let mixed = ((15 * w + 18) * 4) as usize;
    assert!(after[mixed] > 0 && after[mixed] < 255 && after[mixed + 2] > 0 && after[mixed + 2] < 255);
    assert_eq!((after[mixed + 1], after[mixed + 3]), (0, 255));
}

#[test]
fn canvas_pixel_snap_shared_pixels_and_clicks() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let mut text = TextEngine::new();
    let texture = renderer.upload_sprite_page(None, &CookedTexture { width: 1, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 1, height: 1, offset: 0, byte_len: 4 }], data: GREEN.to_vec() }).unwrap().texture;
    let mut world = World::new();
    world.spawn(CameraStack2D::default());
    let root = canvas(&mut world);
    let a = world.spawn((ParentEntity(root), SiblingIndex(0), corner(10.25, 12.25, 20.5, 12.5), image(), button())).id();
    let mask = world.spawn((ParentEntity(root), SiblingIndex(1), corner(34.25, 14.25, 10.0, 8.25), RectMask2D { enabled: false, ..Default::default() })).id();
    let b = world.spawn((ParentEntity(mask), corner(-3.5, -2.0, 18.5, 12.5), button(), UiRawImage {
        texture: RawImageTexture { path: "fixture.png".into(), ..Default::default() }, raycast_target: true, ..Default::default()
    })).id();
    world.insert_resource(CanvasRawImageAssets { textures: [(b, (texture, QuadFilter::Nearest))].into(), ..Default::default() });
    let rotated = world.spawn((ParentEntity(root), RectTransform { pivot: [0.5; 2], rotation_degrees: 90.0,
        ..corner(100.25, 40.25, 8.0, 8.0) }, image(), button())).id();
    let narrow = world.spawn((ParentEntity(root), corner(60.0625, 12.25, 0.125, 12.5), RectMask2D { enabled: false, ..Default::default() })).id();
    let child = world.spawn((ParentEntity(narrow), corner(-1.0625, 0.75, 3.0, 10.0), image(), button())).id();
    let stretch_parent = world.spawn((ParentEntity(root), corner(10.25, 59.25, 39.0, 11.0))).id();
    let stretch = world.spawn((ParentEntity(stretch_parent), RectTransform { anchor_max: [0.75, 1.0], ..corner(0.375, 1.0, -0.125, 8.0) }, image())).id();
    let mut scene = ExtractedScene::default();
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
    let mut runtime = CanvasRuntime::default();

    for (size, aligned_a, aligned_b, aligned_mask, aligned_rotated, aligned_stretch, sample_y, narrow_x, continuous_a, continuous_b, off_points, diagonal) in [
        ([640, 360], [21., 25., 62., 50.], [62., 25., 99., 50.], [69., 29., 89., 45.], [193., 73., 209., 89.], [21., 121., 80., 137.], 32, 120,
            [20.5, 24.5, 61.5, 49.5], [61.5, 24.5, 98.5, 49.5], [(20.5, Some(a)), (61.5, Some(b)), (68.75, Some(b))], ([200.5, 80.5], [190.5, 70.5])),
        ([480, 270], [15., 18., 46., 37.], [46., 18., 74., 37.], [51., 21., 66., 34.], [144., 54., 156., 66.], [16., 90., 60., 102.], 25, 90,
            [15.375, 18.375, 46.125, 37.125], [46.125, 18.375, 73.875, 37.125], [(15.25, None), (46., Some(a)), (51.25, None)], ([150.375, 60.375], [143.5, 53.5])),
    ] {
        let [w, h] = size;
        let viewport = CanvasViewport::from_target(w, h, 1.0);
        let presentation = CanvasScreenPresentation::build(&mut world, &scene, CameraStackTarget2D { size, has_depth: true, max_texture_side: 4096 }).unwrap();
        let layout = |runtime: &mut CanvasRuntime, world: &mut World| { runtime.layout_screen(world, 1, viewport, presentation.canvas_plan()); };
        let mut capture = |runtime: &CanvasRuntime, world: &World| {
            let mut primitives = Vec::new();
            runtime.append_screen_primitives(world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut primitives, &mut Vec::new());
            renderer.render_headless_capture_with_draws(&scene, w, h, CanvasDraw { primitives: &primitives, glyph_atlas: Some(&atlas) }).unwrap().0
        };
        let y = sample_y as f32 + 0.5;
        let [left, top, seam, bottom] = aligned_a;
        let right = aligned_b[2];
        let [rl, rt, rr, rb] = aligned_rotated;
        let [_, center_y]: [f32; 2] = diagonal.0;
        let rotation_y = center_y.floor() + 0.5;
        world.get_mut::<UiCanvas>(root).unwrap().pixel_perfect = true;
        world.get_mut::<RectTransform>(rotated).unwrap().rotation_degrees = 90.0;
        world.get_mut::<RectMask2D>(mask).unwrap().enabled = false;
        world.get_mut::<RectMask2D>(narrow).unwrap().enabled = false;
        for swapped in [false, true] {
            world.entity_mut(a).insert(SiblingIndex(u32::from(swapped)));
            world.entity_mut(mask).insert(SiblingIndex(u32::from(!swapped)));
            layout(&mut runtime, &mut world);
            for (entity, expected) in [(a, aligned_a), (b, aligned_b), (rotated, aligned_rotated), (stretch, aligned_stretch)] {
                assert_eq!(edges(runtime.frame().node(entity).unwrap().target_rect), expected);
            }
            let order: Vec<_> = runtime.draw_commands(&world, |_, _, _| None).iter().filter(|draw| [a, b].contains(&draw.entity)).map(|draw| draw.entity).collect();
            assert_eq!(order, if swapped { [b, a] } else { [a, b] });
            let rgba = capture(&runtime, &world);
            check_pixels(&rgba, w, &[(left as u32 - 1, sample_y, BLACK), (left as u32, sample_y, RED), (seam as u32 - 1, sample_y, RED),
                (seam as u32, sample_y, GREEN), (right as u32 - 1, sample_y, GREEN), (right as u32, sample_y, BLACK),
                (rl as u32 - 1, rotation_y as u32, BLACK), (rl as u32, rotation_y as u32, RED), (rr as u32, rotation_y as u32, BLACK), (narrow_x, sample_y, RED)]);
            check_hits(&mut runtime, &mut world, &[([left - 0.125, y], None), ([left, top], Some(a)), ([left, bottom], None), ([seam - 0.125, y], Some(a)),
                ([seam, y], Some(b)), ([right, y], None), ([rl, rotation_y], Some(rotated)), ([rr, rotation_y], None), ([narrow_x as f32, y], Some(child))]);
        }

        world.get_mut::<RectMask2D>(mask).unwrap().enabled = true;
        world.get_mut::<RectMask2D>(narrow).unwrap().enabled = true;
        layout(&mut runtime, &mut world);
        assert_eq!(runtime.frame().node(narrow).unwrap().target_rect.width, 0.0);
        assert!(runtime.frame().clipped_out(child));
        assert_eq!(edges(runtime.frame().node(b).unwrap().clip.unwrap()), aligned_mask);
        let [ml, mt, mr, mb] = aligned_mask;
        let mx = (ml + 2.5) as u32;
        let rgba = capture(&runtime, &world);
        check_pixels(&rgba, w, &[(ml as u32 - 1, sample_y, BLACK), (ml as u32, sample_y, GREEN), (mr as u32 - 1, sample_y, GREEN), (mr as u32, sample_y, BLACK),
            (mx, mt as u32 - 1, BLACK), (mx, mt as u32, GREEN), (mx, mb as u32 - 1, GREEN), (mx, mb as u32, BLACK), (narrow_x, sample_y, BLACK)]);
        check_hits(&mut runtime, &mut world, &[([ml - 0.125, y], None), ([ml, y], Some(b)), ([mr - 0.125, y], Some(b)), ([mr, y], None),
            ([mx as f32 + 0.5, mt - 0.125], None), ([mx as f32 + 0.5, mt], Some(b)), ([mx as f32 + 0.5, mb - 0.125], Some(b)), ([mx as f32 + 0.5, mb], None), ([narrow_x as f32, y], None)]);

        world.get_mut::<RectTransform>(rotated).unwrap().rotation_degrees = 45.0;
        layout(&mut runtime, &mut world);
        let diagonal_rect = runtime.frame().node(rotated).unwrap().target_rect;
        let diagonal_rgba = capture(&runtime, &world);
        check_hits(&mut runtime, &mut world, &[(diagonal.0, Some(rotated)), (diagonal.1, None)]);
        world.get_mut::<UiCanvas>(root).unwrap().pixel_perfect = false;
        layout(&mut runtime, &mut world);
        assert_eq!(runtime.frame().node(rotated).unwrap().target_rect, diagonal_rect);
        let continuous_rgba = capture(&runtime, &world);
        for row in rt as u32 - 5..rb as u32 + 5 {
            let bytes = ((row * w + rl as u32 - 5) * 4) as usize..((row * w + rr as u32 + 5) * 4) as usize;
            assert!(continuous_rgba[bytes.clone()] == diagonal_rgba[bytes], "45 degree image changed at row {row}");
        }
        check_pixels(&continuous_rgba, w, &[(diagonal.1[0] as u32, diagonal.1[1] as u32, BLACK)]);
        check_hits(&mut runtime, &mut world, &[(diagonal.0, Some(rotated)), (diagonal.1, None), ([off_points[2].0, y], off_points[2].1)]);
        world.get_mut::<RectMask2D>(mask).unwrap().enabled = false;
        layout(&mut runtime, &mut world);
        for (entity, expected) in [(a, continuous_a), (b, continuous_b)] {
            for (actual, expected) in edges(runtime.frame().node(entity).unwrap().target_rect).into_iter().zip(expected) {
                assert!((actual - expected).abs() <= 1e-4, "continuous edge {actual} expected {expected}");
            }
        }
        check_hits(&mut runtime, &mut world, &off_points[..2].iter().map(|&(x, expected)| ([x, y], expected)).collect::<Vec<_>>());
    }
}

#[test]
fn canvas_pixel_snap_uses_target_axes_and_unrounded_window_input() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let bleed = world.spawn((ParentEntity(root), corner(-0.25, 0.0, 2.0, 2.0), image(), button())).id();
    let rotated = world.spawn((ParentEntity(root), RectTransform { pivot: [0.5; 2], rotation_degrees: 90.0,
        ..corner(20.25, 20.0, 8.0, 4.0) }, image(), button())).id();
    let mask = world.spawn((ParentEntity(root), RectTransform { pivot: [0.5; 2], rotation_degrees: 90.0,
        ..corner(40.25, 20.0, 8.0, 4.0) }, RectMask2D::default())).id();
    let clipped = world.spawn((ParentEntity(mask), RectTransform { size_delta: [32.0; 2], rotation_degrees: -45.0, ..Default::default() }, image(), button())).id();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport { window_slot: UiRect { x: 80.0, y: 90.0, width: 320.0, height: 180.0 }, target_size: [640, 270], dpi_scale: 1.0 };
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(edges(runtime.frame().node(bleed).unwrap().target_rect), [-1.0, 0.0, 4.0, 3.0]);
    assert_eq!(edges(runtime.frame().node(rotated).unwrap().target_rect), [37.0, 24.0, 45.0, 36.0]);
    let left = runtime.frame().window_to_local(rotated, [98.5, 110.0]).unwrap();
    let right = runtime.frame().window_to_local(rotated, [102.5, 110.0]).unwrap();
    assert!((left.local[1] - 2.0).abs() < 1e-4 && (right.local[1] + 2.0).abs() < 1e-4);
    check_hits(&mut runtime, &mut world, &[([80.0, 90.0], Some(bleed)), ([82.0, 91.0], None),
        ([98.499, 110.0], None), ([98.5, 110.0], Some(rotated)), ([102.5, 110.0], None),
        ([118.499, 110.0], None), ([118.5, 110.0], Some(clipped)), ([122.5, 110.0], None), ([120.0, 106.0], Some(clipped)), ([120.0, 114.0], None)]);
    world.entity_mut(mask).remove::<RectMask2D>().insert(UiImage { color: [0.0; 4], raycast_target: false, clip_children: true, ..Default::default() });
    runtime.layout_frame(&mut world, viewport);
    check_hits(&mut runtime, &mut world, &[([118.5, 110.0], Some(clipped)), ([122.5, 110.0], None)]);
}
