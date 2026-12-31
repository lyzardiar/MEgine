use super::*;
use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use crate::state::FocusPanel;
use me_asset::SpriteKey;
use me_base::{AssetGuid, Quat, Vec3};
use me_ecs::bevy_ecs::{self, prelude::{On, ResMut, Resource}};
use me_ecs::tilemap::Grid2D;
use me_ecs::LocalTransform;
use me_gpu::QuadFilter;
use me_render::sprite_assets::SpriteSampling;
use me_render::tile_assets::TileGpuBinding;
use me_scene::transaction::TileCellsChanged;
use me_scene::{SceneActive, SceneName, TransactionLog};
use me_ui::{UiStyle, WidgetKind};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState};

#[derive(Default, Resource)]
struct Notifications(Vec<(usize, usize)>);

struct Editor {
    input: EditorInputController,
    state: EditorState,
    app: App,
    grid: Entity,
    layer: Entity,
    view: UiTree,
    rect: UiRect,
}

fn tile(id: u8) -> TileRef {
    TileRef { tile_guid: AssetGuid([id; 16]), tile_path: format!("assets/Tiles/{id}.tile.ron") }
}

fn loaded(tile: &TileRef) -> TileAssetState {
    TileAssetState::Ready(Arc::new(ReadyTile {
        source_size_px: [4, 8], tile_path: tile.tile_path.clone(), sprite: SpriteKey { guid: tile.tile_guid, slice_id: 7 },
        texture: me_render::SpriteTexture {
            texture: 1, texture_size: [8, 8], rect_px: [2, 0, 4, 8], pixels_per_unit: 1.0,
            pivot: [0.5; 2], border: [0.0; 4], filter: QuadFilter::Nearest,
        },
        tint: [1.0; 4], sampling: SpriteSampling::Source { path: "Sprite.png".into() }, normal: None,
        gpu: TileGpuBinding { slot: 1, binding_page: 0, generation: 1 },
    }))
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        app.world.insert_resource(TransactionLog::default());
        app.world.insert_resource(Notifications::default());
        app.world.add_observer(|event: On<TileCellsChanged>, mut notifications: ResMut<Notifications>| {
            notifications.0.push((event.changes.cells.len(), event.changes.chunks.len()));
        });
        app.world.insert_resource(crate::game_input::GameViewportMetrics { dpi_scale: 1.5, texture_limit: 4096 });
        let grid = app.world.spawn((Grid2D::default(), LocalTransform::default(), WorldTransform::default(), SceneName("Fixture Grid".into()))).id();
        let layer = app.world.spawn((Tilemap::default(), LocalTransform::default(), ParentEntity(grid), SceneName("Base Layer".into()))).id();
        app.tick_edit_only();
        let mut state = EditorState::default();
        state.scene_is_2d = true;
        state.cam_target = Vec3::ZERO;
        state.cam_distance = 20.0;
        state.tile_brush.set_target(Some(layer));
        state.tile_brush.set_tile(Some(tile(1)));
        state.tile_brush.set_asset_state(Some(&loaded(&tile(1))));
        assert!(activate(&mut state, &app, Mode::Paint));
        let (view, rect) = Self::layout(&mut app, &state, 1200.0);
        Self { input: EditorInputController::default(), state, app, grid, layer, view, rect }
    }

    fn isometric() -> Self {
        let mut editor = Self::new();
        *editor.app.world.get_mut::<Grid2D>(editor.grid).unwrap() = Grid2D { layout: GridLayout2D::Isometric, cell_size: [2.0, 1.0] };
        editor.app.tick_edit_only();
        editor
    }

    fn click(&mut self, name: &str) {
        let rect = crate::controls_ctx::find_named_rect(&self.view, name).unwrap();
        self.move_to([rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]);
        self.mouse(MouseButton::Left, true);
        self.mouse(MouseButton::Left, false);
    }

    fn layout(app: &mut App, state: &EditorState, width: f32) -> (UiTree, UiRect) {
        let mut view = UiTree::new();
        let root = crate::viewport_tabs::build_scene_pane(&mut view, app, state, width, 500.0);
        view.set_root(root);
        view.compute_layout(width, 500.0);
        let rect = crate::controls_ctx::find_named_rect(&view, "scene_view").unwrap();
        (view, rect)
    }

    fn project(&self, world: Vec3) -> [f32; 2] {
        let camera = self.state.build_scene_camera(self.rect.width.round().max(64.0) / self.rect.height.round().max(64.0));
        let clip = camera.proj * camera.view * world.extend(1.0);
        [self.rect.x + self.rect.width * (1.0 + clip.x / clip.w) * 0.5, self.rect.y + self.rect.height * (1.0 - clip.y / clip.w) * 0.5]
    }

    fn point(&self, x: i32, y: i32) -> [f32; 2] {
        let geometry = self.state.tile_brush.target_for(&self.app, &self.state).unwrap().grid;
        self.project(geometry.cell_world_center(CellCoord::new(x, y)).unwrap())
    }

    fn move_to(&mut self, [x, y]: [f32; 2]) {
        self.input.handle_cursor_moved(x, y, Some(&self.view), &mut self.state, &mut self.app);
    }

    fn mouse(&mut self, button: MouseButton, pressed: bool) {
        self.input.handle_mouse_button(button, if pressed { ElementState::Pressed } else { ElementState::Released }, &self.view, &mut self.state, &mut self.app, None);
    }

    fn start(&mut self, x: i32, y: i32) {
        self.move_to(self.point(x, y));
        self.mouse(MouseButton::Left, true);
    }

    fn key(&mut self, code: KeyCode, mods: ModifiersState, pressed: bool, repeat: bool) {
        self.input.modifiers = mods;
        self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat, text: None }, &mut self.state, &mut self.app, None);
    }

    fn map(&self) -> &Tilemap { self.app.world.get::<Tilemap>(self.layer).unwrap() }
    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn dimensions(&self) -> (usize, usize) { (self.map().occupied_count(), self.map().chunks().len()) }
    fn put(&mut self, x: i32, y: i32, value: Option<TileRef>) {
        self.app.world.get_mut::<Tilemap>(self.layer).unwrap().set_tile(CellCoord::new(x, y), value).unwrap();
    }

    fn status(&self) -> String { self.state.tile_brush.status(&self.app, &self.state).unwrap_or_default() }

    fn confirm_empty(&self) {
        assert_eq!(self.state.tile_brush.preview_counts(), None);
        assert_eq!(self.dimensions(), (0, 0));
        assert_eq!(self.history(), 0);
        assert!(!self.state.scene_dirty);
    }
}

#[test]
fn bucket_uses_the_pressed_component_and_undoes_across_chunks() {
    let mut editor = Editor::new();
    crate::tile_palette::select_from_hierarchy(&mut editor.state, &editor.app.world, Some(editor.layer));
    editor.click("SceneTileBrush_Bucket");
    assert_eq!(editor.state.tile_brush.mode(), Some(Mode::Bucket));
    for (x, y) in [(-1, 0), (0, 0), (1, 0), (2, 1)] { editor.put(x, y, Some(tile(2))); }
    editor.put(0, 1, Some(tile(3)));
    editor.start(-1, 0);
    editor.move_to(editor.point(2, 1));
    assert_eq!(editor.state.tile_brush.preview_counts(), Some((3, 2)));
    assert_eq!(editor.map().tile_at(CellCoord::new(0, 0)), Some(&tile(2)));
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.app.world.resource::<Notifications>().0, [(3, 2)]);
    assert_eq!(editor.map().tile_at(CellCoord::new(0, 1)), Some(&tile(3)));
    assert_eq!(editor.map().tile_at(CellCoord::new(2, 1)), Some(&tile(2)));
    editor.start(0, 0);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.history(), 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Bucket Fill Tiles"));
    for x in -1..=1 { assert_eq!(editor.map().tile_at(CellCoord::new(x, 0)), Some(&tile(2))); }
    editor.state.redo(&mut editor.app);
    for x in -1..=1 { assert_eq!(editor.map().tile_at(CellCoord::new(x, 0)), Some(&tile(1))); }
}

#[test]
fn bucket_respects_face_neighbors_empty_enclosures_and_boundary_changes() {
    for layout in [GridLayout2D::Rectangular, GridLayout2D::Isometric, GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop] {
        let mut editor = Editor::new();
        *editor.app.world.get_mut::<Grid2D>(editor.grid).unwrap() = Grid2D { layout, cell_size: layout.preset_cell_size() };
        editor.app.tick_edit_only();
        let center = CellCoord::new(-1, -1);
        let border = layout.face_neighbors(center).next().unwrap();
        for cell in layout.face_neighbors(center) { editor.put(cell.x, cell.y, Some(tile(2))); }
        assert!(activate(&mut editor.state, &editor.app, Mode::Bucket));
        editor.start(-1, -1);
        assert_eq!(editor.state.tile_brush.preview_counts(), Some((1, 1)));
        editor.put(border.x, border.y, None);
        editor.mouse(MouseButton::Left, false);
        assert!(editor.status().contains("Layer changed"));
        assert_eq!(editor.history(), 0);
        editor.put(border.x, border.y, Some(tile(2)));
        editor.start(-1, -1);
        editor.mouse(MouseButton::Left, false);
        assert_eq!(editor.map().tile_at(center), Some(&tile(1)));
        assert_eq!(editor.history(), 1);
    }
}

#[test]
fn bucket_rejects_open_space_and_overflow_without_partial_writes() {
    let mut editor = Editor::new();
    assert!(activate(&mut editor.state, &editor.app, Mode::Bucket));
    editor.start(0, 0);
    editor.mouse(MouseButton::Left, false);
    editor.confirm_empty();
    editor.put(1, 0, Some(tile(2)));
    editor.start(0, 0);
    assert!(editor.status().contains("exceeds 16384"));
    assert_eq!(editor.state.tile_brush.stroke.as_ref().unwrap().changes().count(), 0);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.map().occupied_count(), 1);
    assert_eq!(editor.history(), 0);
    for x in 0..=MAX_FILL_CELLS as i32 { editor.put(x, 0, Some(tile(2))); }
    editor.start(0, 0);
    editor.mouse(MouseButton::Left, false);
    assert!(editor.status().contains("exceeds 16384"));
    assert_eq!(editor.map().tile_at(CellCoord::new(0, 0)), Some(&tile(2)));
    assert!(!editor.state.scene_dirty);
    assert_eq!(editor.history(), 0);
}

#[test]
fn copy_bounds_can_shrink_and_escape_without_creating_an_edit() {
    let mut editor = Editor::new();
    assert!(activate(&mut editor.state, &editor.app, Mode::Copy));
    editor.start(0, 0);
    let stroke = editor.state.tile_brush.stroke.as_mut().unwrap();
    let map = editor.app.world.get::<Tilemap>(editor.layer).unwrap();
    stroke.extend(Some(CellCoord::new(32, 31)), map);
    assert!(stroke.status().contains("exceeds 1024"));
    stroke.extend(Some(CellCoord::new(-31, -31)), map);
    assert!(stroke.error.is_none());
    assert_eq!(stroke.cells.len(), MAX_STAMP_CELLS);
    editor.key(KeyCode::Escape, ModifiersState::empty(), true, false);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.state.tile_brush.stamp_size(), 0);
    editor.confirm_empty();
}

#[test]
fn paint_release_undo_redo_is_one_operation_across_four_chunks() {
    let mut editor = Editor::new();
    editor.start(-17, -1);
    editor.move_to(editor.point(16, -1));
    editor.move_to(editor.point(-17, -1));
    editor.move_to(editor.point(16, -1));
    assert_eq!(editor.state.tile_brush.preview_counts(), Some((34, 4)));
    assert_eq!(editor.dimensions(), (0, 0));
    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.dimensions(), (34, 4));
    assert_eq!(editor.history(), 1);
    assert_eq!(editor.status(), "Painted 34 cells · 4 chunks");
    assert_eq!(editor.app.world.resource::<Notifications>().0, [(34, 4)]);
    let revisions = [-2, -1, 0, 1].map(|x| editor.map().chunk([x, -1]).unwrap().revision());
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Paint Tiles"));
    assert_eq!(editor.dimensions(), (0, 0));
    assert_eq!(editor.history(), 0);
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Paint Tiles"));
    assert_eq!(editor.dimensions(), (34, 4));
    assert_eq!(editor.history(), 1);
    assert_eq!(editor.app.world.resource::<Notifications>().0, [(34, 4); 3]);
    for (index, x) in (-2..=1).enumerate() {
        assert!(editor.map().chunk([x, -1]).unwrap().revision() > revisions[index]);
    }

    assert!(activate(&mut editor.state, &editor.app, Mode::Erase));
    editor.start(16, -1);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.dimensions(), (33, 3));
    assert_eq!(editor.history(), 2);
    editor.state.scene_dirty = false;
    editor.start(16, -1);
    editor.mouse(MouseButton::Left, false);
    assert!(editor.status().contains("Empty cell"));
    assert_eq!(editor.history(), 2);
    assert!(!editor.state.scene_dirty);
}

#[test]
fn isometric_stroke_crosses_four_chunks_and_pick_uses_the_ground() {
    let mut editor = Editor::isometric();
    editor.start(-17, -1);
    editor.move_to(editor.point(16, -1));
    assert_eq!(editor.state.tile_brush.preview_counts(), Some((34, 4)));
    editor.key(KeyCode::Escape, ModifiersState::empty(), true, false);
    editor.mouse(MouseButton::Left, false);
    editor.confirm_empty();

    editor.start(-17, -1);
    editor.move_to(editor.point(16, -1));
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.dimensions(), (34, 4));
    for (x, expected) in [(-2, 1), (-1, 16), (0, 16), (1, 1)] {
        assert_eq!(editor.map().chunk([x, -1]).unwrap().cells().count(), expected);
    }
    assert_eq!(editor.history(), 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Paint Tiles"));
    assert_eq!(editor.dimensions(), (0, 0));
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Paint Tiles"));
    assert_eq!(editor.dimensions(), (34, 4));
    assert!(activate(&mut editor.state, &editor.app, Mode::Erase));
    editor.start(16, -1);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.dimensions(), (33, 3));
    editor.state.scene_dirty = false;
    editor.start(16, -1);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.history(), 2);
    assert!(!editor.state.scene_dirty);

    editor.put(0, 0, Some(tile(2)));
    editor.put(1, 1, Some(tile(3)));
    assert!(activate(&mut editor.state, &editor.app, Mode::Pick));
    let grid = editor.state.tile_brush.target_for(&editor.app, &editor.state).unwrap().grid;
    let TileAssetState::Ready(tall) = loaded(&tile(2)) else { unreachable!() };
    let [bottom, _, top, _] = me_render::tilemap::tile_visual_corners(grid, CellCoord::new(0, 0), Some(&tall)).unwrap();
    let rear_center = grid.cell_world_center(CellCoord::new(1, 1)).unwrap();
    assert!(bottom.x < rear_center.x && rear_center.x < top.x && bottom.y < rear_center.y && rear_center.y < top.y);
    assert_eq!(bottom.y, grid.cell_world_corners(CellCoord::new(0, 0)).unwrap()[0].y);
    editor.start(1, 1);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.state.tile_brush.tile(), Some(&tile(3)));
}

#[test]
fn box_fill_via_compact_toolbar_previews_shrinks_cancels_and_undoes() {
    let mut editor = Editor::isometric();
    crate::tile_palette::open(&mut editor.state);
    crate::tile_palette::select_from_hierarchy(&mut editor.state, &editor.app.world, Some(editor.layer));
    (editor.view, editor.rect) = Editor::layout(&mut editor.app, &editor.state, 300.0);
    editor.click("SceneTileBrushMenu");
    (editor.view, editor.rect) = Editor::layout(&mut editor.app, &editor.state, 300.0);
    editor.click("SceneTileBrush_Box Fill");
    assert_eq!(editor.state.tile_brush.mode(), Some(Mode::BoxFill));
    (editor.view, editor.rect) = Editor::layout(&mut editor.app, &editor.state, 300.0);

    editor.start(1, 1);
    editor.move_to(editor.point(-2, -2));
    assert_eq!(editor.state.tile_brush.preview_counts(), Some((16, 4)));
    editor.state.show_grid = false;
    let mut scene = crate::build_viewport_scene(&editor.app, &editor.state, true, editor.rect.width / editor.rect.height);
    let mut outlines = Vec::new();
    overlay::append(&editor.app, &editor.state, editor.rect, [300, 400], &mut scene, &TileAssets::default(), |_| None, &mut outlines);
    assert_eq!(outlines.len(), 16 * 4);
    assert_eq!(editor.dimensions(), (0, 0));
    editor.key(KeyCode::Escape, ModifiersState::empty(), true, false);
    editor.mouse(MouseButton::Left, false);
    editor.confirm_empty();

    editor.start(1, 1);
    editor.move_to(editor.point(-2, -2));
    editor.move_to(editor.point(-1, -1));
    assert_eq!(editor.state.tile_brush.preview_counts(), Some((9, 4)));
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.dimensions(), (9, 4));
    assert_eq!(editor.history(), 1);
    for y in -1..=1 {
        for x in -1..=1 {
            assert_eq!(editor.map().tile_at(CellCoord::new(x, y)), Some(&tile(1)));
        }
    }
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Box Fill Tiles"));
    assert_eq!(editor.dimensions(), (0, 0));
}

#[test]
fn isometric_grid_toggle_and_lod_keep_pick_outline() {
    let mut editor = Editor::isometric();
    assert!(activate(&mut editor.state, &editor.app, Mode::Pick));
    editor.move_to(editor.point(0, 0));
    let primitive_count = |editor: &Editor| {
        let mut scene = crate::build_viewport_scene(&editor.app, &editor.state, true, editor.rect.width / editor.rect.height);
        let mut primitives = Vec::new();
        overlay::append(&editor.app, &editor.state, editor.rect, [1200, 400], &mut scene, &TileAssets::default(), |_| None, &mut primitives);
        primitives.len()
    };
    editor.state.cam_distance = 45.0;
    let chunks_and_hover = primitive_count(&editor);
    assert!(chunks_and_hover > 4);
    editor.app.world.resource_mut::<crate::game_input::GameViewportMetrics>().dpi_scale = 0.75;
    // The same projected lines now clear the 8 px threshold in logical pixels.
    assert!(primitive_count(&editor) > chunks_and_hover);
    editor.click("ToggleGridBtn");
    assert!(!editor.state.show_grid);
    editor.move_to(editor.point(0, 0));
    assert_eq!(primitive_count(&editor), 4);
}

#[test]
fn isometric_preview_is_occluded_by_front_tile_and_renders_on_empty_layer() {
    let mut editor = Editor::isometric();
    editor.put(0, 0, Some(tile(2)));
    editor.app.tick_edit_only();
    editor.state.cam_target = Vec3::new(0.75, 0.75, 0.0);
    let mut scene = crate::build_viewport_scene(&editor.app, &editor.state, true, 1.0);
    let grid = editor.state.tile_brush.target_for(&editor.app, &editor.state).unwrap().grid;
    let rear = CellCoord::new(1, 0);
    let front = CellCoord::new(0, 0);
    let [bl, br, _, tl] = me_render::tilemap::tile_visual_corners(grid, rear, None).unwrap();
    let ghost = me_gpu::OrderedQuad::world_solid(bl.to_array(), [(br - bl).to_array(), (tl - bl).to_array()], [0.0, 1.0, 0.0, 1.0]);
    scene.tilemaps.set_isometric_preview(editor.layer, vec![(rear, ghost)]);
    let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()).expect("offscreen adapter");
    let mut renderer = me_render::SceneRenderer::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let center = |rgba: &[u8]| -> [u8; 4] { rgba[(32 * 64 + 32) * 4..][..4].try_into().unwrap() };
    let (rgba, _) = renderer.render_headless_capture(&scene, 64, 64).unwrap();
    assert_eq!(center(&rgba), [255, 0, 255, 255]);
    scene.tilemaps.mask_preview_cells(editor.layer, [front]);
    let (rgba, _) = renderer.render_headless_capture(&scene, 64, 64).unwrap();
    assert_eq!(center(&rgba), [0, 255, 0, 255]);
    editor.put(0, 0, None);
    editor.app.tick_edit_only();
    let mut scene = crate::build_viewport_scene(&editor.app, &editor.state, true, 1.0);
    scene.tilemaps.set_isometric_preview(editor.layer, vec![(rear, ghost)]);
    let (rgba, _) = renderer.render_headless_capture(&scene, 64, 64).unwrap();
    assert_eq!(center(&rgba), [0, 255, 0, 255]);
}

#[test]
fn rule_tile_variant_brush_erases_and_restores_negative_seam_in_one_undo() {
    use me_asset::{AssetMeta, ImporterKind, NeighborCondition, RuleTileAsset, RuleTileBaseRef, RuleTileVariantAsset, TileCollision, TilingRule};
    use me_physics::{ComputedTileColliderChunks2D, TilemapCollider2D};
    use me_scene::tilemap_physics::{set_tilemap_physics_project, sync_edit_tilemap_physics};
    use std::{fs, path::PathBuf};
    struct Project(PathBuf);
    impl Drop for Project { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let project = Project(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/tile-brush-tests/{}-{nonce}", std::process::id())));
    fs::create_dir_all(project.0.join("assets")).unwrap();
    let sprite = "assets/Source.png";
    let meta = AssetMeta::for_path(sprite, ImporterKind::Sprite);
    image::RgbaImage::from_pixel(2, 2, image::Rgba([255; 4])).save(project.0.join(sprite)).unwrap();
    meta.write(&project.0.join(sprite)).unwrap();
    let mut base = RuleTileAsset::new(SpriteKey { guid: meta.guid, slice_id: 0 }, sprite);
    let mut rule = TilingRule { id: 10, collision_override: Some(TileCollision::SolidCell), ..TilingRule::new(10) };
    rule.neighbors[4] = NeighborCondition::This;
    base.rules.push(rule);
    base.next_rule_id = 11;
    let base = base.create(&project.0, "assets/Base.ruletile.ron").unwrap();
    let variant = RuleTileVariantAsset::new(RuleTileBaseRef { guid: base.meta.guid, path: base.relative.clone() })
        .create(&project.0, "assets/Purple.ruletilevariant.ron").unwrap();
    let variant = TileRef { tile_guid: variant.meta.guid, tile_path: variant.relative };
    let base_tile = TileRef { tile_guid: base.meta.guid, tile_path: base.relative };
    let mut editor = Editor::new();
    editor.app.world.entity_mut(editor.layer).insert(TilemapCollider2D::default());
    set_tilemap_physics_project(&mut editor.app.world, &project.0, 0);
    let seam = CellCoord::new(-1, -1);
    let east = CellCoord::new(0, -1);
    let far = CellCoord::new(32, 0);
    let placed = |app: &App, layer| app.world.get::<ComputedTileColliderChunks2D>(layer).is_some_and(|colliders| colliders.chunks.contains_key(&[-1, -1]));
    editor.put(seam.x, seam.y, Some(base_tile.clone()));
    editor.put(far.x + 1, far.y, Some(base_tile.clone()));
    editor.put(far.x, far.y, Some(base_tile));
    let far_chunk = far.split().unwrap().0;
    let far_revision = editor.map().chunk(far_chunk).unwrap().revision();
    let far_collision_revision = |app: &App, layer| app.world.get::<ComputedTileColliderChunks2D>(layer).unwrap().chunks[&far_chunk].revision;
    sync_edit_tilemap_physics(&mut editor.app.world);
    let far_collision = far_collision_revision(&editor.app, editor.layer);
    editor.state.tile_brush.set_tile(Some(variant.clone()));
    editor.state.tile_brush.set_rule_state(Some(0));
    editor.start(east.x, east.y);
    editor.mouse(MouseButton::Left, false);
    sync_edit_tilemap_physics(&mut editor.app.world);
    assert_eq!(editor.map().tile_at(east), Some(&variant));
    assert!(placed(&editor.app, editor.layer));
    assert_eq!(editor.history(), 1);

    assert!(activate(&mut editor.state, &editor.app, Mode::Erase));
    editor.start(east.x, east.y);
    editor.mouse(MouseButton::Left, false);
    sync_edit_tilemap_physics(&mut editor.app.world);
    assert!(editor.map().tile_at(east).is_none());
    assert!(!placed(&editor.app, editor.layer));
    assert_eq!(editor.history(), 2);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Erase Tiles"));
    sync_edit_tilemap_physics(&mut editor.app.world);
    assert_eq!(editor.map().tile_at(east), Some(&variant));
    assert!(placed(&editor.app, editor.layer));
    assert_eq!(editor.map().chunk(far_chunk).unwrap().revision(), far_revision);
    assert_eq!(far_collision_revision(&editor.app, editor.layer), far_collision);
    assert_eq!(editor.history(), 1);
}

#[test]
fn leaving_breaks_interpolation_and_release_outside_keeps_capture() {
    let mut editor = Editor::new();
    editor.start(-3, 2);
    editor.move_to(editor.point(-2, 2));
    editor.input.handle_window_cursor_left(&mut editor.state, &mut editor.app);
    assert_eq!(editor.state.tile_brush.hover_cell(), None);
    editor.move_to(editor.point(2, 2));
    editor.move_to(editor.point(3, 2));
    editor.move_to([0.0, 0.0]);
    assert_eq!(editor.state.tile_brush.preview_counts(), Some((4, 2)));
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.history(), 1);
    for x in -3..=3 {
        assert_eq!(editor.map().tile_at(CellCoord::new(x, 2)).is_some(), [-3, -2, 2, 3].contains(&x));
    }
}

#[test]
fn strokes_cancel_on_focus_mode_scene_layer_transform_or_reference_changes() {
    for change in 0..7 {
        let mut editor = Editor::new();
        editor.start(-3, -1);
        editor.move_to(editor.point(3, -1));
        assert!(editor.state.tile_brush.captured());
        match change {
            0 => editor.key(KeyCode::Escape, ModifiersState::empty(), true, false),
            1 => editor.input.handle_window_focus_lost(&mut editor.state, &mut editor.app),
            2 => { editor.state.enter_play_mode(&mut editor.app); editor.state.exit_play_mode(&mut editor.app); }
            3 => editor.state.tile_brush.replace_scene(),
            4 => { editor.app.world.entity_mut(editor.grid).insert(SceneActive(false)); }
            5 => { editor.app.world.get_mut::<LocalTransform>(editor.grid).unwrap().translation[0] = 1.0; editor.app.tick_edit_only(); }
            6 => editor.state.tile_brush.set_asset_state(None),
            _ => unreachable!(),
        }
        editor.mouse(MouseButton::Left, false);
        if change == 2 { assert!(editor.state.tile_brush.mode().is_none()); }
        else { editor.confirm_empty(); }
        assert!(editor.status().contains("Stroke canceled"));
    }
}

#[test]
fn conflict_rejects_whole_patch_and_ctrl_z_cancels_before_history() {
    let mut editor = Editor::new();
    editor.start(-2, -1);
    editor.move_to(editor.point(2, -1));
    editor.put(1, -1, Some(tile(2)));
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.dimensions(), (1, 1));
    assert_eq!(editor.map().tile_at(CellCoord::new(1, -1)), Some(&tile(2)));
    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
    assert_eq!(editor.status(), "Layer changed · paint again");

    editor.start(1, -1);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.map().tile_at(CellCoord::new(1, -1)), Some(&tile(1)));
    editor.start(2, -1);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL, true, false);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL, true, true);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.history(), 1);
    assert_eq!(editor.state.tile_brush.preview_counts(), None);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL, false, false);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL, true, false);
    assert_eq!(editor.map().tile_at(CellCoord::new(1, -1)), Some(&tile(2)));
    assert_eq!(editor.history(), 0);
}

#[test]
fn pick_reads_only_target_and_empty_clears_selection() {
    let mut editor = Editor::new();
    editor.put(2, 0, Some(tile(2)));
    let mut front = Tilemap::default();
    front.order_in_layer = 20;
    front.set_tile(CellCoord::new(2, 0), Some(tile(3))).unwrap();
    let front = editor.app.world.spawn((front, ParentEntity(editor.grid), LocalTransform::default())).id();
    assert!(activate(&mut editor.state, &editor.app, Mode::Pick));
    editor.start(2, 0);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.state.tile_brush.tile(), Some(&tile(2)));
    editor.state.tile_brush.set_target(Some(front));
    editor.start(2, 0);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.state.tile_brush.tile(), Some(&tile(3)));
    editor.start(3, 0);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.state.tile_brush.tile(), None);
    assert_eq!(editor.state.tile_brush.mode(), Some(Mode::Pick));
    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
}

#[test]
fn isometric_box_fill_and_pick_use_ground_cells() {
    let mut editor = Editor::new();
    *editor.app.world.get_mut::<Grid2D>(editor.grid).unwrap() = Grid2D { layout: GridLayout2D::Isometric, cell_size: [1.0, 0.5] };
    assert!(activate(&mut editor.state, &editor.app, Mode::BoxFill));
    editor.start(-1, -1);
    editor.move_to(editor.point(2, 2));
    assert_eq!(editor.state.tile_brush.preview_counts(), Some((16, 4)));
    editor.move_to(editor.point(1, 0));
    assert_eq!(editor.state.tile_brush.preview_counts(), Some((6, 4)));
    assert_eq!(editor.map().occupied_count(), 0);
    editor.mouse(MouseButton::Left, false);
    assert_eq!((editor.map().occupied_count(), editor.history()), (6, 1));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Box Fill Tiles"));
    assert_eq!(editor.map().occupied_count(), 0);
    editor.put(1, 1, Some(tile(1)));
    editor.put(1, 2, Some(tile(2)));
    assert!(activate(&mut editor.state, &editor.app, Mode::Pick));
    let geometry = editor.state.tile_brush.target_for(&editor.app, &editor.state).unwrap().grid;
    let rear = CellCoord::new(1, 2);
    let point = geometry.cell_world_center(rear).unwrap() + Vec3::new(0.1, -0.05, 0.0);
    let TileAssetState::Ready(sample) = loaded(&tile(1)) else { unreachable!() };
    let quad = me_render::tilemap::tile_visual_corners(geometry, CellCoord::new(1, 1), Some(&sample)).unwrap();
    assert!(point.x > quad[0].x && point.x < quad[2].x && point.y > quad[0].y && point.y < quad[2].y);
    editor.move_to(editor.project(point));
    editor.mouse(MouseButton::Left, true);
    editor.mouse(MouseButton::Left, false);
    assert_eq!(editor.state.tile_brush.tile(), Some(&tile(2)));
    assert_eq!(editor.state.tile_brush.mode(), Some(Mode::Pick));
    assert_eq!(editor.history(), 0);
    editor.app.world.get_mut::<Grid2D>(editor.grid).unwrap().cell_size[1] = 0.0;
    assert!(!activate(&mut editor.state, &editor.app, Mode::BoxFill));
    validate(&mut editor.state, &editor.app);
    assert!(editor.state.tile_brush.mode().is_none());
}

#[test]
fn editor_ray_uses_dpi_transformed_grid_and_half_open_cells() {
    let mut editor = Editor::new();
    for (position, rotation, scale, point, x) in [
        (Vec3::new(3., 5., 0.), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(2., 3., 1.), Vec3::new(1.5, 4., 0.), -1),
        (Vec3::new(3., 5., 0.), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(-2., 3., 1.), Vec3::new(1.5, 6., 0.), -1),
        (Vec3::ZERO, Quat::IDENTITY, Vec3::ONE, Vec3::new(-0.125, 0.5, 0.), -1),
        (Vec3::ZERO, Quat::IDENTITY, Vec3::ONE, Vec3::new(0., 0.5, 0.), 0),
    ] {
        *editor.app.world.get_mut::<LocalTransform>(editor.grid).unwrap() = LocalTransform::from_trs(position, rotation, scale);
        editor.app.tick_edit_only();
        let projection = overlay::Projection::from_scene_rect(&editor.state, &editor.app, editor.rect).unwrap();
        let geometry = editor.state.tile_brush.target_for(&editor.app, &editor.state).unwrap().grid;
        let expected = CellCoord::new(x, 0);
        assert_eq!(projection.cell_at(geometry, editor.project(point)), Some(expected));
        assert!(geometry.cell_world_corners(expected).is_some());
        assert_eq!(geometry.ray_to_cell(point, Vec3::X), None);
        assert_eq!(projection.cell_at(geometry, [editor.rect.x + editor.rect.width, editor.rect.y]), None);
    }
}

#[test]
fn narrow_toolbar_focus_and_navigation_never_start_a_stroke() {
    let mut editor = Editor::new();
    (editor.view, editor.rect) = Editor::layout(&mut editor.app, &editor.state, 300.0);
    assert!(crate::controls_ctx::find_named_rect(&editor.view, "SceneTileBrush_Paint").is_none());
    let menu = crate::controls_ctx::find_named_rect(&editor.view, "SceneTileBrushMenu").unwrap();
    editor.move_to([menu.x + 12.0, menu.y + 10.0]);
    editor.mouse(MouseButton::Left, true);
    editor.mouse(MouseButton::Left, false);
    (editor.view, editor.rect) = Editor::layout(&mut editor.app, &editor.state, 300.0);
    assert!(crate::controls_ctx::find_named_rect(&editor.view, "SceneTileBrush_Pick").is_some());

    editor.start(2, -1);
    editor.mouse(MouseButton::Left, false);
    assert!(!editor.state.tile_brush.menu_open);
    assert!(!editor.state.tile_brush.captured());
    for focus in [FocusedInput::ProjectSearch, FocusedInput::InspectorNumber] {
        editor.state.focused_input = focus;
        editor.start(2, -1);
        editor.mouse(MouseButton::Left, false);
        assert_eq!(editor.state.focused_input, FocusedInput::None);
        assert_eq!(editor.state.focus_panel, FocusPanel::Scene);
        assert!(!editor.state.tile_brush.captured());
    }

    editor.key(KeyCode::Space, ModifiersState::empty(), true, false);
    editor.start(2, -1);
    editor.mouse(MouseButton::Left, false);
    editor.key(KeyCode::Space, ModifiersState::empty(), false, false);
    editor.mouse(MouseButton::Middle, true);
    editor.mouse(MouseButton::Middle, false);
    let previous_zoom = editor.state.cam_distance;
    editor.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&editor.view), &mut editor.state, &mut editor.app);
    assert_ne!(editor.state.cam_distance, previous_zoom);
    assert_eq!(editor.state.tile_brush.hover_cell(), None);
    editor.mouse(MouseButton::Right, true);
    editor.mouse(MouseButton::Right, false);
    assert_eq!(editor.state.open_menu, OpenMenu::SceneContext);
    editor.state.close_menus();
    let mut game = UiTree::new();
    let slot = game.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() }, UiStyle {
        width: Some(300.0), height: Some(500.0), ..Default::default()
    });
    game.set_root(slot);
    game.compute_layout(300.0, 500.0);
    editor.input.handle_cursor_moved(150.0, 250.0, Some(&game), &mut editor.state, &mut editor.app);
    for action in [ElementState::Pressed, ElementState::Released] {
        editor.input.handle_mouse_button(MouseButton::Left, action, &game, &mut editor.state, &mut editor.app, None);
    }
    assert_eq!(editor.state.focus_panel, FocusPanel::Game);
    editor.key(KeyCode::Escape, ModifiersState::empty(), true, false);
    assert_eq!(editor.state.tile_brush.mode(), None);
    assert_eq!(editor.state.tile_brush.target(), Some(editor.layer));
    assert_eq!(editor.state.tile_brush.tile(), Some(&tile(1)));
    editor.confirm_empty();
}

#[test]
fn bresenham_covers_both_endpoints_and_keeps_first_value() {
    let mut cells = Vec::new();
    GridLayout2D::Rectangular.interpolate_stroke(CellCoord::new(-2, -1), CellCoord::new(2, 2), |coord| cells.push(coord));
    assert_eq!(cells, [(-2, -1), (-1, 0), (0, 1), (1, 1), (2, 2)].map(|(x, y)| CellCoord::new(x, y)));
}

#[test]
fn topology_table_b_strokes_patch_once_and_reclaim_the_terminal_chunk() {
    let cases = [
        (GridLayout2D::Isometric, -1, 34, &[([-2, -1], 1), ([-1, -1], 16), ([0, -1], 16), ([1, -1], 1)][..]),
        (GridLayout2D::HexagonalPointyTop, 2, 35, &[([-2, -1], 1), ([-1, -1], 5), ([-1, 0], 12), ([0, 0], 16), ([1, 0], 1)][..]),
    ];
    for (layout, end_y, count, chunks) in cases {
        let mut editor = Editor::new();
        *editor.app.world.get_mut::<Grid2D>(editor.grid).unwrap() = Grid2D::preset(layout);
        editor.app.tick_edit_only();
        editor.start(-17, -1);
        editor.move_to(editor.point(16, end_y));
        assert_eq!(editor.state.tile_brush.hover_cell(), Some(CellCoord::new(16, end_y)));
        assert_eq!(editor.state.tile_brush.preview_counts(), Some((count, chunks.len())));
        assert!(editor.status().contains(&format!("Cell (16,{end_y})")));
        assert_eq!(editor.history(), 0);
        assert_eq!(editor.dimensions(), (0, 0));

        editor.move_to([0.0, 0.0]);
        editor.mouse(MouseButton::Left, false);
        assert_eq!(editor.dimensions(), (count, chunks.len()));
        assert_eq!(editor.history(), 1);
        assert_eq!(editor.app.world.resource::<Notifications>().0, [(count, chunks.len())]);
        for &(chunk, slots) in chunks {
            assert_eq!(editor.map().chunk(chunk).unwrap().cells().count(), slots);
        }
        let expected = |x: i32| if layout == GridLayout2D::Isometric || x <= -12 { -1 } else if x < 0 { 0 } else if x <= 10 { 1 } else { 2 };
        for x in -17..=16 {
            assert!(editor.map().tile_at(CellCoord::new(x, expected(x))).is_some(), "{layout:?} x={x}");
        }
        if layout.is_hexagonal() { assert!(editor.map().tile_at(CellCoord::new(-1, 1)).is_some()); }
        assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Paint Tiles"));
        assert_eq!(editor.dimensions(), (0, 0));
        assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Paint Tiles"));
        assert_eq!(editor.dimensions(), (count, chunks.len()));

        assert!(activate(&mut editor.state, &editor.app, Mode::Erase));
        editor.start(16, end_y);
        editor.mouse(MouseButton::Left, false);
        assert_eq!(editor.dimensions(), (count - 1, chunks.len() - 1));
        assert!(editor.map().chunk(chunks.last().unwrap().0).is_none());
        editor.state.scene_dirty = false;
        editor.start(16, end_y);
        editor.mouse(MouseButton::Left, false);
        editor.start(-17, -1);
        editor.move_to(editor.point(15, end_y));
        editor.key(KeyCode::Escape, ModifiersState::empty(), true, false);
        editor.mouse(MouseButton::Left, false);
        assert_eq!(editor.history(), 2);
        assert!(!editor.state.scene_dirty);
    }
}
