use crate::{canvas_binding_ui::wrapped_label, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::UiButton;
use me_script::{ScriptComponents, ScriptSlot};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};

const SHOW: &str = "UiBtnShowSlot_";

fn slot_label(slot: &ScriptSlot) -> String {
    let file = slot
        .script_path
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty());
    let name = file.unwrap_or(if slot.script_guid.is_some() {
        "Script"
    } else {
        "Unassigned"
    });
    let status = if slot.enabled { "" } else { " (disabled)" };
    format!("Show #{id} · {name}{status}", id = slot.slot_id)
}

pub(super) fn build(
    tree: &mut UiTree,
    state: &EditorState,
    body: UiNodeId,
    entity: Entity,
    scripts: &ScriptComponents,
) {
    let width = crate::sprite_authoring_ui::inner_width(tree, body);
    wrapped_label(
        tree,
        body,
        "UiBtnScriptHook",
        "Enabled scripts can handle clicks via onCanvasClick.",
        pk::TEXT,
        width - 2.0,
    );
    for slot in &scripts.slots {
        let id = format!("{SHOW}{}_{}", entity.to_bits(), slot.slot_id);
        let label = slot_label(slot);
        let button = tree.spawn(
            &id,
            WidgetKind::Button {
                label: String::new(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                direction: FlexDir::Column,
                pad: Some([6.0, 2.0, 6.0, 2.0]),
                flex_shrink: 0.0,
                corner_radius: 3.0,
                fill_color: if state.hovered == id {
                    pk::HOVER
                } else {
                    pk::INPUT
                },
                ..Default::default()
            },
        );
        tree.get_mut(button).unwrap().accessible_label = Some(label.clone());
        wrapped_label(
            tree,
            button,
            &format!("{id}::label"),
            &label,
            if slot.enabled { pk::INFO } else { pk::MUTED },
            width - 14.0,
        );
        tree.add_child(body, button);
    }
}

pub(crate) fn reveal(name: &str, state: &mut EditorState, app: &App, entity: Entity) -> bool {
    let Some(target) = name.strip_prefix(SHOW) else {
        return false;
    };
    if let Some((owner, slot)) = target.split_once('_')
        && owner.parse::<u64>() == Ok(entity.to_bits())
        && let Ok(slot) = slot.parse::<u32>()
        && app.world.get::<UiButton>(entity).is_some()
        && crate::inspector_panel::script_actions::slot(app, entity, slot).is_some()
    {
        state.script_ui.folded_slots.remove(&(entity, slot));
        state.script_ui.reveal.set(Some((entity, slot)));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button_inspector(app: &App, state: &EditorState, button: Entity) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn(
            "InspectorContent",
            WidgetKind::Panel,
            UiStyle {
                width: Some(200.0),
                direction: FlexDir::Column,
                ..Default::default()
            },
        );
        tree.set_root(root);
        crate::inspector_2d::build(&mut tree, app, state, root, button);
        tree.compute_layout(200.0, 1000.0);
        tree
    }

    fn contains_label(tree: &UiTree, expected: &str) -> bool {
        tree.iter()
            .any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text == expected))
    }

    #[test]
    fn button_script_hook_only_appears_for_real_slots_and_wraps_names() {
        let mut app = crate::build_editor_shell_app(true);
        let state = EditorState::default();
        let owner = app.world.spawn(UiButton::default()).id();
        for has_empty_component in [false, true] {
            if has_empty_component {
                app.world
                    .entity_mut(owner)
                    .insert(ScriptComponents::default());
            }
            let tree = button_inspector(&app, &state, owner);
            assert!(contains_label(&tree, "On Click ()"));
            assert!(!tree.iter().any(|(_, n)| n.name == "UiBtnScriptHook"));
        }

        app.world.get_mut::<UiButton>(owner).unwrap().on_click = me_scene::ButtonClickBinding::ToggleEntityActive { target_name: "Popup".into() };
        app.world
            .entity_mut(owner)
            .insert(ScriptComponents::from_slots(
                vec![
                    ScriptSlot {
                        slot_id: 7,
                        script_path:
                            "assets/脚本/VeryLongMenuButtonControllerWithMoreThanFortyCharacters.js"
                                .into(),
                        ..Default::default()
                    },
                    ScriptSlot {
                        slot_id: 4,
                        script_path: r"assets\Off.js".into(),
                        enabled: false,
                        ..Default::default()
                    },
                    ScriptSlot {
                        slot_id: 9,
                        ..Default::default()
                    },
                ],
                10,
            ));
        let tree = button_inspector(&app, &state, owner);
        assert!(contains_label(&tree, "On Click ()"));
        assert!(tree.iter().any(|(_, n)| n.name == "UiBtnActionPickBtn::lbl" &&
            matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Toggle Entity Active")));
        assert!(contains_label(&tree, "Popup"));
        assert!(tree.iter().any(|(_, n)| n.name.starts_with("UiBtnScriptHook") &&
            matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains("onCanvasClick"))));
        let id = format!("{SHOW}{}_7", owner.to_bits());
        let first = tree.iter().find(|(_, n)| n.name == id).unwrap().1;
        assert_eq!(
            first.accessible_label.as_deref(),
            Some("Show #7 · VeryLongMenuButtonControllerWithMoreThanFortyCharacters.js")
        );
        assert!(contains_label(&tree, "Show #4 · Off.js (disabled)"));
        assert!(contains_label(&tree, "Show #9 · Unassigned"));
        assert!(first.children.len() > 1);
        for &child in &first.children {
            let rect = tree.get(child).unwrap().computed_rect;
            assert!(rect.x + rect.width <= first.computed_rect.x + first.computed_rect.width + 1.0);
            assert_eq!(
                crate::controls_ctx::resolve_hit(&tree, child).unwrap().0,
                id
            );
        }
    }

    #[test]
    fn button_script_hook_reveals_exact_slot_and_ignores_stale_links() {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let slots = ScriptComponents::from_slots(
            vec![ScriptSlot {
                slot_id: 4,
                ..Default::default()
            }],
            5,
        );
        let owner = app.world.spawn((UiButton::default(), slots.clone())).id();
        let other = app.world.spawn((UiButton::default(), slots)).id();
        let id = format!("{SHOW}{}_4", owner.to_bits());
        let click = |state: &mut EditorState, app: &mut App| {
            assert!(crate::inspector_2d_actions::handle_command(&id, state, app));
        };
        state.selected = Some(owner);
        state.script_ui.folded_slots.insert((owner, 4));
        state.scene_dirty = false;
        click(&mut state, &mut app);
        assert_eq!(state.script_ui.reveal.take(), Some((owner, 4)));
        assert!(!state.script_ui.folded_slots.contains(&(owner, 4)));
        state.selected = Some(other);
        click(&mut state, &mut app);
        assert!(state.script_ui.reveal.get().is_none());
        state.selected = Some(owner);
        app.world.entity_mut(owner).remove::<ScriptComponents>();
        click(&mut state, &mut app);
        assert!(state.script_ui.reveal.get().is_none());
        assert!(!state.scene_dirty);
    }
}
