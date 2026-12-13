//! Height, fit and magnification for the selected asset. Display-only state is
//! independent of scene undo, importer drafts, and the Project thumbnail cache.
use crate::inspector_anim2d::events::preview as clip;
use crate::{controls_ctx::hover_name, kit, state::{EditorState, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::{cell::Cell, path::{Path, PathBuf}};
use winit::event::{ElementState, MouseButton};

pub(crate) const GRIP: &str = "AssetPreviewResize";
const ZOOM: &str = "AssetPreviewMagnify";
const ALPHA: &str = "AssetPreviewAlpha";
const AREA: &str = "AssetInspectorPreview";
const SPRITE: &str = "SpritePreviewBox";
const DEFAULT_HEIGHT: f32 = 180.0;
const MAX_AUTO_HEIGHT: f32 = 360.0;

struct Capture {
    path: PathBuf,
    origin: [f32; 2],
    action: Gesture,
}

enum Gesture { Clip, Height(f32), Pan { start: [f32; 2], area: UiRect } }

#[derive(Default)]
pub(crate) struct State {
    pub(crate) clip: std::cell::RefCell<clip::Session>,
    requested_height: Option<f32>,
    limit: Cell<f32>,
    magnified: Option<PathBuf>,
    pan: [f32; 2],
    capture: Option<Capture>,
    pressed: bool,
}

impl State {
    pub(crate) fn height(&self, limit: f32) -> f32 {
        self.height_or(limit, DEFAULT_HEIGHT)
    }

    fn height_or(&self, limit: f32, preferred: f32) -> f32 {
        self.limit.set(limit);
        self.requested_height.unwrap_or(preferred).clamp(48.0_f32.min(limit), limit)
    }

    pub(crate) fn release(&mut self) { self.capture = None; self.pressed = false; }
}

fn source(state: &EditorState) -> Option<&Path> {
    if state.inspector_locked { state.locked_asset.as_ref().map(|asset| asset.path.as_path()) }
    else {
        crate::inspector_panel::asset_lock::selected_preview(state)
            .or_else(|| crate::inspector_panel::prefab::variant_asset::selected(state))
    }
}

pub(crate) fn toolbar(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, caption: &str, transformed: bool, alpha: Option<bool>) {
    let row = kit::row(tree, "AssetInspectorPreviewRow", 24.0, 4.0, [4.0; 2]);
    let title = kit::text_grow(tree, "AssetInspectorPreviewCaption", caption, 11.0, pk::MUTED, FontKind::Sans);
    tree.get_mut(title).unwrap().style.ellipsis = true;
    let button = kit::text_btn(tree, state, ZOOM, None, if transformed { "Fit" } else { "2×" }, false, 22.0, true, false, pk::TEXT);
    tree.get_mut(button).unwrap().accessible_label = Some(if transformed { "Fit entire preview" } else { "Magnify preview 2×" }.into());
    tree.add_child(row, title);
    if let Some(on) = alpha {
        let channel = kit::text_btn(tree, state, ALPHA, None, "Alpha", false, 22.0, true, on, if on { pk::HI } else { pk::TEXT });
        tree.get_mut(channel).unwrap().accessible_label = Some(if on { "Show texture in color" } else { "Show alpha as grayscale" }.into());
        tree.add_child(row, channel);
    }
    tree.add_child(row, button);
    tree.add_child(parent, row);
}

pub(crate) fn grip(tree: &mut UiTree, parent: UiNodeId) {
    let grip = tree.spawn(GRIP, WidgetKind::Panel, UiStyle { height: Some(14.0), flex_shrink: 0.0,
        align_items: Some(Align::Center), justify: Some(Align::Center), fill_color: pk::SIDE, ..Default::default() });
    tree.get_mut(grip).unwrap().accessible_label = Some("Drag to resize preview. Double-click to restore the default height.".into());
    let bar = tree.spawn("AssetPreviewResize::bar", WidgetKind::Panel, UiStyle {
        width: Some(36.0), height: Some(3.0), corner_radius: 1.5, fill_color: pk::MUTED, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(grip, bar);
    tree.add_child(parent, grip);
}

pub(crate) fn attach(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, path: &Path, width: f32, available: f32) {
    let limit = available - 42.0;
    if width < 72.0 || limit < 32.0 { return; }
    let detail = crate::project_panel::thumbnails::supports_detail(path);
    let height = if detail {
        // Preserve an explicit drag until a double-click restores automatic sizing.
        state.asset_preview.height_or(limit, width.min(MAX_AUTO_HEIGHT))
    } else {
        state.asset_preview.height(limit)
    };
    let magnified = state.asset_preview.magnified.as_deref() == Some(path);
    let caption = if detail {
        "Preview · ≤512 px"
    } else {
        "Thumbnail · ≤160 px"
    };
    toolbar(tree, state, parent, caption, magnified, None);
    let area = tree.spawn(AREA, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), height: Some(height), flex_shrink: 0.0,
        clip_children: true, fill_color: pk::EDITOR, ..Default::default()
    });
    let label = kit::text(tree, "AssetInspectorPreview::placeholder", "Loading or unavailable", 10.5, pk::MUTED, FontKind::Sans, Some(width));
    let style = tree.get(label).unwrap().style;
    tree.set_style(label, UiStyle { height: Some(height), text_align: TextAlign::Center, hit_test_transparent: true, ..style });
    tree.add_child(area, label);
    let view = if magnified {
        let [dx, dy] = bounded_pan(state.asset_preview.pan, width, height);
        [dx - width * 0.5, dy - height * 0.5, 2.0 * width, 2.0 * height]
    } else { [0.0, 0.0, width, height] };
    crate::project_panel::thumbnails::attach_inspector(tree, area, path, view);
    tree.add_child(parent, area);
    grip(tree, parent);
}

fn bounded_pan([x, y]: [f32; 2], width: f32, height: f32) -> [f32; 2] {
    [x.clamp(-width * 0.5, width * 0.5), y.clamp(-height * 0.5, height * 0.5)]
}

pub(crate) fn pointer(state: &mut EditorState, tree: &UiTree, point: [f32; 2], button: MouseButton, edge: ElementState) -> bool {
    if state.asset_preview.capture.is_some() {
        if button == MouseButton::Left && !edge.is_pressed() {
            motion(state, Some(tree), point);
            state.asset_preview.release();
        } else if button == MouseButton::Right && edge.is_pressed() { state.asset_preview.release(); }
        return true;
    }
    if button == MouseButton::Left && !edge.is_pressed() { return std::mem::take(&mut state.asset_preview.pressed); }
    if button != MouseButton::Left || state.open_menu != OpenMenu::None || source(state).is_none() { return false; }
    let name = hover_name(tree, point[0], point[1]);
    if matches!(name.as_str(), clip::PLAY | clip::RAIL) {
        state.asset_preview.pressed = true;
        let drag = state.asset_preview.clip.borrow_mut().input(state, tree, point[0], name == clip::PLAY);
        if let Some(path) = drag {
            state.asset_preview.capture = Some(Capture { path, origin: point, action: Gesture::Clip });
        }
        return true;
    }
    if !matches!(name.as_str(), GRIP | ZOOM | AREA | ALPHA) { return false; }
    state.asset_preview.pressed = true;
    let Some(path) = source(state).map(Path::to_owned) else { return true };
    let sprite = find_rect(tree, SPRITE);
    let Some(area) = sprite.or_else(|| find_rect(tree, AREA)) else { return true; };
    let view = if sprite.is_some() { crate::sprite_importer::VIEW_ID } else { crate::project_panel::thumbnails::INSPECTOR_PREVIEW };
    if !tree.iter().any(|(_, n)| matches!(&n.kind, WidgetKind::ViewportSlot { view_id, title }
        if *view_id == view && Path::new(title) == path)) { return true; }
    let key = format!("{name}:{}", path.display());
    let double = state.register_click(&key);
    let preview = &mut state.asset_preview;
    let action = match name.as_str() {
        GRIP if double => { preview.requested_height = None; return true; }
        GRIP => Gesture::Height(area.height),
        ALPHA if sprite.is_some() => {
            state.sprite_normal_preview.alpha_only = !state.sprite_normal_preview.alpha_only;
            return true;
        }
        ZOOM if sprite.is_some() => {
            let normal = &mut state.sprite_normal_preview;
            normal.zoom = if normal.zoom == 1.0 && normal.pan == [0.0; 2] { 2.0 } else { 1.0 };
            normal.pan = [0.0; 2];
            return true;
        }
        ZOOM => {
            preview.magnified = (preview.magnified.as_ref() != Some(&path)).then_some(path);
            preview.pan = [0.0; 2];
            return true;
        }
        AREA if preview.magnified.as_ref() == Some(&path) => Gesture::Pan { start: bounded_pan(preview.pan, area.width, area.height), area },
        _ => return true,
    };
    preview.capture = Some(Capture { path, origin: point, action });
    true
}

pub(crate) fn motion(state: &mut EditorState, tree: Option<&UiTree>, point: [f32; 2]) -> bool {
    let Some(drag) = state.asset_preview.capture.as_ref() else { return false; };
    if matches!(drag.action, Gesture::Clip) {
        let valid = state.open_menu == OpenMenu::None && source(state) == Some(drag.path.as_path())
            && tree.is_some_and(|tree| state.asset_preview.clip.borrow_mut().input(state, tree, point[0], false).is_some());
        if !valid { state.asset_preview.release(); }
        return true;
    }
    if source(state) != Some(drag.path.as_path()) || state.open_menu != OpenMenu::None
        || tree.is_none_or(|tree| find_rect(tree, GRIP).is_none()) {
        state.asset_preview.release();
        return true;
    }
    let [dx, dy] = [point[0] - drag.origin[0], point[1] - drag.origin[1]];
    if dx.abs().max(dy.abs()) < 2.0 && state.last_click.is_some() { return true; }
    state.last_click = None;
    match drag.action {
        Gesture::Clip => unreachable!(),
        Gesture::Height(start) => {
            let limit = state.asset_preview.limit.get();
            state.asset_preview.requested_height = Some((start + dy).clamp(48.0_f32.min(limit), limit));
        }
        Gesture::Pan { start, area } => {
            state.asset_preview.pan = bounded_pan([start[0] + dx, start[1] + dy], area.width, area.height);
        }
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{controls::EditorInputController, state::FocusPanel};
    use me_app::App;

    fn rect(tree: &UiTree, name: &str) -> UiRect { find_rect(tree, name).unwrap_or_else(|| panic!("missing {name}")) }
    fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }

    fn document(state: &EditorState, path: &Path, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = super::super::build_asset_inspector(&mut tree, state, path, width, 680.0);
        tree.set_root(root);
        tree.compute_layout(width, 680.0);
        tree
    }

    fn button(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, tree: &UiTree, point: [f32; 2], pressed: bool) {
        input.cursor_px = point;
        input.handle_mouse_button(MouseButton::Left, if pressed { ElementState::Pressed } else { ElementState::Released }, tree, state, app, None);
    }

    #[test]
    fn asset_preview_drawer_native_resize_reset_zoom_pan_and_clip() {
        let stage = super::super::asset_preview_tests::stage();
        let path = stage.path().join("Wide.prefab.ron");
        std::fs::write(&path, "asset").unwrap();
        let mut state = EditorState::default();
        state.selected_asset = Some(path.clone());
        state.focus_panel = FocusPanel::Project;
        let mut app = crate::build_editor_app(true);
        let mut input = EditorInputController::default();
        let tree = document(&state, &path, 528.0);
        let area = rect(&tree, AREA);
        assert_eq!((area.width, area.height), (528.0, MAX_AUTO_HEIGHT));
        assert!(rect(&tree, "AssetInspActions").y + rect(&tree, "AssetInspActions").height <= area.y);
        let grip = center(rect(&tree, GRIP));
        button(&mut input, &mut state, &mut app, &tree, grip, true);
        let end = [grip[0] + 600.0, grip[1] + 72.0];
        input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut state, &mut app);
        button(&mut input, &mut state, &mut app, &tree, end, false);
        let tree = document(&state, &path, 528.0);
        assert_eq!(rect(&tree, AREA).height, MAX_AUTO_HEIGHT + 72.0);
        let resized = document(&state, &path, 290.0);
        assert_eq!(rect(&resized, AREA).height, MAX_AUTO_HEIGHT + 72.0);
        let grip = center(rect(&tree, GRIP));
        for _ in 0..2 {
            button(&mut input, &mut state, &mut app, &tree, grip, true);
            button(&mut input, &mut state, &mut app, &tree, grip, false);
        }
        let tree = document(&state, &path, 528.0);
        assert_eq!(rect(&tree, AREA).height, MAX_AUTO_HEIGHT);
        assert_eq!(rect(&document(&state, &path, 290.0), AREA).height, 290.0);
        let toggle = center(rect(&tree, ZOOM));
        button(&mut input, &mut state, &mut app, &tree, toggle, true);
        button(&mut input, &mut state, &mut app, &tree, toggle, false);
        let tree = document(&state, &path, 528.0);
        let slot = rect(&tree, "AssetInspectorPreview::image");
        assert_eq!([slot.width, slot.height], [area.width * 2.0, area.height * 2.0]);
        let paint = me_ui::UiPainter::collect(&tree);
        let (_, clip) = paint.viewport_clips.iter().find(|(id, _)| *id == crate::project_panel::thumbnails::INSPECTOR_PREVIEW).unwrap();
        assert_eq!([clip.x, clip.y, clip.width, clip.height], [area.x, area.y, area.width, area.height]);
        let start = center(area);
        button(&mut input, &mut state, &mut app, &tree, start, true);
        button(&mut input, &mut state, &mut app, &tree, [start[0] + 10000.0, start[1] - 10000.0], false);
        let tree = document(&state, &path, 528.0);
        let slot = rect(&tree, "AssetInspectorPreview::image");
        assert_eq!([slot.x, slot.y + slot.height], [area.x, area.y + area.height]);
        button(&mut input, &mut state, &mut app, &tree, toggle, true);
        let tree = document(&state, &path, 180.0);
        assert_eq!(rect(&tree, "AssetInspectorPreview::image").width, 180.0);
        assert_eq!(state.focus_panel, FocusPanel::Project);
        assert!(!state.scene_dirty);
        assert_eq!(std::fs::read_to_string(path).unwrap(), "asset");
    }

    #[test]
    fn asset_preview_drawer_scene_actions_and_grip_fit_short_narrow_inspectors() {
        let stage = super::super::asset_preview_tests::stage();
        for name in ["Sample.mscene.ron", "Sample.mscene.bin"] {
            let path = stage.path().join(name);
            std::fs::write(&path, []).unwrap();
            let mut state = EditorState::default();
            state.selected_asset = Some(path.clone());
            for (w,h) in [(180.0, 360.0), (240.0, 420.0), (368.0, 807.0)] {
                let mut tree = UiTree::new();
                let root = super::super::build_asset_inspector(&mut tree, &state, &path, w, h);
                tree.set_root(root);
                tree.compute_layout(w, h);
                let area = rect(&tree, AREA);
                assert!(area.height <= area.width && area.height >= 128.0);
                if w > 360.0 { assert_eq!(area.height, MAX_AUTO_HEIGHT); }
                for id in ["AssetOpenSelectedBtn", "AssetRevealBtn", ZOOM, GRIP] {
                    let button = rect(&tree, id);
                    assert!(button.x >= 0.0 && button.x + button.width <= w + 0.5, "{id}: {button:?}");
                    assert!(button.y + button.height <= h + 0.5, "{id}: {button:?}");
                    let [x,y] = center(button);
                    assert_eq!(hover_name(&tree, x, y), id);
                }
            }
        }
    }

    #[test]
    fn asset_preview_drawer_ignores_previous_selection_and_releases_capture_on_blur() {
        let stage = super::super::asset_preview_tests::stage();
        let path = stage.path().join("Document.mscene.ron");
        std::fs::write(&path, []).unwrap();
        let mut state = EditorState::default();
        state.focus_panel = FocusPanel::Project;
        state.selected_asset = Some(path.clone());
        let mut app = crate::build_editor_app(true);
        let mut input = EditorInputController::default();
        let tree = document(&state, &path, 340.0);
        let grip = center(rect(&tree, GRIP));
        button(&mut input, &mut state, &mut app, &tree, grip, true);
        input.handle_window_focus_lost(&mut state, &mut app);
        assert!(state.asset_preview.capture.is_none());
        state.selected_asset = Some(stage.path().join("Other.mat.ron"));
        button(&mut input, &mut state, &mut app, &tree, grip, true);
        assert!(state.asset_preview.capture.is_none());
        button(&mut input, &mut state, &mut app, &tree, center(rect(&tree, ZOOM)), true);
        assert!(state.asset_preview.magnified.is_none());
    }
    #[test]
    fn asset_preview_drawer_texture_inspector_reuses_source_view_and_fits_after_zoom() {
        let stage = super::super::asset_preview_tests::stage();
        let assets = stage.path().join("assets");
        std::fs::create_dir(&assets).unwrap();
        let path = assets.join("Landscape.png");
        image::RgbaImage::new(40, 10).save(&path).unwrap();
        let mut state = EditorState::for_project(stage.path().into(), assets);
        state.focus_panel = FocusPanel::Project;
        state.selected_asset = Some(path.clone());
        let mut app = crate::build_editor_app(true);
        let mut input = EditorInputController::default();
        let mut tree = UiTree::new();
        let root = crate::sprite_importer::build(&mut tree, &state, &path, 500.0, 1200.0);
        tree.set_root(root);
        tree.compute_layout(500.0, 1200.0);
        let view = rect(&tree, SPRITE);
        assert!(view.width > 450.0 && rect(&tree, GRIP).y >= view.y + view.height);
        assert!(find_rect(&tree, AREA).is_none());
        let image = |s: &EditorState| crate::sprite_importer::preview_image_rect(s, &path, [40, 10], [view.width, view.height], false);
        let fit = image(&state);
        let toggle = center(rect(&tree, ZOOM));
        button(&mut input, &mut state, &mut app, &tree, toggle, true);
        button(&mut input, &mut state, &mut app, &tree, toggle, false);
        assert_eq!(image(&state)[2..], [fit[2] * 2.0, fit[3] * 2.0]);
        let alpha = center(rect(&tree, ALPHA));
        let zoomed = image(&state);
        for expected in [true, false] {
            button(&mut input, &mut state, &mut app, &tree, alpha, true);
            button(&mut input, &mut state, &mut app, &tree, alpha, false);
            assert_eq!(state.sprite_normal_preview.alpha_only, expected);
            assert_eq!(image(&state), zoomed);
        }
        button(&mut input, &mut state, &mut app, &tree, toggle, true);
        button(&mut input, &mut state, &mut app, &tree, toggle, false);
        assert_eq!(image(&state), fit);
        assert_eq!(state.focus_panel, FocusPanel::Project);
        button(&mut input, &mut state, &mut app, &tree, alpha, true);
        button(&mut input, &mut state, &mut app, &tree, alpha, false);
        assert!(state.sprite_normal_preview.alpha_only);
        crate::control_actions::inspect_asset(&mut state, path.with_file_name("Second.png"));
        assert!(!state.sprite_normal_preview.alpha_only);
        button(&mut input, &mut state, &mut app, &tree, alpha, true);
        button(&mut input, &mut state, &mut app, &tree, alpha, false);
        assert!(!state.sprite_normal_preview.alpha_only, "old preview cannot change the new selection");
    }

    #[test]
    fn texture_alpha_preview_reads_coverage_without_replacing_the_color_texture() {
        use me_gpu::{BindlessTextureTable, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget,
            OrderedQuad, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, QuadFilter, wgpu};
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
        let target = OffscreenCaptureTarget::new(&gpu, 4, 2);
        let mut textures = BindlessTextureTable::new(&gpu, 4);
        let image = [255, 0, 9, 0, 12, 23, 217, 64, 212, 8, 200, 128, 19, 175, 244, 255];
        let texture = textures.upload_rgba8(&gpu, 4, 1, &image, true);
        let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let quads = [
            OrderedQuad::sprite_alpha_preview([0., 0., 4., 1.], texture, QuadFilter::Nearest),
            OrderedQuad::sprite([0., 1., 4., 1.], [0., 0., 1., 1.], [1.; 4], texture, QuadFilter::Nearest, None),
        ];
        renderer.render(&gpu, &mut enc, &mut textures, OrderedQuadPass {
            target: &target.view, space: OrderedQuadSpace::Screen([4, 2]), quads: &quads, glyph_atlas: None,
            clear: Some(wgpu::Color::TRANSPARENT),
        });
        gpu.queue.submit(Some(enc.finish()));
        let pixels = target.readback_rgba8(&gpu).unwrap();
        for (p, expected) in pixels[..16].chunks_exact(4).zip([0, 64, 128, 255]) {
            assert!(p[..3].iter().all(|c| c.abs_diff(expected) <= 1) && p[3] == 255, "{p:?} expected gray {expected}");
        }
        assert_eq!(&pixels[16..20], &[0; 4]);
        assert!(pixels[28..32].iter().zip(&image[12..16]).all(|(a,b)| a.abs_diff(*b) <= 1), "{pixels:?}");
    }

}
