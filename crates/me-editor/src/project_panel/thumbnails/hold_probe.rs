//! Run with `cargo test -p me-editor project_tab_atlas_hot_return -- --ignored --nocapture`.
//! On the old renderer use the probe-only patch with MENGINE_EXPECT_COLD_TAB_SWITCH=1.
use super::*;
use image::{Rgba, RgbaImage};
use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};
use me_ui::{UiRect, ViewportSlotRect};
use std::time::{Duration, Instant};

const SIZE: [u32; 2] = [3840, 2160];
const SCALE: u32 = 8;
const COUNT: u32 = 1200;
const INSPECTOR_COLOR: [u8; 4] = [244, 43, 97, 255];
const BACKGROUND: [u8; 4] = [0, 0, 0, 255];

fn color(index: u32) -> [u8; 4] {
    [index as u8, (index >> 8) as u8, 180, 255]
}

fn tile(index: u32) -> UiRect {
    UiRect {
        x: (index % 60 * 56) as f32,
        y: (index / 60 * 56) as f32,
        width: 32.0,
        height: 32.0,
    }
}

fn preview(
    tree: &mut UiTree,
    paint: &mut PaintOutput,
    root: UiNodeId,
    id: u32,
    path: &Path,
    rect: UiRect,
) {
    let node = tree.spawn(
        format!("Preview-{id}"),
        WidgetKind::ViewportSlot {
            view_id: id,
            title: path.to_str().unwrap().to_owned(),
        },
        UiStyle::default(),
    );
    tree.add_child(root, node);
    paint.viewports.push(ViewportSlotRect { view_id: id, rect });
}

fn frame(
    renderer: &mut Renderer,
    gpu: &GpuDevice,
    native: &wgpu::TextureView,
    paint: &PaintOutput,
) -> (usize, usize) {
    renderer.prepare(gpu, native.texture().format(), paint, native, SIZE);
    gpu.queue.submit([]);
    renderer
        .atlas
        .as_ref()
        .map_or((0, 0), |atlas| (atlas.draw_count(), atlas.last_uploads))
}

fn settle(
    renderer: &mut Renderer,
    gpu: &GpuDevice,
    native: &wgpu::TextureView,
    paint: &PaintOutput,
) -> (usize, usize) {
    let start = Instant::now();
    let mut uploads = 0;
    for frame_index in 1.. {
        let (ready, uploaded) = frame(renderer, gpu, native, paint);
        uploads += uploaded;
        assert!(uploaded <= 16);
        if ready == paint.viewports.len() {
            return (frame_index, uploads);
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "only {ready} textures settled, uploaded {uploads}"
        );
        std::thread::sleep(Duration::from_millis(4));
    }
    unreachable!()
}

fn rgba(renderer: &Renderer, gpu: &GpuDevice, output: &OffscreenCaptureTarget) -> Vec<u8> {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("clear tab probe target"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &output.view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    renderer.draw(&mut encoder, &output.view, Layer::Base);
    gpu.queue.submit([encoder.finish()]);
    output.readback_rgba8(gpu).unwrap()
}

fn assert_center(rgba: &[u8], rect: UiRect, expected: [u8; 4]) {
    let x = (rect.x + rect.width / 2.0) as u32 / SCALE;
    let y = (rect.y + rect.height / 2.0) as u32 / SCALE;
    let start = ((y * (SIZE[0] / SCALE) + x) * 4) as usize;
    let actual = &rgba[start..start + 4];
    assert!(
        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
        "{x},{y}: {actual:?} != {expected:?}"
    );
}

#[test]
#[ignore = "4K headless GPU Project hot-tab comparison"]
fn project_tab_atlas_hot_return() {
    let temp = crate::project_panel::tests::stage();
    let assets = temp.path().join("assets");
    let mut tree = UiTree::new();
    let root = tree.spawn("Preview host", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    let mut grid = PaintOutput::default();
    for index in 0..COUNT {
        let path = assets.join(format!("tile-{index}.png"));
        RgbaImage::from_pixel(16, 16, Rgba(color(index)))
            .save(&path)
            .unwrap();
        preview(
            &mut tree,
            &mut grid,
            root,
            FIRST + index,
            &path,
            tile(index),
        );
    }
    let inspector = UiRect {
        x: 3400.0,
        y: 224.0,
        width: 344.0,
        height: 256.0,
    };
    let selected = assets.join("Inspector.png");
    RgbaImage::from_pixel(160, 96, Rgba(INSPECTOR_COLOR))
        .save(&selected)
        .unwrap();
    let mut inspector_only = PaintOutput::default();
    preview(
        &mut tree,
        &mut inspector_only,
        root,
        INSPECTOR_PREVIEW,
        &selected,
        inspector,
    );
    let no_slots = PaintOutput::default();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig {
        enable_validation: true,
        ..Default::default()
    })
    .unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0] / SCALE, SIZE[1] / SCALE);
    // Use native texture flags for async preparation; use the smaller target only for pixel readback.
    let native = gpu
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("4K native Project tab probe"),
            size: wgpu::Extent3d {
                width: SIZE[0],
                height: SIZE[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: output.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default());
    let baseline =
        std::env::var_os("MENGINE_EXPECT_COLD_TAB_SWITCH").is_some_and(|value| value == "1");
    let samples = [3, 599, COUNT - 1];
    let mut renderer = Renderer::default();
    renderer.set_project_root(temp.path());
    renderer.collect(&tree, &grid);
    let (_, cold_uploads) = settle(&mut renderer, &gpu, &native, &grid);
    assert_eq!(cold_uploads, COUNT as usize);

    for hidden in [&no_slots, &inspector_only] {
        renderer.collect(&tree, hidden);
        if hidden.viewports.is_empty() {
            assert_eq!(frame(&mut renderer, &gpu, &native, hidden), (0, 0));
        } else {
            let (_, uploads) = settle(&mut renderer, &gpu, &native, hidden);
            assert_eq!(uploads, 1);
        }
        let pixels = rgba(&renderer, &gpu, &output);
        for index in samples {
            assert_center(&pixels, tile(index), BACKGROUND);
        }
        let expected = if hidden.viewports.is_empty() {
            BACKGROUND
        } else {
            INSPECTOR_COLOR
        };
        assert_center(&pixels, inspector, expected);

        renderer.collect(&tree, &grid);
        let (first_ready, first_uploads) = frame(&mut renderer, &gpu, &native, &grid);
        let (frames, uploads) = if baseline {
            assert!(first_ready <= 16, "baseline unexpectedly retained the grid");
            let (tail_frames, tail_uploads) = settle(&mut renderer, &gpu, &native, &grid);
            (1 + tail_frames, first_uploads + tail_uploads)
        } else {
            assert_eq!(first_ready, COUNT as usize);
            (1, first_uploads)
        };
        assert_eq!(uploads, if baseline { COUNT as usize } else { 0 });
        let pixels = rgba(&renderer, &gpu, &output);
        for index in samples {
            assert_center(&pixels, tile(index), color(index));
        }
        assert_center(&pixels, inspector, BACKGROUND);
        eprintln!(
            "Project hot tab baseline={baseline} hidden_slots={} first_ready={first_ready}/{COUNT} first_uploads={first_uploads} return_frames={frames} return_uploads={uploads}",
            hidden.viewports.len()
        );
    }

    if !baseline {
        // The index can move while keeping the same grid of source paths. Verify that
        // only a replaced image gets new pixels and that no stale version is exposed.
        let versions = renderer.cache.decoded_versions();
        for changed in [false, true] {
            let index = 599;
            if changed {
                RgbaImage::from_pixel(16, 16, Rgba(INSPECTOR_COLOR))
                    .save(assets.join(format!("tile-{index}.png")))
                    .unwrap();
            }
            renderer.revision += 1;
            renderer.cache.set_preview_paths(&Default::default(), None);
            let start = Instant::now();
            let (ready, first_uploads) = frame(&mut renderer, &gpu, &native, &grid);
            assert_eq!((ready, first_uploads), (0, 0));
            let (frames, uploads) = settle(&mut renderer, &gpu, &native, &grid);
            let elapsed = start.elapsed();
            assert_eq!(uploads, usize::from(changed));
            assert_eq!(renderer.cache.decoded_versions() - versions, u64::from(changed));
            let pixels = rgba(&renderer, &gpu, &output);
            assert_center(&pixels, tile(index), if changed { INSPECTOR_COLOR } else { color(index) });
            assert_center(&pixels, tile(COUNT - 1), color(COUNT - 1));
            eprintln!("Project reindex visible={COUNT} replaced={changed} uploads={uploads} frames={} ready={elapsed:?}", frames + 1);
        }
    }

    if !baseline {
        // Repeat with the real native refresh, including the Project row snapshot,
        // background catalog scan and its handoff to the first post-publication draw.
        let mut app = crate::build_editor_shell_app(true);
        let mut state = crate::state::EditorState::for_project(temp.path().into(), assets.clone());
        state.asset_refresh.native = true;
        state.project_zoom = crate::project_panel::LIST_MODE_ZOOM;
        for changed in [false, true] {
            let mut page = UiTree::new();
            let root = crate::project_panel::build_project_body(&mut page, &state, SIZE[0] as f32, SIZE[1] as f32);
            page.set_root(root);
            assert!(crate::project_panel::rows::visible_image_paths(&state).len() >= COUNT as usize);
            let index = 599;
            if changed {
                RgbaImage::from_pixel(16, 16, Rgba(color(index)))
                    .save(assets.join(format!("tile-{index}.png")))
                    .unwrap();
            }
            let versions = renderer.cache.decoded_versions();
            let revision = state.asset_index_revision;
            let start = Instant::now();
            state.request_asset_refresh(&mut app);
            let submitted = start.elapsed();
            while state.asset_refresh.running() {
                assert!(start.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(1));
                state.poll_asset_refresh(&mut app);
            }
            let published = start.elapsed();
            assert_eq!(state.asset_index_revision, revision + 1);
            renderer.revision = state.asset_index_revision;
            renderer.anticipate(&state);
            let (ready, first_uploads) = frame(&mut renderer, &gpu, &native, &grid);
            let first = start.elapsed();
            assert_eq!((ready, first_uploads), (COUNT as usize - usize::from(changed), 0));
            let pixels = rgba(&renderer, &gpu, &output);
            assert_center(&pixels, tile(index), if changed { BACKGROUND } else { INSPECTOR_COLOR });
            assert_center(&pixels, tile(COUNT - 1), color(COUNT - 1));
            let (extra_frames, uploads) = if changed {
                settle(&mut renderer, &gpu, &native, &grid)
            } else {
                (0, 0)
            };
            let elapsed = if changed { start.elapsed() } else { first };
            assert_eq!(uploads, usize::from(changed));
            assert_eq!(renderer.cache.decoded_versions() - versions, u64::from(changed));
            if changed {
                assert_center(&rgba(&renderer, &gpu, &output), tile(index), color(index));
            }
            eprintln!("Native reindex replaced={changed} submitted={submitted:?} published={published:?} first={ready}/{COUNT} first_time={first:?} uploads={uploads} frames={} total={elapsed:?}", 1 + extra_frames);
        }
    }

    // A changed visible grid should use a layout sized for that grid immediately.
    let large = UiRect {
        x: 16.0,
        y: 16.0,
        width: 192.0,
        height: 192.0,
    };
    let mut zoomed = PaintOutput::default();
    preview(
        &mut tree,
        &mut zoomed,
        root,
        FIRST + COUNT,
        &assets.join("tile-3.png"),
        large,
    );
    renderer.collect(&tree, &no_slots);
    assert_eq!(frame(&mut renderer, &gpu, &native, &no_slots), (0, 0));
    renderer.collect(&tree, &zoomed);
    assert_eq!(settle(&mut renderer, &gpu, &native, &zoomed).1, 1);
    assert_eq!(renderer.atlas.as_ref().unwrap().layout.edge, 160);
    let pixels = rgba(&renderer, &gpu, &output);
    assert_center(&pixels, large, color(3));
    assert_center(&pixels, tile(COUNT - 1), BACKGROUND);

    // A later frame outside the grace period releases GPU state for a fully hidden tab.
    renderer.collect(&tree, &no_slots);
    assert_eq!(frame(&mut renderer, &gpu, &native, &no_slots), (0, 0));
    std::thread::sleep(Duration::from_millis(2100));
    assert_eq!(frame(&mut renderer, &gpu, &native, &no_slots), (0, 0));
    assert!(renderer.atlas.is_none());

    // A project switch cannot reuse the previous project's held atlas or display its colors.
    renderer.collect(&tree, &zoomed);
    assert_eq!(settle(&mut renderer, &gpu, &native, &zoomed).1, 1);
    renderer.collect(&tree, &no_slots);
    assert_eq!(frame(&mut renderer, &gpu, &native, &no_slots), (0, 0));
    let next = crate::project_panel::tests::stage();
    let new_path = next.path().join("assets/tile-3.png");
    RgbaImage::from_pixel(16, 16, Rgba(INSPECTOR_COLOR))
        .save(&new_path)
        .unwrap();
    let mut new_grid = PaintOutput::default();
    preview(
        &mut tree,
        &mut new_grid,
        root,
        FIRST + COUNT + 1,
        &new_path,
        large,
    );
    renderer.set_project_root(next.path());
    assert!(renderer.atlas.is_none());
    renderer.collect(&tree, &new_grid);
    assert_eq!(settle(&mut renderer, &gpu, &native, &new_grid).1, 1);
    let pixels = rgba(&renderer, &gpu, &output);
    assert_center(&pixels, large, INSPECTOR_COLOR);
    assert_center(&pixels, tile(COUNT - 1), BACKGROUND);
}
