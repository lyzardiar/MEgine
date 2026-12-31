use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::{build_editor_ui_tree, find_rect}};
use me_base::AssetGuid;
use me_ecs::{WorldTransform, tilemap::{CellCoord, TileRef}};
use me_scene::{SceneName, TransactionLog};
use me_ui::WidgetKind;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

struct Editor {
    state: EditorState,
    app: App,
    input: EditorInputController,
    layers: [Entity; 2],
    grids: [Entity; 2],
}

fn cell(index: usize) -> CellCoord { CellCoord::new(index as i32, -1) }

fn tile(index: usize) -> TileRef {
    TileRef { tile_guid: AssetGuid([index as u8 + 1; 16]), tile_path: format!("assets/Tiles/{index}.tile.ron") }
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.new_2d_scene(&mut app);
        let layout = [GridLayout2D::Rectangular, GridLayout2D::Isometric];
        let grids = std::array::from_fn(|index| {
            let grid = Grid2D::preset(layout[index]);
            app.world.spawn((SceneName(format!("Tile Grid {index}")), LocalTransform::IDENTITY, WorldTransform::IDENTITY, grid)).id()
        });
        let layers = std::array::from_fn(|index| {
            let mut map = Tilemap::default();
            map.enabled = index == 0;
            map.sorting_layer = ["Background", "Foreground"][index].into();
            map.order_in_layer = [-17, 41][index];
            map.color = [[1.0, 0.25, 0.5, 1.0], [0.5, 1.0, 0.25, 0.75]][index];
            map.set_tile(cell(index), Some(tile(index))).unwrap();
            app.world.spawn((SceneName(format!("Tiles {index}")), LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(grids[index]), map)).id()
        });
        app.tick_edit_only();
        let mut editor = Self { state, app, input: EditorInputController::default(), layers, grids };
        editor.select(layers);
        editor
    }

    fn select(&mut self, [first, second]: [Entity; 2]) {
        self.state.pick_object(&mut self.app, Some(first), FocusPanel::Hierarchy, false, false);
        self.state.pick_object(&mut self.app, Some(second), FocusPanel::Hierarchy, true, false);
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 1000.0)
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(&tree, point[0], point[1]), id);
        self.input.handle_cursor_moved(point[0], point[1], Some(&tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut self.state, &mut self.app, None);
    }

    fn key(&mut self, code: KeyCode) {
        self.input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
    }

    fn draft(&mut self, value: &str) {
        self.click(EDIT_ORDER);
        self.input.handle_ime_commit(value, &mut self.state);
        assert_eq!(self.state.numeric_draft, value);
    }

    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }

    fn style(&self, entity: Entity) -> TilemapStyle {
        TilemapStyle::from(self.app.world.get::<Tilemap>(entity).unwrap())
    }

    fn check(&self, expected: &[TilemapStyle; 2], history: usize) {
        assert_eq!(self.history(), history);
        for (index, &entity) in self.layers.iter().enumerate() {
            let map = self.app.world.get::<Tilemap>(entity).unwrap();
            assert_eq!(TilemapStyle::from(map), expected[index]);
            assert_eq!(map.occupied_count(), 1);
            assert_eq!(map.tile_at(cell(index)), Some(&tile(index)));
            assert_eq!(self.app.world.get::<ParentEntity>(entity).unwrap().0, self.grids[index]);
            assert_eq!(self.app.world.get::<Grid2D>(self.grids[index]).unwrap().layout, [GridLayout2D::Rectangular, GridLayout2D::Isometric][index]);
        }
    }

    fn undo_redo(&mut self, initial: &[TilemapStyle; 2], edited: &[TilemapStyle; 2], history: usize) {
        self.check(edited, history + 1);
        self.state.undo(&mut self.app).unwrap();
        self.check(initial, history);
        self.state.redo(&mut self.app).unwrap();
        self.check(edited, history + 1);
        self.state.undo(&mut self.app).unwrap();
        self.check(initial, history);
    }
}

#[test]
fn tilemap_multiedit_changes_common_style_and_preserves_tile_data() {
    let mut editor = Editor::new();
    let initial = editor.layers.map(|entity| editor.style(entity));
    let history = editor.history();
    let tree = editor.tree();
    assert!(find_rect(&tree, "MultiTilemapEnabled::mixed").is_some());
    for id in [format!("{LAYER}::lbl"), format!("{EDIT_ORDER}::value")] {
        assert!(tree.iter().any(|(_, node)| node.name == id && matches!(&node.kind, WidgetKind::Label { text, .. } if text == MIXED)), "{id}");
    }

    editor.click(ENABLED);
    editor.undo_redo(&initial, &initial.clone().map(|style| TilemapStyle { enabled: true, ..style }), history);
    editor.draft("-2147483648");
    editor.key(KeyCode::Enter);
    editor.undo_redo(&initial, &initial.clone().map(|style| TilemapStyle { order_in_layer: i32::MIN, ..style }), history);
    editor.click(LAYER);
    editor.click(&format!("{LAYER_OPTION}2"));
    editor.undo_redo(&initial, &initial.clone().map(|style| TilemapStyle { sorting_layer: "Gameplay".into(), ..style }), history);
    editor.click(LAYER);
    editor.key(KeyCode::ArrowUp);
    editor.key(KeyCode::Enter);
    editor.undo_redo(&initial, &initial.clone().map(|style| TilemapStyle { sorting_layer: "Overlay2D".into(), ..style }), history);
}

#[test]
fn tilemap_multiedit_rejects_invalid_and_stale_input() {
    let mut editor = Editor::new();
    let [first, second] = editor.layers;
    let initial = editor.layers.map(|entity| editor.style(entity));
    let history = editor.history();
    for (value, key) in [("30", KeyCode::Escape), ("2147483648", KeyCode::Enter)] {
        editor.draft(value);
        editor.key(key);
        editor.check(&initial, history);
    }

    editor.draft("23");
    editor.select([editor.grids[0], second]);
    editor.key(KeyCode::Enter);
    editor.check(&initial, history);
    assert!(find_rect(&editor.tree(), TILEMAP_FOLD).is_none());

    editor.select([first, second]);
    editor.click(LAYER);
    editor.select([editor.grids[0], second]);
    assert!(!picked(&editor.state));
    assert!(command(&format!("{LAYER_OPTION}2"), &mut editor.state, &mut editor.app));
    editor.check(&initial, history);

    editor.select([first, second]);
    editor.draft("23");
    let removed = editor.app.world.entity_mut(second).take::<Tilemap>().unwrap();
    editor.key(KeyCode::Enter);
    assert!(editor.app.world.get::<Tilemap>(second).is_none());
    editor.app.world.entity_mut(second).insert(removed);
    editor.check(&initial, history);

    editor.draft("23");
    editor.app.world.get_mut::<Tilemap>(second).unwrap().sorting_layer = "Overlay2D".into();
    editor.key(KeyCode::Enter);
    let stale = [initial[0].clone(), TilemapStyle { sorting_layer: "Overlay2D".into(), ..initial[1].clone() }];
    editor.check(&stale, history);

    editor.draft("23");
    editor.state.locked_entities.insert(first.to_bits());
    editor.key(KeyCode::Enter);
    assert!(find_rect(&editor.tree(), EDIT_ORDER).is_none());
    editor.check(&stale, history);
}

#[test]
fn tilemap_multiedit_play_closes_picker_and_stop_restores_editing() {
    let mut editor = Editor::new();
    let initial = editor.layers.map(|entity| editor.style(entity));
    let history = editor.history();
    editor.click(LAYER);
    assert!(picked(&editor.state));
    editor.state.enter_play_mode_with(&mut editor.app, |_, _, _| Ok(()));
    assert!(editor.state.is_playing);
    assert!(!picked(&editor.state));
    assert!(find_rect(&editor.tree(), EDIT_ORDER).is_none());
    assert!(command(&format!("{LAYER_OPTION}2"), &mut editor.state, &mut editor.app));
    assert!(command(ENABLED, &mut editor.state, &mut editor.app));
    editor.state.exit_play_mode(&mut editor.app);
    assert!(!editor.state.is_playing);
    editor.layers = ["Tiles 0", "Tiles 1"].map(|name| {
        editor.state.select_by_name(&mut editor.app, name);
        editor.state.selected.unwrap()
    });
    editor.grids = editor.layers.map(|entity| editor.app.world.get::<ParentEntity>(entity).unwrap().0);
    editor.select(editor.layers);
    editor.check(&initial, history);
    editor.draft("2147483647");
    editor.key(KeyCode::Enter);
    editor.undo_redo(&initial, &initial.clone().map(|style| TilemapStyle { order_in_layer: i32::MAX, ..style }), history);
}
