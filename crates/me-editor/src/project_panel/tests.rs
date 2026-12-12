use super::*;
use crate::{controls_ctx::hover_name, workspace::find_rect};
use image::{Rgba, RgbaImage};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use std::{fs, path::Path, time::Instant};

mod scene_path;

pub(super) fn stage() -> me_project::StagingDir {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    fs::create_dir(stage.path().join("assets")).unwrap();
    stage
}

fn panel(state: &EditorState, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_project_body(&mut tree, state, 800.0, height);
    tree.set_root(root);
    tree.compute_layout(800.0, height);
    tree
}

#[test]
fn folder_scroll_reaches_last_row_in_a_short_dock() {
    let dir = stage();
    let root = dir.path().join("assets");
    for name in ["A", "B", "C", "Last"] { fs::create_dir(root.join(name)).unwrap(); }
    let state = EditorState::for_project(dir.path().into(), root);
    for height in [81.0, 134.0, 250.0] {
        state.project_folders.scroll.set(0.0);
        let first = panel(&state, height);
        assert!(find_rect(&first, "ProjFavHeader").is_some());
        let max = state.project_folders.scroll_max.get();
        assert!(max > 0.0);
        state.project_folders.scroll.set(max);
        let bottom = panel(&state, height);
        let last = find_rect(&bottom, "ProjDir_3").expect("last directory");
        assert!(last.y + last.height <= height, "{last:?} must be fully visible");
        assert_eq!(hover_name(&bottom, last.x + 80.0, last.y + 11.0), "ProjDir_3");
    }
    state.project_folders.scroll.set(ROW_H * 7.0);
    let middle = panel(&state, 81.0);
    let fav = find_rect(&middle, "Fav_Audio").unwrap();
    let root = find_rect(&middle, "ProjDir_Root").unwrap();
    assert_eq!(fav.y + ROW_H, root.y);
}

#[test]
fn thumbnail_grid_and_list_hit_the_asset() {
    let dir = stage();
    let root = dir.path().join("assets");
    for i in 0..80 { fs::write(root.join(format!("image{i:02}.PNG")), []).unwrap(); }
    let mut state = EditorState::for_project(dir.path().into(), root);
    for zoom in [72.0, ZOOM_MIN] {
        state.project_zoom = zoom;
        let tree = panel(&state, 192.0);
        let paint = me_ui::UiPainter::collect(&tree);
        let slots: Vec<_> = paint.viewports.iter().filter(|v| thumbnails::slot(v.view_id)).collect();
        assert!(!slots.is_empty() && slots.len() < 20);
        let rect = find_rect(&tree, "ProjItem_0::preview").unwrap();
        assert_eq!(rect.width, if zoom == ZOOM_MIN { 18.0 } else { zoom });
        assert_eq!(hover_name(&tree, rect.x + rect.width / 2.0, rect.y + rect.height / 2.0), "ProjItem_0");
        assert!(find_rect(&tree, "ProjItem_79::preview").is_none());
    }
    state.project_search = "image77".into();
    let filtered = panel(&state, 192.0);
    assert!(filtered.iter().any(|(_, n)| matches!(&n.kind,
        WidgetKind::ViewportSlot { title, .. } if title.ends_with("image77.PNG"))));
}

#[test]
fn expanded_sheet_previews_keep_slice_hit_targets() {
    let dir = stage();
    let root = dir.path().join("assets");
    let sheet = root.join("sheet.png");
    RgbaImage::from_pixel(128, 64, Rgba([8, 35, 170, 255])).save(&sheet).unwrap();
    let mut state = EditorState::for_project(dir.path().into(), root);
    let index = state.asset_index.iter().position(|e| e.path == sheet).unwrap();
    let guid = me_base::AssetGuid::from_hash(b"project-sheet");
    let slices = [0, 64].into_iter().map(|x| me_asset::SpriteSlice {
        id: x + 1, name: format!("part-{x}"), rect_px: [x, 0, 64, 64], pivot: None, border: None,
    }).collect();
    state.project_sprite_sources.insert(sheet.clone(), crate::asset_db::ProjectSpriteSource { index, guid, slices });
    state.expanded_project_sprites.insert(guid);
    for zoom in [72.0, ZOOM_MIN] {
        state.project_zoom = zoom;
        let tree = panel(&state, 300.0);
        let paint = me_ui::UiPainter::collect(&tree);
        let slots: std::collections::HashSet<_> = paint.viewports.iter()
            .filter(|v| thumbnails::slot(v.view_id)).map(|v| v.view_id).collect();
        assert_eq!(slots.len(), 3);
        for x in [0, 64] {
            let name = format!("ProjSlice_{index}-{}", x + 1);
            let r = find_rect(&tree, &format!("{name}::preview_{x}_0_64_64")).unwrap();
            assert_eq!(hover_name(&tree, r.x + 9.0, r.y + 9.0), name);
        }
    }
}

#[test]
fn project_thumbnails_render_in_first_capture() {
    let dir = stage();
    let root = dir.path().join("assets");
    let colors = [[241, 12, 38, 255], [19, 220, 35, 255], [12, 30, 239, 255]];
    for (i, color) in colors.iter().enumerate() {
        RgbaImage::from_pixel(80, 40, Rgba(*color)).save(root.join(format!("{i}.png"))).unwrap();
    }
    let mut state = EditorState::for_project(dir.path().into(), root);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, 800, 256);
    let mut comp = crate::compositor::EditorCompositor::new(gpu.clone(), output.format);
    for (zoom, floating) in [(72.0, false), (ZOOM_MIN, true)] {
        state.project_zoom = zoom;
        let mut tree = panel(&state, 256.0);
        let root = tree.root().unwrap();
        tree.get_mut(root).unwrap().style.overlay = floating;
        let start = Instant::now();
        let paint = comp.collect_ui_paint(&tree);
        comp.render_frame(&[], Default::default(), false, &paint, &output.view, [800, 256]);
        let pixels = output.readback_rgba8(&gpu).unwrap();
        eprintln!("Project capture zoom={zoom} floating={floating} render+readback={:?}", start.elapsed());
        let image = RgbaImage::from_raw(800, 256, pixels).unwrap();
        for (i, color) in colors.iter().enumerate() {
            let r = find_rect(&tree, &format!("ProjItem_{i}::preview")).unwrap();
            let x = (r.x + r.width * 0.5) as u32;
            let center = image.get_pixel(x, (r.y + r.height * 0.5) as u32).0;
            assert!(center.iter().zip(color).all(|(a,b)| a.abs_diff(*b) < 3), "preview {i}: {center:?}");
            let letterbox = image.get_pixel(x, r.y as u32 + 1).0;
            assert!(letterbox[..3].iter().all(|v| *v < 90), "unexpected stretch {letterbox:?}");
        }
    }
}
