//! One-click `Create > UI > Progress Bar` template with background, fill child, and `%` label.

use super::{active_canvas, append_event_system, canvas_ancestor, control_node, edit_components, next_sibling, parent_of, root_canvas, stretch_rect};
use crate::state::EditorState;
use me_app::App;
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawnParent as Parent};
use me_scene::{RectTransform, RuntimeCanvasEntityBinding, SceneOp, TransactionBatch, UiImage, UiProgressBar, UiText, UiTextAlignH, UiTextAlignV};

pub(crate) const CREATE: &str = "Menu_CreateUiProgressBar";

pub(crate) fn create(state: &mut EditorState, app: &mut App) {
    let world = &app.world;
    let existing_parent = state
        .selected
        .filter(|&e| canvas_ancestor(world, e).is_some() && EditorState::is_entity_active(app, e))
        .or_else(|| active_canvas(app));
    let mut records = Vec::new();
    let parent = existing_parent.map_or_else(
        || {
            records.push(root_canvas(world));
            Parent::Earlier(0)
        },
        Parent::Existing,
    );
    append_event_system(world, &mut records, existing_parent.is_none());

    let bar_defaults = UiProgressBar::default();
    let owner = records.len();
    let mut root = control_node(
        "Progress Bar",
        parent,
        RectTransform { size_delta: [240.0, 24.0], ..Default::default() },
        vec![
            Edit::Image(Some(UiImage {
                color: bar_defaults.background_color,
                corner_radius: 6.0,
                raycast_target: true,
                ..Default::default()
            })),
            Edit::ProgressBar(Some(bar_defaults.clone())),
        ],
    );
    root.sibling_index = existing_parent.map_or(0, |e| next_sibling(world, Some(e)));
    records.push(root);

    let fill_index = records.len();
    let mut fill = control_node(
        "Fill",
        Parent::Earlier(owner),
        RectTransform { anchor_min: [0.0, 0.0], anchor_max: [bar_defaults.normalized_display(), 1.0], ..stretch_rect() },
        vec![Edit::Image(Some(UiImage {
            color: bar_defaults.fill_color,
            corner_radius: 6.0,
            raycast_target: false,
            ..Default::default()
        }))],
    );
    fill.sibling_index = 0;
    records.push(fill);

    let label_index = records.len();
    let mut label = control_node(
        "Label",
        Parent::Earlier(owner),
        stretch_rect(),
        vec![Edit::Text(Some(UiText {
            text: bar_defaults.format_label(),
            font_size: 13.0,
            color: [0.95, 0.97, 1.0, 1.0],
            h_align: UiTextAlignH::Center,
            v_align: UiTextAlignV::Middle,
            raycast_target: false,
            ..Default::default()
        }))],
    );
    label.sibling_index = 1;
    records.push(label);

    let Some(entities) = state.commit_tx(app, TransactionBatch { label: "Create Progress Bar".into(), ops: vec![SceneOp::SpawnCanvas(records)] }) else {
        return;
    };
    let bar_entity = entities[owner];
    let fill_entity = entities[fill_index];
    let label_entity = entities[label_index];
    let mut bound = bar_defaults;
    bound.fill_rect = RuntimeCanvasEntityBinding::bind_in_world(&app.world, fill_entity);
    bound.label_text = RuntimeCanvasEntityBinding::bind_in_world(&app.world, label_entity);
    edit_components(state, app, bar_entity, "Bind Progress Bar", [Edit::ProgressBar(Some(bound))]);

    let mut ancestor = Some(bar_entity);
    while let Some(e) = ancestor {
        state.collapsed_nodes.remove(&e.to_bits());
        ancestor = parent_of(&app.world, e);
    }
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
    state.select_entity(Some(bar_entity), app);
    state.set_rect_tool(true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::EditorLayout;
    use me_scene::SceneName;

    #[test]
    fn create_progress_bar_builds_bound_hierarchy_and_enables_rect_tool() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(EditorLayout::Default);
        state.new_2d_scene(&mut app);
        state.set_rect_tool(false);

        create(&mut state, &mut app);
        let owner = state.selected.expect("progress bar selected");
        assert!(state.rect_tool);
        assert_eq!(app.world.get::<SceneName>(owner).unwrap().0, "Progress Bar");
        let bar = app.world.get::<UiProgressBar>(owner).expect("UiProgressBar attached");
        let fill = bar.fill_rect.resolve(&app.world).expect("fill_rect bound");
        let label = bar.label_text.resolve(&app.world).expect("label_text bound");
        assert_eq!(parent_of(&app.world, fill), Some(owner));
        assert_eq!(parent_of(&app.world, label), Some(owner));
        assert_eq!(app.world.get::<SceneName>(fill).unwrap().0, "Fill");
        assert_eq!(app.world.get::<SceneName>(label).unwrap().0, "Label");
        assert_eq!(app.world.get::<UiText>(label).unwrap().text, "50%");
    }
}
