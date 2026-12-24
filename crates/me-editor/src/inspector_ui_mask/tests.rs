use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::{SiblingIndex, TransactionLog, UiCanvas};
use std::path::PathBuf;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const SPRITE_PATH: &str = "assets/canvas-image-mask/Textures/mask_sheet.png";

struct Editor { app: App, state: EditorState, input: EditorInputController, canvas: Entity }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        state.project_root = std::env::current_dir().ok().filter(|root| root.join(SPRITE_PATH).is_file())
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")).canonicalize().unwrap();
        state.assets_root = state.project_root.join("assets");
        let path = state.project_root.join(SPRITE_PATH);
        assert!(path.is_file());
        state.asset_index = vec![crate::state::DiskAssetEntry { name: "mask_sheet.png".into(), path, is_dir: false, ext: "png".into() }];
        let canvas = app.world.spawn((SceneName("Canvas".into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id();
        Self { app, state, input: EditorInputController::default(), canvas }
    }

    fn entity(&mut self, parent: Entity, image: Option<UiImage>) -> Entity {
        let mut e = self.app.world.spawn((SceneName("Mask test".into()), LocalTransform::IDENTITY, ParentEntity(parent), UiMask::default()));
        if let Some(image) = image { e.insert(image); }
        e.id()
    }
    fn select(&mut self, e: Entity) { self.state.select_entity(Some(e), &self.app); }
    fn command(&mut self, id: &str) { assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}"); }
    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn mask(&self, e: Entity) -> UiMask { *self.app.world.get::<UiMask>(e).unwrap() }
    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }

    fn form(&self, entity: Entity, scroll: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("Window", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
        let form = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(200.0), direction: FlexDir::Column,
            absolute_pos: Some([680.0, -scroll]), ..Default::default() });
        tree.add_child(root, form);
        build(&mut tree, &self.app, &self.state, form, entity);
        tree.set_root(root);
        tree.compute_layout(880.0, 640.0);
        assert_tree(&tree);
        tree
    }

    fn pointer(&mut self, tree: &UiTree, x: f32, y: f32, phase: ElementState) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(MouseButton::Left, phase, tree, &mut self.state, &mut self.app, None);
    }
}

fn image(slice: u32) -> UiImage { UiImage { sprite_path: SPRITE_PATH.into(), sprite_slice_id: slice, ..Default::default() } }

fn assert_tree(tree: &UiTree) {
    let mut ids = std::collections::HashSet::new();
    for (_, node) in tree.iter() {
        assert!(ids.insert(&node.name), "duplicate node {}", node.name);
        let rect = node.computed_rect;
        if node.name != "Window" { assert!(rect.x >= 679.9 && rect.x + rect.width <= 880.1, "{} overflows: {rect:?}", node.name); }
        if node.name == "UiMaskCutoffSlider::Track" {
            assert_eq!((rect.height, node.style.corner_radius, node.style.gap), (3.0, 1.5, 0.0));
            assert!(node.style.hit_test_transparent);
        } else if (0.0 < rect.height && rect.height <= 4.0) || (0.0 < rect.width && rect.width <= 4.0) {
            if node.name.contains("::") { assert_eq!(node.style.corner_radius, 0.0, "{}", node.name); }
        }
    }
}

fn assert_center(tree: &UiTree, id: &str, width: Option<f32>) {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    if let Some(width) = width { assert!((rect.width - width).abs() < 0.1, "{id}: {rect:?}"); }
    assert_eq!(hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
}

#[cfg_attr(test, test)]
pub(crate) fn ui_mask_editor_create_add_reset_remove_and_play_restore() {
    let mut e = Editor::new();
    e.app.world.despawn(e.canvas);
    e.command("Menu_CreateUiMask");
    let entity = e.state.selected.unwrap();
    let canvas = e.app.world.get::<ParentEntity>(entity).unwrap().0;
    assert!(e.app.world.get::<UiCanvas>(canvas).is_some());
    let event_system = e.app.world.query::<(Entity, &SceneName)>().iter(&e.app.world).find(|(_, n)| n.0 == "EventSystem").unwrap().0;
    assert_eq!(e.app.world.get::<RectTransform>(entity).unwrap().size_delta, [160.0; 2]);
    assert_eq!(e.app.world.get::<UiImage>(entity), Some(&UiImage::default()));
    assert_eq!(e.mask(entity), UiMask::default());
    assert_eq!(e.history(), 1);
    assert!(e.state.undo(&mut e.app).is_some());
    for entity in [entity, canvas, event_system] { assert!(e.app.world.get_entity(entity).is_err()); }
    assert!(e.state.redo(&mut e.app).is_some());

    let owner = e.app.world.spawn((SceneName("Empty".into()), LocalTransform::IDENTITY)).id();
    e.select(owner);
    let before = e.history();
    e.command(actions::ADD);
    e.command(actions::ADD);
    assert_eq!(e.history(), before + 1);
    assert!(e.app.world.get::<RectTransform>(owner).is_some() && e.app.world.get::<UiImage>(owner).is_none());
    assert!(matches!(actions::add_entry(&e.app.world, Some(owner), true), crate::menu_engine::MenuEntry::Item { enabled: false, shortcut, .. } if shortcut == "Already added"));
    e.state.undo(&mut e.app).unwrap();
    assert!(e.app.world.get::<RectTransform>(owner).is_none());
    e.state.redo(&mut e.app).unwrap();
    e.app.world.entity_mut(owner).insert((UiImage::default(), RectMask2D::default()));
    let child = e.app.world.spawn((LocalTransform::IDENTITY, ParentEntity(owner))).id();
    e.command("Chk_UiMaskShowGraphic");
    assert!(!e.mask(owner).show_mask_graphic);
    e.command("Reset2D_UiMask");
    assert!(e.mask(owner).show_mask_graphic);
    e.command("Remove2D_UiMask");
    assert!(e.app.world.get::<UiMask>(owner).is_none() && e.app.world.get::<UiImage>(owner).is_some() && e.app.world.get::<RectMask2D>(owner).is_some());
    assert_eq!(e.app.world.get::<ParentEntity>(child).unwrap().0, owner);
    e.state.undo(&mut e.app).unwrap();
    assert!(e.mask(owner).show_mask_graphic);
    let dirty = e.state.scene_dirty;
    e.state.enter_play_mode(&mut e.app);
    e.app.world.get_mut::<UiMask>(owner).unwrap().alpha_cutoff = 0.77;
    e.state.exit_play_mode(&mut e.app);
    assert_eq!(e.mask(e.state.selected.unwrap()).alpha_cutoff.to_bits(), 0.05_f32.to_bits());
    assert_eq!(e.state.scene_dirty, dirty);
}

#[test]
fn ui_mask_cutoff_thumb_click_preserves_endpoints_precision_and_history() {
    let mut e = Editor::new();
    let owner = e.entity(e.canvas, Some(image(1)));
    e.select(owner);
    for value in [0.0, 1.0, 0.123] {
        e.app.world.get_mut::<UiMask>(owner).unwrap().alpha_cutoff = value;
        let tree = e.form(owner, 0.0);
        let thumb = find_rect(&tree, "UiMaskCutoffSlider::Thumb").unwrap();
        let (x, y) = (thumb.x + thumb.width * 0.5, thumb.y + thumb.height * 0.5);
        for phase in [ElementState::Pressed, ElementState::Released] {
            e.pointer(&tree, x, if phase.is_pressed() { y } else { y + 15.0 }, phase);
            assert_eq!(e.mask(owner).alpha_cutoff, value);
            assert_eq!(e.history(), 0);
        }
    }
    let tree = e.form(owner, 0.0);
    let rail = find_rect(&tree, actions::SLIDER).unwrap();
    let thumb = find_rect(&tree, "UiMaskCutoffSlider::Thumb").unwrap();
    let y = thumb.y + thumb.height * 0.5;
    e.pointer(&tree, thumb.x + 2.0, y, ElementState::Pressed);
    e.pointer(&tree, rail.x + rail.width, y, ElementState::Released);
    assert_eq!((e.mask(owner).alpha_cutoff, e.history()), (1.0, 1));
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.mask(owner).alpha_cutoff, 0.123);
}

#[cfg_attr(test, test)]
pub(crate) fn ui_mask_editor_cutoff_narrow_hit_invalid_number_and_cancel() {
    let mut e = Editor::new();
    let owner = e.entity(e.canvas, Some(image(1)));
    e.select(owner);
    let tree = e.form(owner, 0.0);
    assert_center(&tree, actions::SLIDER, Some(184.0));
    assert_center(&tree, actions::NUMBER, Some(64.0));
    for id in ["Btn_UiMaskOpenSpritePicker", "Btn_UiMaskRevealUiImage", "Btn_UiMaskLocateSprite"] { assert_center(&tree, id, Some(172.0)); }

    let rect = find_rect(&tree, actions::SLIDER).unwrap();
    let [x, y] = [rect.x, rect.y + 12.0];
    e.pointer(&tree, x + 92.0, y, ElementState::Pressed);
    e.input.handle_cursor_moved(x + 138.0, y, Some(&tree), &mut e.state, &mut e.app);
    assert_eq!(e.mask(owner).alpha_cutoff, 0.75);
    assert_eq!(e.history(), 0);
    e.key(KeyCode::Escape);
    assert_eq!(e.mask(owner).alpha_cutoff, 0.05);
    e.pointer(&tree, x + 138.0, y, ElementState::Released);
    assert_eq!(e.history(), 0);
    e.pointer(&tree, x + 92.0, y, ElementState::Pressed);
    e.pointer(&tree, x + 138.0, y, ElementState::Released);
    assert_eq!(e.history(), 1);
    assert_eq!(e.mask(owner).alpha_cutoff, 0.75);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.mask(owner).alpha_cutoff, 0.05);

    for value in ["abc", "NaN"] {
        e.command(actions::NUMBER);
        e.input.handle_ime_commit(value, &mut e.state);
        let tree = e.form(owner, 0.0);
        let (_, field) = tree.iter().find(|(_, n)| n.name == actions::NUMBER).unwrap();
        assert_eq!(field.style.border_color, pk::ERR);
        e.key(KeyCode::Enter);
        assert_eq!(e.history(), 0);
        assert_eq!(e.mask(owner).alpha_cutoff, 0.05);
    }
    e.command(actions::NUMBER);
    e.input.handle_ime_commit("0.00", &mut e.state);
    e.key(KeyCode::Enter);
    assert_eq!(e.history(), 1);
    assert_eq!(e.mask(owner).alpha_cutoff.to_bits(), 0);

    e.app.world.get_mut::<UiMask>(owner).unwrap().alpha_cutoff = f32::from_bits(0x7fc0_0123);
    e.form(owner, 0.0);
    assert_eq!(e.mask(owner).alpha_cutoff.to_bits(), 0x7fc0_0123);
    e.command("Btn_UiMaskNormalizeCutoff");
    assert_eq!(e.mask(owner).alpha_cutoff, 0.05);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.mask(owner).alpha_cutoff.to_bits(), 0x7fc0_0123);
}

fn first_slice_id(entries: &[crate::menu_engine::MenuEntry]) -> &str {
    entries.iter().find_map(|entry| match entry {
        crate::menu_engine::MenuEntry::Item { id, label, .. } if label.ends_with(" #1") => Some(id.as_str()),
        _ => None,
    }).expect("slice #1 must be available")
}

#[cfg_attr(test, test)]
pub(crate) fn ui_mask_editor_relinks_broken_source_and_restores_geometry() {
    let mut e = Editor::new();
    let owner = e.entity(e.canvas, Some(image(9999)));
    e.select(owner);
    let tree = e.form(owner, 0.0);
    assert_center(&tree, "Btn_UiMaskRelinkSlice", Some(170.0));
    assert_center(&tree, "Btn_UiMaskUseFullRect0", Some(170.0));
    assert!(find_rect(&tree, "Btn_UiMaskOpenSpritePicker").is_none());
    assert_eq!(e.app.world.get::<UiImage>(owner).unwrap().sprite_slice_id, 9999);
    e.state.project_sprite_sources.clear();
    let button = find_rect(&tree, "Btn_UiMaskRelinkSlice").unwrap();
    let (x, y) = (button.x + button.width * 0.5, button.y + button.height * 0.5);
    e.pointer(&tree, x, y, ElementState::Pressed);
    e.pointer(&tree, x, y, ElementState::Released);
    let entries = actions::picker_entries(&e.state, &e.app, "Btn_UiMaskRelinkSlice").unwrap();
    assert_eq!(entries.len(), 3);
    let mut popup = e.form(owner, 0.0);
    let root = popup.root().unwrap();
    crate::menus::attach_active_popover(&mut popup, root, &mut e.app, &e.state, 880.0, 640.0);
    popup.compute_layout(880.0, 640.0);
    let id = first_slice_id(&entries);
    assert_center(&popup, id, None);
    let row = find_rect(&popup, id).unwrap();
    let (x, y) = (row.x + row.width * 0.5, row.y + row.height * 0.5);
    e.pointer(&popup, x, y, ElementState::Pressed);
    e.pointer(&popup, x, y, ElementState::Released);
    assert_eq!(e.app.world.get::<UiImage>(owner).unwrap().sprite_slice_id, 1);
    assert_eq!(e.history(), 1);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.app.world.get::<UiImage>(owner).unwrap().sprite_slice_id, 9999);
    e.command("Btn_UiMaskUseFullRect0");
    assert_eq!(e.app.world.get::<UiImage>(owner).unwrap().sprite_slice_id, 0);
    e.app.world.get_mut::<RectTransform>(owner).unwrap().size_delta = [0.0; 2];
    assert_eq!(diag::status(&e.state, &e.app, owner, e.mask(owner)).gate, Some(diag::Gate::ZeroSize));
    e.command("Btn_UiMaskFixZeroSize");
    assert_eq!(e.app.world.get::<RectTransform>(owner).unwrap().size_delta, [100.0; 2]);
    e.app.world.get_mut::<LocalTransform>(owner).unwrap().scale[0] = 0.0;
    assert_eq!(diag::status(&e.state, &e.app, owner, e.mask(owner)).gate, Some(diag::Gate::Singular(owner)));
    e.command("Btn_UiMaskFixSingularScale");
    assert_eq!(e.app.world.get::<LocalTransform>(owner).unwrap().scale[0], 1.0);
}

#[test]
fn ui_mask_stale_relink_cannot_rebind_another_masks_slice_from_the_same_sprite() {
    fn popup(e: &mut Editor, owner: Entity) -> (UiTree, String) {
        let entries = actions::picker_entries(&e.state, &e.app, "Btn_UiMaskRelinkSlice").unwrap();
        let id = first_slice_id(&entries).to_owned();
        let mut tree = e.form(owner, 0.0);
        let root = tree.root().unwrap();
        crate::menus::attach_active_popover(&mut tree, root, &mut e.app, &e.state, 880.0, 640.0);
        tree.compute_layout(880.0, 640.0);
        assert_center(&tree, &id, None);
        (tree, id)
    }

    fn click(e: &mut Editor, tree: &UiTree, id: &str) {
        let row = find_rect(tree, id).unwrap();
        let (x, y) = (row.x + row.width * 0.5, row.y + row.height * 0.5);
        for phase in [ElementState::Pressed, ElementState::Released] {
            e.pointer(tree, x, y, phase);
        }
    }

    fn slice(e: &Editor, owner: Entity) -> u32 {
        e.app.world.get::<UiImage>(owner).unwrap().sprite_slice_id
    }

    let mut e = Editor::new();
    let a = e.entity(e.canvas, Some(image(9999)));
    let b = e.entity(e.canvas, Some(image(2)));
    e.select(a);
    e.command("Btn_UiMaskRelinkSlice");
    let (old_tree, old_id) = popup(&mut e, a);
    e.select(b);
    click(&mut e, &old_tree, &old_id);
    assert_eq!(slice(&e, b), 2);
    assert_eq!(slice(&e, a), 9999);
    assert_eq!(e.history(), 0);

    e.select(a);
    e.command("Btn_UiMaskRelinkSlice");
    let (previous_index, previous_id) = popup(&mut e, a);
    click(&mut e, &old_tree, &old_id);
    assert_eq!(slice(&e, a), 9999);
    assert_eq!(e.history(), 0);

    e.state.asset_index_revision += 1;
    click(&mut e, &previous_index, &previous_id);
    assert_eq!(slice(&e, a), 9999);
    assert_eq!(e.history(), 0);

    let (current_tree, current_id) = popup(&mut e, a);
    click(&mut e, &current_tree, &current_id);
    assert_eq!(slice(&e, a), 1);
    assert_eq!(slice(&e, b), 2);
    assert_eq!(e.history(), 1);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(slice(&e, a), 9999);
    assert_eq!(slice(&e, b), 2);
}

#[cfg_attr(test, test)]
pub(crate) fn ui_mask_editor_depth_convert_lift_and_restore_canvas_pose() {
    let mut e = Editor::new();
    let mut parent = e.canvas;
    let mut layers = Vec::new();
    for i in 0..9 {
        if i == 3 || i == 7 {
            parent = e.app.world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), RectTransform::default(), RectMask2D::default())).id();
        }
        let entity = e.entity(parent, Some(image(1)));
        e.app.world.entity_mut(entity).insert(SiblingIndex(i));
        e.app.world.get_mut::<RectTransform>(entity).unwrap().rotation_degrees = i as f32;
        layers.push(entity);
        parent = entity;
    }
    let ninth = layers[8];
    let eighth = layers[7];
    e.app.world.get_mut::<UiMask>(ninth).unwrap().show_mask_graphic = false;
    e.select(ninth);
    let status = diag::status(&e.state, &e.app, ninth, e.mask(ninth));
    assert_eq!(status.gate, Some(diag::Gate::Depth));
    assert_eq!(status.ancestors, layers[..8]);
    let tree = e.form(ninth, 220.0);
    for i in 1..=8 { assert_center(&tree, &format!("Btn_UiMaskSelectAncestor_{i}"), Some(54.0)); }
    for id in ["Btn_UiMaskConvertToRectMask", "Btn_UiMaskLiftAboveParentMask"] { assert_center(&tree, id, Some(170.0)); }
    e.command("Btn_UiMaskSelectAncestor_4");
    assert_eq!(e.state.selected, Some(layers[3]));
    assert_eq!(e.history(), 0);
    e.select(ninth);
    e.command("Btn_UiMaskConvertToRectMask");
    assert!(e.app.world.get::<UiMask>(ninth).is_none() && e.app.world.get::<RectMask2D>(ninth).unwrap().enabled);
    assert_eq!(e.app.world.get::<UiImage>(ninth).unwrap().color[3], 0.0);
    assert_eq!(e.history(), 1);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.app.world.get::<UiImage>(ninth).unwrap().color[3], 1.0);
    let before = *crate::inspector_canvas_control_actions::frame(&mut e.app).node(ninth).unwrap();
    e.command("Btn_UiMaskLiftAboveParentMask");
    let parent = e.app.world.get::<ParentEntity>(eighth).unwrap().0;
    assert_eq!(e.app.world.get::<ParentEntity>(ninth).unwrap().0, parent);
    assert_eq!(diag::status(&e.state, &e.app, ninth, e.mask(ninth)).ancestors.len(), 7);
    let after = *crate::inspector_canvas_control_actions::frame(&mut e.app).node(ninth).unwrap();
    for (before, after) in before.plane_from_local.to_cols_array().into_iter().zip(after.plane_from_local.to_cols_array()) {
        assert!((before - after).abs() < 0.001);
    }
    assert_eq!(e.history(), 1);
    e.state.undo(&mut e.app).unwrap();
    assert_eq!(e.app.world.get::<ParentEntity>(ninth).unwrap().0, eighth);
}

#[cfg_attr(test, test)]
pub(crate) fn ui_mask_editor_badges_follow_five_states_and_shared_menu() {
    use crate::menu_engine::MenuEntry;
    fn mask_item(entries: &[MenuEntry]) -> Option<bool> {
        entries.iter().find_map(|entry| match entry {
            MenuEntry::Item { id, enabled, .. } if id == "Menu_CreateUiMask" => Some(*enabled),
            MenuEntry::Submenu { children, .. } => mask_item(children),
            _ => None,
        })
    }
    let mut e = Editor::new();
    assert_eq!(mask_item(&[crate::canvas_menus::ui_menu(false)]), Some(true));
    assert_eq!(mask_item(&crate::context_menus::build_hierarchy_context_menu(&e.app, &e.state)), Some(true));
    assert_eq!(mask_item(&crate::context_menus::build_scene_context_menu(&e.app, &e.state)), Some(true));
    assert_eq!(mask_item(&[crate::canvas_menus::ui_menu(true)]), Some(false));

    let shown = e.entity(e.canvas, Some(image(1)));
    let hidden = e.entity(e.canvas, Some(image(1)));
    e.app.world.get_mut::<UiMask>(hidden).unwrap().show_mask_graphic = false;
    let disabled = e.entity(e.canvas, Some(image(1)));
    e.app.world.get_mut::<UiMask>(disabled).unwrap().enabled = false;
    let bad = e.entity(e.canvas, Some(image(9999)));
    let mut deep = e.canvas;
    for _ in 0..9 { deep = e.entity(deep, Some(image(1))); }
    let mut hierarchy = UiTree::new();
    e.state.collapsed_nodes.clear();
    let panel = crate::panels::build_hierarchy_pane(&mut hierarchy, &mut e.app, &e.state, 196.0, 640.0);
    hierarchy.set_root(panel);
    hierarchy.compute_layout(196.0, 640.0);
    let badge = find_rect(&hierarchy, &format!("EntityRow_{}::UiMaskBadge", deep.to_bits())).unwrap();
    assert!(badge.x + badge.width <= 196.1);
    for (entity, width, narrow_width, color) in [
        (shown, 50.0, 20.0, 0x38BDF8FF), (hidden, 80.0, 26.0, 0x5AA9FFFF),
        (disabled, 50.0, 20.0, 0x4B5263FF), (bad, 56.0, 26.0, 0xD29922FF), (deep, 56.0, 26.0, 0xF04D58FF),
    ] {
        for (narrow, expected) in [(false, width), (true, narrow_width)] {
            let mut tree = UiTree::new();
            let row = tree.spawn("Row", WidgetKind::Panel, UiStyle::default());
            hierarchy_badge(&mut tree, row, "Row", &e.state, &e.app, entity, narrow);
            let (_, badge) = tree.iter().find(|(_, node)| node.name == "Row::UiMaskBadge").unwrap();
            assert_eq!(badge.style.width, Some(expected));
            assert_eq!(badge.style.height, Some(15.0));
            assert_eq!(badge.style.border_color, rgba(color));
        }
    }
}

#[cfg(test)]
#[path = "tests/terminal_mask.rs"]
mod terminal_mask;
