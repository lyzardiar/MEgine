use super::*;
use crate::controls::ActiveDrag;
use me_render::SpriteRenderer;

fn pair(two_d: bool) -> (Editor, Entity, Entity) {
    let mut editor = Editor::new();
    editor.state.scene_is_2d = two_d;
    editor.state.cam_distance = 8.0;
    let selected = editor.node("Keep", LocalTransform::from_translation(Vec3::new(12.0, 0.0, 0.0)));
    let hit = editor.node("Target", LocalTransform::from_translation(editor.state.cam_target));
    if two_d {
        editor.app.world.entity_mut(hit).insert(SpriteRenderer::default());
    } else {
        editor.app.world.entity_mut(hit).insert(MeshRenderer::default());
    }
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(selected), &editor.app);
    editor.state.focus_panel = FocusPanel::Hierarchy;
    (editor, selected, hit)
}

fn context(editor: &mut Editor, expected: Option<Entity>) -> UiTree {
    let tree = editor.tree();
    let at = center(find_rect(&tree, "scene_view").unwrap());
    editor.click(&tree, at, MouseButton::Right);
    assert_eq!(editor.state.open_menu, OpenMenu::SceneContext);
    assert_eq!(editor.state.scene_ctx_hit.map(|(entity, _)| entity), expected);
    editor.tree()
}

fn command(editor: &mut Editor, menu: &UiTree, id: &str) {
    let at = center(find_rect(menu, id).unwrap());
    assert_eq!(hover_name(menu, at[0], at[1]), id);
    editor.click(menu, at, MouseButton::Left);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert!(editor.state.scene_ctx_hit.is_none());
}

#[test]
fn scene_target_mouse_cancel_select_duplicate_and_delete_use_the_hit() {
    for two_d in [false, true] {
        let (mut editor, selected, hit) = pair(two_d);
        let _ = context(&mut editor, Some(hit));
        assert_eq!(editor.state.selected, Some(selected));
        editor.key(KeyCode::Escape, ModifiersState::empty());
        assert_eq!(editor.state.focus_panel, FocusPanel::Hierarchy);
        assert!(editor.state.scene_ctx_hit.is_none());
        assert_eq!(editor.depth(), 0);

        let menu = context(&mut editor, Some(hit));
        command(&mut editor, &menu, "SceneCtx_SelectHit");
        assert_eq!(editor.state.selected, Some(hit));
        editor.state.select_entity(Some(selected), &editor.app);
        let menu = context(&mut editor, Some(hit));
        command(&mut editor, &menu, "SceneCtx_DuplicateHit");
        let copy = editor.state.selected.unwrap();
        assert_ne!(copy, hit);
        assert_eq!(editor.app.world.get::<SceneName>(copy).unwrap().0, "Target (1)");
        assert_eq!(editor.local(copy), editor.local(hit));
        assert_eq!(editor.depth(), 1);
        editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!(editor.depth(), 0);
        editor.state.select_entity(Some(selected), &editor.app);
        let menu = context(&mut editor, Some(hit));
        command(&mut editor, &menu, "SceneCtx_DeleteHit");
        assert!(editor.app.world.get_entity(hit).is_err());
        assert!(editor.app.world.get_entity(selected).is_ok());
        assert_eq!(editor.depth(), 1);
    }
}

#[test]
fn scene_target_blank_locked_and_stale_menu_do_not_touch_previous_selection() {
    for two_d in [false, true] {
        let (mut editor, selected, hit) = pair(two_d);
        let menu = context(&mut editor, Some(hit));
        editor.state.locked_entities.insert(hit.to_bits());
        command(&mut editor, &menu, "SceneCtx_DeleteHit");
        assert!(editor.app.world.get_entity(hit).is_ok());
        let menu = context(&mut editor, None);
        for id in ["SceneCtx_DuplicateHit", "SceneCtx_DeleteHit", "SceneCtx_SelectHit"] {
            assert!(find_rect(&menu, id).is_none());
        }
        editor.key(KeyCode::Delete, ModifiersState::empty());
        editor.state.locked_entities.clear();
        let menu = context(&mut editor, Some(hit));
        editor.state.hidden_entities.insert(hit.to_bits());
        command(&mut editor, &menu, "SceneCtx_DuplicateHit");
        editor.state.hidden_entities.clear();
        let menu = context(&mut editor, Some(hit));
        editor.app.world.despawn(hit);
        command(&mut editor, &menu, "SceneCtx_DeleteHit");
        let _ = context(&mut editor, None);
        editor.key(KeyCode::KeyD, ModifiersState::CONTROL);
        assert!(editor.app.world.get_entity(selected).is_ok());
        assert_eq!(editor.state.selected, Some(selected));
        assert_eq!(editor.depth(), 0);
    }
}

#[test]
fn scene_target_keyboard_shortcuts_use_hit_even_with_project_focus() {
    let (mut editor, selected, hit) = pair(false);
    editor.state.focus_panel = FocusPanel::Project;
    let _ = context(&mut editor, Some(hit));
    editor.key(KeyCode::KeyD, ModifiersState::CONTROL);
    let copy = editor.state.selected.unwrap();
    assert_eq!(editor.app.world.get::<SceneName>(copy).unwrap().0, "Target (1)");
    assert_eq!(editor.local(copy), editor.local(hit));
    let _ = context(&mut editor, Some(hit));
    editor.key(KeyCode::Delete, ModifiersState::empty());
    assert!(editor.app.world.get_entity(hit).is_err());
    assert!(editor.app.world.get_entity(selected).is_ok() && editor.app.world.get_entity(copy).is_ok());
    assert_eq!(editor.depth(), 2);
}

fn sprite_preview() -> (Editor, Entity, Entity, UiTree, LocalTransform) {
    let (mut editor, other, owner) = pair(true);
    editor.state.show_gizmos = true;
    editor.state.set_rect_tool(true);
    editor.state.select_entity(Some(owner), &editor.app);
    let initial = editor.local(owner);
    let tree = editor.tree();
    let [x, y] = center(find_rect(&tree, "scene_view").unwrap());
    editor.input.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
    assert!(matches!(editor.input.active_drag, Some(ActiveDrag::Rect(crate::rect_tool::RectDrag::Sprite { .. }))));
    editor.input.handle_cursor_moved(x + 42.0, y, Some(&tree), &mut editor.state, &mut editor.app);
    assert_ne!(editor.local(owner), initial);
    (editor, other, owner, tree, initial)
}

fn release(editor: &mut Editor, tree: &UiTree) {
    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, &mut editor.state, &mut editor.app, None);
}

#[test]
fn scene_target_sprite_abort_on_hide_lock_reselect_escape_or_window_blur() {
    for reason in ["hide", "lock", "selection", "escape", "blur", "other edit"] {
        let (mut editor, other, owner, tree, mut expected) = sprite_preview();
        match reason {
            "hide" => {
                editor.state.hidden_entities.insert(owner.to_bits());
                assert!(editor.input.refresh_rect_drag(&editor.state, &mut editor.app, &tree));
            }
            "lock" => { editor.state.locked_entities.insert(owner.to_bits()); }
            "selection" => editor.state.select_entity(Some(other), &editor.app),
            "escape" => editor.key(KeyCode::Escape, ModifiersState::empty()),
            "blur" => editor.input.handle_window_focus_lost(&mut editor.state, &mut editor.app),
            _ => {
                expected.scale[0] = 4.0;
                editor.app.world.get_mut::<LocalTransform>(owner).unwrap().scale[0] = 4.0;
            }
        }
        release(&mut editor, &tree);
        assert_eq!(editor.local(owner), expected, "{reason}");
        assert!(editor.input.active_drag.is_none());
        assert_eq!(editor.depth(), 0);
    }
}

#[test]
fn scene_target_sprite_commit_remains_one_undo_step() {
    let (mut editor, _, owner, tree, initial) = sprite_preview();
    let preview = editor.local(owner);
    release(&mut editor, &tree);
    assert_eq!(editor.local(owner), preview);
    assert_eq!(editor.depth(), 1);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.local(owner), initial);
}

#[test]
fn multient_scene_modifier_picks_extend_and_toggle_without_entering_single_drag() {
    for two_d in [false, true] {
        let (mut editor, first, hit) = pair(two_d);
        editor.state.gizmo_mode = me_render::GizmoMode::Translate;
        for mods in [ModifiersState::SHIFT, ModifiersState::CONTROL] {
            let tree = editor.tree();
            let at = center(find_rect(&tree, "scene_view").unwrap());
            editor.input.modifiers = mods;
            editor.click(&tree, at, MouseButton::Left);
            assert_eq!(editor.state.selected_entities(), &[first, hit]);
            assert!(editor.input.active_drag.is_none());
            let tree = editor.tree();
            let marker = format!("scene_view::selection_{}", hit.to_bits());
            assert!(tree.iter().any(|(_, n)| n.name == marker && n.style.hit_test_transparent));
            editor.input.modifiers = ModifiersState::empty();
            if two_d {
                // Even the stroke between the center and the square handle
                // must reach Scene for both drag picking and context clicks.
                for [x, y] in [at, [at[0] + 17.0, at[1]], [at[0], at[1] - 17.0]] {
                    assert_eq!(hover_name(&tree, x, y), "scene_view");
                    editor.input.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
                    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree,
                        &mut editor.state, &mut editor.app, None);
                    assert!(matches!(editor.input.active_drag, Some(ActiveDrag::Gizmo(_))));
                    editor.key(KeyCode::Escape, ModifiersState::empty());
                    assert!(editor.input.active_drag.is_none());
                    assert_eq!(editor.state.selected_entities(), &[first, hit]);
                }
            }
            let menu = context(&mut editor, Some(hit));
            assert!(find_rect(&menu, "SceneCtx_DeleteHit").is_none());
            editor.key(KeyCode::Delete, ModifiersState::empty());
            assert!(editor.app.world.get_entity(hit).is_ok());
            assert_eq!(editor.depth(), 0);
            editor.state.close_menus();
            editor.state.select_entity(Some(first), &editor.app);
        }
    }
}
