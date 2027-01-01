//! RectTransform quick actions bar (Match / Center / Reset / Raw / Copy / Paste) and live pixel readout.

use crate::canvas_layout_actions::{allows_rect_field, driven_parent};
use crate::canvas_ops::edit_components;
use crate::insp_widgets::fmt_num;
use crate::inspector_2d_actions::{object_locked, rebase_anchor_preset};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_scene::{CanvasComponentEdit as Edit, RectTransform};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const MATCH: &str = "RectQuickMatchBtn";
pub(crate) const CENTER: &str = "RectQuickCenterBtn";
pub(crate) const RESET: &str = "RectQuickResetBtn";
pub(crate) const RAW: &str = "RectQuickRawBtn";
pub(crate) const COPY: &str = "RectQuickCopyBtn";
pub(crate) const PASTE: &str = "RectQuickPasteBtn";

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId) {
    let entity = state.active_inspected_entity();
    let editable = !state.is_playing
        && !state.is_paused
        && state.inspected_entities().iter().all(|&e| !object_locked(state, &app.world, e) && driven_parent(app, e).is_none());
    let has_clip = state.canvas_controls.rect_clipboard.is_some();
    let raw = state.canvas_controls.rect_raw_mode;

    let bar = tree.spawn("RectQuickBar", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row,
        align_items: Some(Align::Center),
        gap: 3.0,
        height: Some(22.0),
        flex_shrink: 0.0,
        ..Default::default()
    });
    for (id, label, active, enabled) in [
        (MATCH, "Match", false, editable),
        (CENTER, "Center", false, editable),
        (RESET, "Reset", false, editable),
        (RAW, "Raw", raw, true),
        (COPY, "Copy", false, entity.is_some()),
        (PASTE, "Paste", false, editable && has_clip),
    ] {
        let btn = kit::text_btn(tree, state, id, None, label, false, 20.0, false, active, if enabled { pk::TEXT } else { pk::MUTED });
        let style = tree.get(btn).unwrap().style;
        tree.set_style(btn, UiStyle {
            flex_shrink: 0.0,
            padding: 3.0,
            fill_color: if active {
                pk::PINK
            } else if enabled && state.hovered == id {
                pk::HOVER
            } else {
                pk::INPUT
            },
            text_color: if active {
                pk::WHITE
            } else if enabled {
                pk::TEXT
            } else {
                pk::MUTED
            },
            hit_test_transparent: !enabled,
            ..style
        });
        tree.add_child(bar, btn);
    }
    tree.add_child(body, bar);

    if let Some(e) = entity && let Some(text) = actual_size_text(app, state, e) {
        let readout = kit::text(tree, "RectActualSize", &text, 10.5, pk::MUTED, FontKind::Mono, None);
        tree.add_child(body, readout);
    }
}

pub(crate) fn actual_size_text(app: &App, state: &EditorState, entity: Entity) -> Option<String> {
    let size = state.canvas_controls.frame.borrow().as_ref()
        .and_then(|frame| frame.node(entity))
        .map(|node| node.local_rect.size().to_array())
        .or_else(|| {
            app.world.get_resource::<me_ui_bridge::CanvasRuntime>()
                .and_then(|rt| rt.frame().node(entity))
                .map(|node| node.local_rect.size().to_array())
        })?;
    if !size[0].is_finite() || !size[1].is_finite() { return None; }
    Some(format!("Actual: {}×{} px", fmt_num(size[0]), fmt_num(size[1])))
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, MATCH | CENTER | RESET | RAW | COPY | PASTE) { return false; }
    if name == RAW {
        state.canvas_controls.rect_raw_mode = !state.canvas_controls.rect_raw_mode;
        return true;
    }
    let Some(entity) = state.active_inspected_entity() else { return true; };
    if name == COPY {
        if let Some(rect) = app.world.get::<RectTransform>(entity).copied() {
            state.canvas_controls.rect_clipboard = Some(rect);
        }
        return true;
    }
    if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) || driven_parent(app, entity).is_some() {
        return true;
    }
    if state.inspected_entities().len() > 1 {
        let clip = state.canvas_controls.rect_clipboard;
        super::selection::apply(state, app, "RectAnchorPresetBtn", |a, e| {
            let original = *a.world.get::<RectTransform>(e)?;
            compute_quick_rect(name, a, e, original, clip).map(|r| Edit::Rect(Some(r)))
        });
        return true;
    }
    let Some(original) = app.world.get::<RectTransform>(entity).copied() else { return true; };
    let clip = state.canvas_controls.rect_clipboard;
    let Some(next) = compute_quick_rect(name, app, entity, original, clip) else { return true; };
    if next != original {
        let label = match name {
            MATCH => "Rect Match Parent",
            CENTER => "Rect Center",
            RESET => "Reset Rect Transform",
            _ => "Paste Rect Transform",
        };
        edit_components(state, app, entity, label, [Edit::Rect(Some(next))]);
    }
    true
}

fn compute_quick_rect(name: &str, app: &App, entity: Entity, original: RectTransform, clip: Option<RectTransform>) -> Option<RectTransform> {
    if !allows_rect_field(app, entity, "RectAnchorPresetBtn") { return None; }
    match name {
        MATCH => Some(RectTransform {
            anchor_min: [0.0, 0.0],
            anchor_max: [1.0, 1.0],
            anchored_position: [0.0, 0.0],
            size_delta: [0.0, 0.0],
            ..original
        }),
        CENTER => {
            let anchored = RectTransform { anchor_min: [0.5, 0.5], anchor_max: [0.5, 0.5], ..original };
            let mut next = rebase_anchor_preset(app, entity, original, anchored).unwrap_or(anchored);
            next.anchored_position = [0.0, 0.0];
            Some(next)
        }
        RESET => Some(RectTransform::default()),
        PASTE => clip,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::EditorState;
    use me_ecs::LocalTransform;
    use me_scene::{TransactionLog, UiCanvas};

    fn setup() -> (App, EditorState, Entity, Entity) {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let canvas = app.world.spawn((
            LocalTransform::IDENTITY,
            crate::canvas_ops::stretch_rect(),
            UiCanvas::default(),
        )).id();
        let child = app.world.spawn((
            LocalTransform::IDENTITY,
            me_ecs::ParentEntity(canvas),
            RectTransform {
                anchor_min: [0.0, 0.0],
                anchor_max: [0.0, 0.0],
                pivot: [0.5, 0.5],
                anchored_position: [120.0, 80.0],
                size_delta: [200.0, 60.0],
                rotation_degrees: 0.0,
            },
        )).id();
        state.select_entity(Some(child), &app);
        (app, state, canvas, child)
    }

    #[test]
    fn quick_actions_match_center_reset_raw_and_clipboard_undo() {
        let (mut app, mut state, _canvas, child) = setup();
        let original = *app.world.get::<RectTransform>(child).unwrap();
        let tx0 = app.world.resource::<TransactionLog>().undo_len();

        assert!(command(COPY, &mut state, &mut app));
        assert_eq!(state.canvas_controls.rect_clipboard, Some(original));

        assert!(command(RAW, &mut state, &mut app));
        assert!(state.canvas_controls.rect_raw_mode);

        assert!(command(MATCH, &mut state, &mut app));
        let matched = *app.world.get::<RectTransform>(child).unwrap();
        assert_eq!(matched.anchor_min, [0.0, 0.0]);
        assert_eq!(matched.anchor_max, [1.0, 1.0]);
        assert_eq!(matched.anchored_position, [0.0, 0.0]);
        assert_eq!(matched.size_delta, [0.0, 0.0]);

        assert!(command(CENTER, &mut state, &mut app));
        let centered = *app.world.get::<RectTransform>(child).unwrap();
        assert_eq!(centered.anchor_min, [0.5, 0.5]);
        assert_eq!(centered.anchor_max, [0.5, 0.5]);
        assert_eq!(centered.anchored_position, [0.0, 0.0]);

        assert!(command(RESET, &mut state, &mut app));
        assert_eq!(*app.world.get::<RectTransform>(child).unwrap(), RectTransform::default());

        assert!(command(PASTE, &mut state, &mut app));
        assert_eq!(*app.world.get::<RectTransform>(child).unwrap(), original);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), tx0 + 4);

        state.undo(&mut app).unwrap();
        assert_eq!(*app.world.get::<RectTransform>(child).unwrap(), RectTransform::default());
    }

    #[test]
    fn anchor_preset_shift_preserves_visual_rect_in_single_and_multi_select() {
        let (mut app, mut state, canvas, a) = setup();
        let b = app.world.spawn((
            LocalTransform::IDENTITY,
            me_ecs::ParentEntity(canvas),
            RectTransform {
                anchor_min: [0.0, 0.0],
                anchor_max: [0.0, 0.0],
                pivot: [0.0, 0.0],
                anchored_position: [300.0, 200.0],
                size_delta: [100.0, 80.0],
                rotation_degrees: 0.0,
            },
        )).id();
        let vp = me_ui::rect_layout::CanvasViewport::from_target(1920, 1080, 1.0);
        let parent_rect = crate::inspector_2d::inspector_parent_rect(&app.world, a, vp).unwrap();
        let before_a = me_ui_bridge::rect_spec(app.world.get::<RectTransform>(a).unwrap()).solve(parent_rect);
        let before_b = me_ui_bridge::rect_spec(app.world.get::<RectTransform>(b).unwrap()).solve(parent_rect);

        // Multi-select Shift + Middle Center preset (index 3)
        state.select_entities(crate::selection::Selection::group(vec![a, b]), &app);
        state.canvas_pick_modifiers = [true, false];
        crate::inspector_2d::selection::preset(&mut state, &mut app, 3);
        let after_a = me_ui_bridge::rect_spec(app.world.get::<RectTransform>(a).unwrap()).solve(parent_rect);
        let after_b = me_ui_bridge::rect_spec(app.world.get::<RectTransform>(b).unwrap()).solve(parent_rect);
        assert!((after_a.min[0] - before_a.min[0]).abs() < 0.01 && (after_a.max[0] - before_a.max[0]).abs() < 0.01);
        assert!((after_b.min[1] - before_b.min[1]).abs() < 0.01 && (after_b.max[1] - before_b.max[1]).abs() < 0.01);
        assert_eq!(app.world.get::<RectTransform>(a).unwrap().pivot, [0.5, 0.5]);
        assert_eq!(app.world.get::<RectTransform>(b).unwrap().pivot, [0.5, 0.5]);
    }
}
