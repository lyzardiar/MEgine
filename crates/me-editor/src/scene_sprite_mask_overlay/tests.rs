use super::*;
use crate::{compositor::EditorCompositor, controls::EditorInputController, workspace};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteFilterMode, SpriteMode, bake_sprite_atlases};
use me_base::Quat;
use me_ecs::{LocalTransform, SceneActive};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{SpriteMaskBoundary2D, SpriteRenderer, sprite_assets::SpriteSampling};
use me_ui::{PaintOutput, UiPainter, paint::ViewportSlotRect};
use std::{fs, path::PathBuf};
use winit::event::{ElementState, MouseButton};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn scene_cursor(world: &World, state: &EditorState, view: UiRect, point: Vec3) -> [f32; 2] {
    let projection = Projection::new(world, state, view).unwrap();
    let local = projection.screen(projection.view_proj * point.extend(1.0)).unwrap().0;
    (local + Vec2::new(view.x, view.y)).to_array()
}

fn text(tree: &UiTree, id: &str, expected: &str) -> bool {
    tree.iter().any(|(_, n)| n.name == id && matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains(expected)))
}

fn overlay_covers(tree: &UiTree, point: [f32; 2]) -> bool {
    tree.iter().any(|(_, n)| n.name == "scene_view::sprite_mask_aperture" && n.computed_rect.contains(point[0], point[1]))
}

#[test]
fn sprite_mask_scene_authoring_samples_picks_and_stays_out_of_capture() {
    let root = Project(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(format!("scene-sprite-mask-{}", std::process::id())));
    fs::create_dir_all(root.0.join("assets")).unwrap();
    let source_path = "assets/mask.png";
    let source = root.0.join(source_path);
    image::RgbaImage::from_fn(6, 6, |x, y| image::Rgba([255, 255, 255, match (x, y) {
        (2..=3, 2..=3) => 0, (1, 1) => 127, (4, 1) => 128, _ => 255,
    }])).save(&source).unwrap();
    let mut meta = AssetMeta::for_path(source_path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    meta.sprite.pivot = [0.25, 0.75];
    meta.sprite.pixels_per_unit = 2.0;
    let slice_id = meta.sprite.add_slice("Aperture".into(), [1, 1, 4, 4]).unwrap();
    meta.write(&source).unwrap();
    let atlas_path = "assets/mask.spriteatlas.ron";
    let atlas_file = root.0.join(atlas_path);
    let atlas_meta = AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas);
    atlas_meta.write(&atlas_file).unwrap();
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: meta.guid, path: source_path.into(), slice_id }], ..Default::default() }.write(&atlas_file).unwrap();
    bake_sprite_atlases(&root.0, false).unwrap();

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.0.clone(), root.0.join("assets"));
    state.new_2d_scene(&mut app);
    let authored = SpriteMask2D { sprite_guid: Some(meta.guid), sprite_path: source_path.into(), sprite_slice_id: slice_id,
        alpha_cutoff: 128.0 / 255.0, range_enabled: true, lower: SpriteMaskBoundary2D { sorting_layer: "Background".into(), order_in_layer: 2 },
        upper: SpriteMaskBoundary2D { sorting_layer: "Gameplay".into(), order_in_layer: -2 }, ..Default::default() };
    let reference = authored.reference();
    let entity = app.world.spawn((authored, LocalTransform::IDENTITY)).id();
    app.tick_edit_only();
    assert!(app.world.get::<SpriteRenderer>(entity).is_none());
    assert!(matches!(state.sprite_mask_samples.feedback(&reference), SpriteMaskSamplingFeedback::Unresolved));

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut compositor = EditorCompositor::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    let view = workspace::find_rect(&tree, "scene_view").unwrap();
    let mut paint = UiPainter::collect(&tree);
    compositor.prepare_views(&mut app, &mut state, &paint);
    // The transparent hole is inside the authoring rectangle and clear of the pivot marker.
    let hole = scene_cursor(&app.world, &state, view, Vec3::new(0.5, -0.5, 0.0));
    let mut input = EditorInputController::default();
    input.cursor_px = hole;
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, Some(&mut compositor.scene_renderer));
    assert_eq!(state.selected, Some(entity));
    compositor.prepare_views(&mut app, &mut state, &paint);
    let SpriteMaskSamplingFeedback::Resolved { sampling: SpriteSampling::Atlas(atlas), generation } = state.sprite_mask_samples.feedback(&reference) else {
        panic!("expected Atlas feedback");
    };
    let (atlas, generation) = (atlas.clone(), *generation);
    let sample = state.sprite_mask_samples.sample(&reference).unwrap();
    let (origin, axes) = sample.geometry(Mat4::IDENTITY).unwrap().basis();
    assert_eq!(origin, Vec3::new(-0.5, 0.5, 0.0));
    assert_eq!(axes, [Vec3::X * 2.0, Vec3::NEG_Y * 2.0]);
    assert!(!sample.covers_uv([0.5, 0.5], [false, false], 0.0));
    let probe = |uv: Vec2| origin + axes[0] * uv.x + axes[1] * uv.y;
    let hole = scene_cursor(&app.world, &state, view, probe(Vec2::splat(0.5)));
    let left = scene_cursor(&app.world, &state, view, probe(Vec2::splat(0.125)));
    let right = scene_cursor(&app.world, &state, view, probe(Vec2::new(0.875, 0.125)));
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(text(&tree, "SpriteMaskSceneRange", "Background:2 … Gameplay:-2 (inclusive)"));
    assert!(tree.iter().any(|(_, n)| n.name == STROKE));
    assert!(!overlay_covers(&tree, hole) && !overlay_covers(&tree, left) && overlay_covers(&tree, right));

    app.world.get_mut::<SpriteMask2D>(entity).unwrap().flip_x = true;
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(overlay_covers(&tree, left) && !overlay_covers(&tree, right));
    let reflected = LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(-1.0, 1.0, 1.0));
    *app.world.get_mut::<LocalTransform>(entity).unwrap() = reflected;
    app.tick_edit_only();
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    let mirror = |p: Vec3| scene_cursor(&app.world, &state, view, Vec3::new(-p.x, p.y, p.z));
    let [mirrored_left, mirrored_right, mirrored_hole] = [Vec2::splat(0.125), Vec2::new(0.875, 0.125), Vec2::splat(0.5)].map(|uv| mirror(probe(uv)));
    assert!(overlay_covers(&tree, mirrored_left));
    assert!(!overlay_covers(&tree, mirrored_right));

    let formal = workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut app, &state, 1280.0, 720.0);
    assert!(!formal.iter().any(|(_, n)| n.name.starts_with("scene_view::sprite_mask_")));
    let game = UiRect { width: 96.0, height: 96.0, ..Default::default() };
    let replay = |compositor: &mut EditorCompositor, app: &mut App, state: &mut EditorState| {
        let mut frozen = compositor.freeze_game_capture(app, state, game).unwrap();
        let step = frozen.last_step() as usize;
        frozen.replay(&gpu, &mut compositor.scene_renderer, None, step, Default::default()).unwrap();
        frozen.preview().read_rgba8(&gpu).unwrap()
    };
    let selected_image = compositor.capture_game(&mut app, &mut state, game).unwrap();
    let selected_replay = replay(&mut compositor, &mut app, &mut state);
    state.select_entity(None, &app);
    assert!(selected_image == compositor.capture_game(&mut app, &mut state, game).unwrap());
    assert!(selected_replay == replay(&mut compositor, &mut app, &mut state));
    state.select_entity(Some(entity), &app);
    use crate::tool_state::frame_debugger_actions::{Status, Target};
    state.tools.frame_dbg.target = Target::Scene;
    state.tools.frame_dbg.status = Status::Frozen;
    let frozen = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(!frozen.iter().any(|(_, n)| n.name.starts_with("scene_view::sprite_mask_")));
    state.tools.frame_dbg.status = Status::Disabled;

    let index = SpriteAssetIndex::scan(&root.0).unwrap();
    let catalog = SpriteAtlasCatalog::open(&root.0, &index).unwrap();
    let page = catalog.page_path(catalog.manifest(atlas.guid).unwrap(), atlas.page).unwrap();
    fs::remove_file(page).unwrap();
    paint = PaintOutput { viewports: vec![ViewportSlotRect { view_id: 0, rect: view }], ..Default::default() };
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert!(matches!(state.sprite_mask_samples.feedback(&reference), SpriteMaskSamplingFeedback::Resolved { sampling: SpriteSampling::SourceFallback { .. }, generation: next } if *next > generation));
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(overlay_covers(&tree, mirrored_left));
    assert!(!overlay_covers(&tree, mirrored_hole));

    app.world.get_mut::<SpriteMask2D>(entity).unwrap().lower.sorting_layer = "Unknown".into();
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(text(&tree, "SpriteMaskSceneTitle", "Invalid sorting range"));
    assert!(!tree.iter().any(|(_, n)| n.name == "scene_view::sprite_mask_aperture"));
    app.world.get_mut::<SpriteMask2D>(entity).unwrap().range_enabled = false;
    app.world.get_mut::<LocalTransform>(entity).unwrap().scale[0] = 0.0;
    app.tick_edit_only();
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(text(&tree, "SpriteMaskSceneTitle", "Invalid transform"));
    *app.world.get_mut::<LocalTransform>(entity).unwrap() = reflected;
    let parent = app.world.spawn((SceneActive(false), LocalTransform::IDENTITY)).id();
    app.world.entity_mut(entity).insert(ParentEntity(parent));
    app.tick_edit_only();
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(text(&tree, "SpriteMaskSceneTitle", "Inactive in hierarchy"));
    assert!(!tree.iter().any(|(_, n)| n.name == "scene_view::sprite_mask_aperture"));
    app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;

    meta.sprite.slices.clear();
    meta.write(&source).unwrap();
    app.tick_edit_only();
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert!(matches!(state.sprite_mask_samples.feedback(&reference), SpriteMaskSamplingFeedback::Missing(reason) if reason.contains("missing slice")));
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(text(&tree, "SpriteMaskSceneTitle", "Missing Sprite slice"));
    state.select_entity(None, &app);
    state.hidden_entities.insert(entity.to_bits());
    tree = workspace::build_live_editor_ui_tree(&mut app, &state, 1280.0, 720.0);
    assert!(tree.iter().any(|(_, n)| n.name == "scene_view::sprite_mask_marker"));
    input.cursor_px = scene_cursor(&app.world, &state, view, Vec3::ZERO);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, Some(&mut compositor.scene_renderer));
    assert_eq!(state.selected, Some(entity));
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, Some(&mut compositor.scene_renderer));
    assert!(state.hidden_entities.contains(&entity.to_bits()));
    state.select_entity(None, &app);
    state.pick_entity(&mut app, Some(entity), crate::state::FocusPanel::Scene, false, false);
    assert_eq!(state.selected, None, "ordinary hidden geometry remains unpickable");
    let marker = pick(&mut app, &state, input.cursor_px, view, None).unwrap();
    assert!(marker.marker);
    assert!(pick(&mut app, &state, [input.cursor_px[0] + MARKER + 2.0, input.cursor_px[1]], view, None).is_none());
    state.locked_entities.insert(entity.to_bits());
    assert!(pick(&mut app, &state, input.cursor_px, view, None).is_none());
    state.pick_mask_marker(&mut app, &marker, false, false);
    assert_eq!(state.selected, None, "a lock supersedes the recovery cross");
    state.locked_entities.remove(&entity.to_bits());
    state.show_gizmos = false;
    assert!(pick(&mut app, &state, input.cursor_px, view, None).is_none());
    state.pick_mask_marker(&mut app, &marker, false, false);
    assert_eq!(state.selected, None, "a hidden cross cannot intercept a press");
}
