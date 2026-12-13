use super::*;
use crate::{controls::EditorInputController, inspector_anim2d::events::preview::{PLAY, RAIL},
    state::{EditorState, FocusPanel}, timeline_2d_actions::History, workspace::find_rect};
use image::{Rgba, RgbaImage};
use me_anim::anim2d::{AnimationClip2D, TrackKind2D};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
use me_ui::{UiPainter, UiRect};
use std::fs;
use winit::event::{ElementState, MouseButton};

fn panel(app: &App, state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, 176.0, 620.0);
    tree.set_root(root);
    tree.compute_layout(176.0, 620.0);
    tree
}

fn rect(tree: &UiTree, id: &str) -> UiRect {
    find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"))
}

fn point(r: UiRect, ratio: f32) -> [f32; 2] {
    [r.x + r.width * ratio, r.y + r.height * 0.5]
}

fn button(input: &mut EditorInputController, app: &mut App, state: &mut EditorState,
    tree: &UiTree, pos: [f32; 2], edge: ElementState)
{
    input.cursor_px = pos;
    input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
}

// Exercise layout, paint collection, the published GUID index and the real
// asynchronous Inspector worker. Poll through its native, non-capture path.
fn frame(renderer: &mut Renderer, tree: &UiTree, state: &EditorState) -> Option<RgbaImage> {
    renderer.set_project_root(&state.project_root);
    renderer.collect(tree, &UiPainter::collect(tree));
    renderer.anticipate(state);
    let source = renderer.paths.get(&INSPECTOR_PREVIEW).unwrap();
    let cache = &mut renderer.detail.cache;
    let start = Instant::now();
    loop {
        cache.begin(state.asset_index_revision, DETAIL_EDGE);
        assert!(cache.request_detail(source, false));
        if let Some(entry) = cache.visible(source) { return entry.pixels.clone(); }
        assert!(start.elapsed() < Duration::from_secs(10), "missing Inspector reply");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn clip_inspector_replays_scrub_play_draft_and_async_slice_invalidation() {
    use ElementState::{Pressed, Released};
    let project = crate::project_panel::tests::stage();
    let root = project.path();
    let path = root.join("assets/Run.anim2d.ron");
    let sheet = root.join("assets/moved.png");
    let red = Rgba([255, 0, 0, 255]);
    let blue = Rgba([0, 0, 255, 255]);
    RgbaImage::from_fn(16, 8, |x, _| if x < 8 { red } else { blue }).save(&sheet).unwrap();
    let mut meta = AssetMeta::for_path("assets/moved.png", ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 10;
    meta.sprite.slices = [0, 8].into_iter().map(|x| SpriteSlice {
        id: x + 1, name: format!("slice{x}"), rect_px: [x, 0, 8, 8], pivot: None, border: None,
    }).collect();
    meta.write(&sheet).unwrap();
    let guid = ron::to_string(&meta.guid).unwrap();
    let text = format!(r#"(duration_ticks:20,ticks_per_second:1,tracks:[
        (slot:2,kind:SpriteFrame(keys:[
            (tick:0,value:(sprite_guid:{guid},sprite_path:"assets/old.png",sprite_slice_id:1)),
            (tick:10,value:(sprite_guid:{guid},sprite_path:"assets/old.png",sprite_slice_id:9))])),
    ],events:[(tick:5,function:"step")])"#);
    fs::write(&path, &text).unwrap();
    let clip_meta = AssetMeta::for_path("assets/Run.anim2d.ron", ImporterKind::Animation2DClip);
    clip_meta.write(&path).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.into(), root.join("assets"));
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.clone());
    state.anim2d.cursor = 7;
    let mut renderer = Renderer::default();
    let mut input = EditorInputController::default();
    let tree = panel(&app, &state);
    let rail = rect(&tree, RAIL);
    assert!(rail.x >= 0.0 && rail.x + rail.width <= 176.0);
    assert!(rect(&tree, "ClipEventAsset_0::value").y > rail.y + rail.height);
    assert_eq!(frame(&mut renderer, &tree, &state).unwrap(), RgbaImage::from_pixel(8, 8, red));
    assert!(!renderer.detail.cache.nearest_frame());
    let page = crate::inspector_anim2d::events::preview::selected(&state, &path).unwrap().frames;
    button(&mut input, &mut app, &mut state, &tree, point(rail, 0.05), Pressed);
    let end = point(rail, 0.75);
    input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut state, &mut app);
    let moved = panel(&app, &state);
    let scrubbed = crate::inspector_anim2d::events::preview::selected(&state, &path).unwrap();
    assert!(std::sync::Arc::ptr_eq(&page, &scrubbed.frames));
    assert_eq!(frame(&mut renderer, &moved, &state).unwrap(), RgbaImage::from_pixel(8, 8, blue));
    button(&mut input, &mut app, &mut state, &moved, end, Released);
    let play = point(rect(&moved, PLAY), 0.5);
    for expected in ["Pause", "Play"] {
        for edge in [Pressed, Released] { button(&mut input, &mut app, &mut state, &moved, play, edge); }
        assert!(panel(&app, &state).iter().any(|(_, node)| node.name == "ClipPreviewPlay::lbl"
            && matches!(&node.kind, WidgetKind::Label { text, .. } if text == expected)));
    }
    assert_eq!(state.anim2d.cursor, 7);
    assert!(state.anim2d.preview.is_none() && !state.is_playing);
    let draft = AnimationClip2D::from_ron(&text.replace("SpriteFrame", "ImageFrame")
        .replace("sprite_slice_id:1", "sprite_slice_id:9")
        .replace("],events:", "(slot:2,kind:ImageOpacity(keys:[(tick:0,value:0.5)])),],events:")).unwrap().0;
    state.anim2d.documents.insert(clip_meta.guid, History::new(draft, text.clone()));
    let draft_tree = panel(&app, &state);
    assert_eq!(frame(&mut renderer, &draft_tree, &state).unwrap()[(0, 0)], Rgba([0, 0, 255, 128]));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    state.inspector_locked = true;
    renderer.collect(&draft_tree, &UiPainter::collect(&draft_tree));
    renderer.anticipate(&state);
    assert!(!renderer.paths.contains_key(&INSPECTOR_PREVIEW));
    state.inspector_locked = false;
    fs::remove_file(AssetMeta::sidecar_path(&sheet)).unwrap();
    state.refresh_assets();
    assert!(frame(&mut renderer, &panel(&app, &state), &state).is_none());
    meta.sprite.filter_mode = me_asset::SpriteFilterMode::Nearest;
    meta.write(&sheet).unwrap();
    state.refresh_assets();
    assert!(frame(&mut renderer, &panel(&app, &state), &state).is_some());
    assert!(renderer.detail.cache.nearest_frame());
    let doc = state.anim2d.documents.get_mut(&clip_meta.guid).unwrap();
    doc.edit(|clip| clip.tracks.retain(|t| matches!(t.kind, TrackKind2D::ImageOpacity { .. })));
    let motion = panel(&app, &state);
    assert!(find_rect(&motion, "ClipPreviewBox").is_none());
    let rail = rect(&motion, RAIL);
    assert!((rect(&motion, "ClipPreview::event").x + 2.5 - point(rail, 0.25)[0]).abs() < 1.0);
    assert!(rect(&motion, "ClipPreview::key").x <= rail.x + 1.0);
    state.selected_asset = None;
    button(&mut input, &mut app, &mut state, &motion, point(rail, 0.8), Pressed);
    assert_eq!(state.anim2d.cursor, 7);
}
