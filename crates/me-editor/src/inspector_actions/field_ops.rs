//! Universal per-field clipboard/reset operations and multi-select SortingGroup/Light2D helpers
//! for the Inspector (consumed by Wave 2B and Wave 3A context menus).

use super::{fields, light3d, multi_components::Value, physics, transforms, NumberEdit};
use crate::inspector_components::animator;
use crate::inspector_pro::field_menu::default_field_value;
use crate::state::{CompKind as Kind, EditorState};
use me_app::App;
use me_render::{Light2D, SortingGroup, SORTING_LAYERS_2D};
use me_scene::{SceneOp, TransactionBatch};

fn strip_field_prefix(field_id: &str) -> &str {
    field_id.strip_prefix("Scrub_").unwrap_or(field_id)
}

fn format_compact(v: f32) -> String {
    if v == 0.0 { return "0".into(); }
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_owned() }
}

/// Read the current display value of an Inspector field for Copy Value.
pub(crate) fn read_field_display_value(state: &EditorState, app: &App, field_id: &str) -> Option<String> {
    let bare = strip_field_prefix(field_id);
    if let Some(axis) = transforms::Axis::parse(bare) {
        let [r, c] = axis.indices();
        return transforms::common_in_space(state, app, state.inspector_pro.transform_world_space)?[r][c].map(format_compact);
    }
    if let Some(field) = light3d::shadow_number(bare) {
        return light3d::shadow_draft(state, app, field);
    }
    if let Some(number) = physics::Number::parse(bare) {
        let (val, _) = number.shared(state, app)?;
        return val.map(format_compact);
    }
    if let Some(param) = animator::number(bare) {
        return param.read(state, app);
    }
    if bare == "MultiSortingGroupOrder_Val" {
        return super::header::common(state, app, |a, e| a.world.get::<SortingGroup>(e).map(|g| g.order_in_layer)).flatten().map(|v| v.to_string());
    }
    if let Some(v) = fields::read(state, app, bare) {
        return Some(if fields::whole_number(bare) { format!("{}", v.round() as i64) } else { format_compact(v) });
    }
    let with_val = format!("{bare}_Val");
    fields::read(state, app, &with_val).map(|v| {
        if fields::whole_number(&with_val) { format!("{}", v.round() as i64) } else { format_compact(v) }
    })
}

/// Paste a numeric value or math/distribution expression into an Inspector field in one Undo batch.
pub(crate) fn paste_field_value(state: &mut EditorState, app: &mut App, field_id: &str, text: &str) -> bool {
    let bare = strip_field_prefix(field_id);
    let Some(edit) = NumberEdit::parse(text) else {
        state.status_message = format!("Invalid numeric expression: '{}'", text.trim());
        return false;
    };
    if let Some(axis) = transforms::Axis::parse(bare) {
        axis.apply(state, app, &edit);
        return true;
    }
    if let Some(field) = light3d::shadow_number(bare) {
        let Some(v) = edit.resolve(0.0) else { return false; };
        light3d::set_shadow_number(state, app, field, v);
        return true;
    }
    if let Some(number) = physics::Number::parse(bare) {
        number.commit(state, app, edit);
        return true;
    }
    if bare == "MultiSortingGroupOrder_Val" {
        return apply_multi_sorting_group_order(state, app, &edit);
    }
    if fields::supports(bare) {
        return fields::apply_number(state, app, bare, edit, false);
    }
    let with_val = format!("{bare}_Val");
    if fields::supports(&with_val) {
        return fields::apply_number(state, app, &with_val, edit, false);
    }
    false
}

/// Reset a standard Inspector field back to its Unity-style default value.
pub(crate) fn reset_field_to_default(state: &mut EditorState, app: &mut App, field_id: &str) -> bool {
    let default = default_field_value(field_id)
        .or_else(|| field_id.strip_suffix("_Val").and_then(default_field_value))
        .or_else(|| field_id.strip_prefix("Scrub_").and_then(default_field_value));
    let Some(default_val) = default else { return false; };
    paste_field_value(state, app, field_id, default_val)
}

/// Apply a shared `SortingGroup` `order_in_layer` edit across all inspected entities.
pub(crate) fn apply_multi_sorting_group_order(state: &mut EditorState, app: &mut App, edit: &NumberEdit) -> bool {
    let targets = state.inspected_entities().to_vec();
    if targets.is_empty() || state.is_playing { return false; }
    if targets.iter().any(|&e| state.locked_entities.contains(&e.to_bits()) || app.world.get::<SortingGroup>(e).is_none()) {
        return false;
    }
    let count = targets.len();
    let mut ops = Vec::with_capacity(count);
    for (index, &e) in targets.iter().enumerate() {
        let mut group = app.world.get::<SortingGroup>(e).unwrap().clone();
        let Some(next) = edit.resolve_for(group.order_in_layer as f32, index, count, e.to_bits()) else {
            state.status_message = "Order in Layer expression produced an invalid value".into();
            return false;
        };
        let order = next.round().clamp(i32::MIN as f32, i32::MAX as f32) as i32;
        if group.order_in_layer == order { continue; }
        group.order_in_layer = order;
        ops.push(SceneOp::UpdateSortingGroup { entity_bits: e.to_bits(), group });
    }
    if !ops.is_empty() {
        state.commit_tx(app, TransactionBatch { label: "Edit Sorting Group Order".into(), ops });
    }
    true
}

/// Handle `MultiSortingGroup*`, `MultiDecalBlend*`, and `MultiLight2D*` commands in multi-object Inspector.
pub(crate) fn handle_multi_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(mode) = match name {
        "MultiDecalBlendAlpha" => Some(me_render::DecalBlendMode::Alpha),
        "MultiDecalBlendMultiply" => Some(me_render::DecalBlendMode::Multiply),
        "MultiDecalBlendAdditive" => Some(me_render::DecalBlendMode::Additive),
        _ => None,
    } {
        fields::edit_selection(state, app, Kind::Decal, |v| {
            if let Value::Decal(decal) = v { decal.blend_mode = mode; }
        });
        return true;
    }
    match name {
        "MultiLight2DEnabled" => {
            let next = !state.inspected_entities().iter().all(|&e| app.world.get::<Light2D>(e).is_some_and(|l| l.enabled));
            fields::edit_selection(state, app, Kind::Light2D, |v| {
                if let Value::Light2D(l) = v { l.enabled = next; }
            });
            return true;
        }
        "MultiLight2DShadows" => {
            let next = !state.inspected_entities().iter().all(|&e| app.world.get::<Light2D>(e).is_some_and(|l| l.shadows_enabled));
            fields::edit_selection(state, app, Kind::Light2D, |v| {
                if let Value::Light2D(l) = v { l.shadows_enabled = next; }
            });
            return true;
        }
        "MultiSortingGroupEnabled" | "MultiSortingGroupSortAtRoot" => {
            let targets = state.inspected_entities().to_vec();
            if targets.is_empty() || targets.iter().any(|&e| state.locked_entities.contains(&e.to_bits()) || app.world.get::<SortingGroup>(e).is_none()) {
                return true;
            }
            let is_enabled = name == "MultiSortingGroupEnabled";
            let next = !targets.iter().all(|&e| {
                let g = app.world.get::<SortingGroup>(e).unwrap();
                if is_enabled { g.enabled } else { g.sort_at_root }
            });
            let mut ops = Vec::new();
            for e in targets {
                let mut g = app.world.get::<SortingGroup>(e).unwrap().clone();
                if is_enabled { if g.enabled == next { continue; } g.enabled = next; }
                else { if g.sort_at_root == next { continue; } g.sort_at_root = next; }
                ops.push(SceneOp::UpdateSortingGroup { entity_bits: e.to_bits(), group: g });
            }
            if !ops.is_empty() {
                state.commit_tx(app, TransactionBatch { label: "Edit Sorting Group".into(), ops });
            }
            return true;
        }
        "MultiSortingGroupOrderIncBtn" | "MultiSortingGroupOrderDecBtn" => {
            let step = if state.canvas_pick_modifiers[0] { 10 } else { 1 };
            let delta = if name.ends_with("DecBtn") { -step } else { step };
            let targets = state.inspected_entities().to_vec();
            if targets.is_empty() || targets.iter().any(|&e| state.locked_entities.contains(&e.to_bits()) || app.world.get::<SortingGroup>(e).is_none()) {
                return true;
            }
            let ops: Vec<_> = targets.into_iter().filter_map(|e| {
                let mut g = app.world.get::<SortingGroup>(e)?.clone();
                let next = g.order_in_layer.saturating_add(delta);
                if next == g.order_in_layer { return None; }
                g.order_in_layer = next;
                Some(SceneOp::UpdateSortingGroup { entity_bits: e.to_bits(), group: g })
            }).collect();
            if !ops.is_empty() {
                state.commit_tx(app, TransactionBatch { label: "Change Sorting Group Order".into(), ops });
            }
            return true;
        }
        _ => {}
    }
    if let Some(index) = name.strip_prefix("MultiSortingGroupLayer_").and_then(|s| s.parse::<usize>().ok())
        && let Some(&(layer_name, _)) = SORTING_LAYERS_2D.get(index)
    {
        let targets = state.inspected_entities().to_vec();
        if targets.is_empty() || targets.iter().any(|&e| state.locked_entities.contains(&e.to_bits()) || app.world.get::<SortingGroup>(e).is_none()) {
            return true;
        }
        let ops: Vec<_> = targets.into_iter().filter_map(|e| {
            let mut g = app.world.get::<SortingGroup>(e)?.clone();
            if g.sorting_layer == layer_name { return None; }
            g.sorting_layer = layer_name.into();
            Some(SceneOp::UpdateSortingGroup { entity_bits: e.to_bits(), group: g })
        }).collect();
        if !ops.is_empty() {
            state.commit_tx(app, TransactionBatch { label: "Change Sorting Group Layer".into(), ops });
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::Selection;
    use crate::state::{CompKind, EditorLayout, FocusedInput};
    use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
    use me_render::{DecalBlendMode, DecalProjector, MeshRenderer};
    use me_scene::TransactionLog;

    fn setup() -> (EditorState, App) {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_app(true);
        state.apply_layout(EditorLayout::Default);
        state.new_2d_scene(&mut app);
        (state, app)
    }

    fn spawn_obj(app: &mut App, tr: LocalTransform) -> me_ecs::Entity {
        app.world.spawn((tr, WorldTransform::IDENTITY)).id()
    }

    #[test]
    fn math_expr_and_linear_distribution_commit_in_one_undo_batch() {
        let (mut state, mut app) = setup();
        let ents: Vec<_> = (0..5).map(|_| spawn_obj(&mut app, LocalTransform::IDENTITY)).collect();
        state.select_entities(Selection::group(ents.clone()), &app);
        let h0 = app.world.resource::<TransactionLog>().undo_len();

        state.focused_input = FocusedInput::InspectorNumber;
        state.numeric_field = Some("Pos_X".into());
        state.numeric_draft = "L(0, 10)".into();
        crate::inspector_actions::commit_inspector_number(&mut state, &mut app);
        let xs: Vec<f32> = ents.iter().map(|&e| app.world.get::<LocalTransform>(e).unwrap().translation[0]).collect();
        assert_eq!(xs, vec![0.0, 2.5, 5.0, 7.5, 10.0]);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), h0 + 1);

        state.undo(&mut app).unwrap();
        assert!(ents.iter().all(|&e| app.world.get::<LocalTransform>(e).unwrap().translation[0] == 0.0));

        assert!(paste_field_value(&mut state, &mut app, "Scrub_Pos_Y", "10+5*2"));
        assert!(ents.iter().all(|&e| app.world.get::<LocalTransform>(e).unwrap().translation[1] == 20.0));
        assert!(paste_field_value(&mut state, &mut app, "Scrub_Pos_Y", "+= sqrt(16)"));
        assert!(ents.iter().all(|&e| app.world.get::<LocalTransform>(e).unwrap().translation[1] == 24.0));
        assert!(reset_field_to_default(&mut state, &mut app, "Scrub_Pos_Y"));
        assert!(ents.iter().all(|&e| app.world.get::<LocalTransform>(e).unwrap().translation[1] == 0.0));
    }

    #[test]
    fn scrub_modifiers_shift_alt_ctrl_and_planar_xy_preserve() {
        let (mut state, mut app) = setup();
        let e = spawn_obj(&mut app, LocalTransform::IDENTITY);
        state.select_entity(Some(e), &app);

        // Alt = 10x fast scrub
        let mut s = transforms::Scrub::begin(&mut state, &app, "Pos_X", 100.0, false).unwrap();
        assert!(s.preview_with_modifiers(&state, &mut app, 200.0, false, true, false));
        assert!((app.world.get::<LocalTransform>(e).unwrap().translation[0] - 20.0).abs() < 1e-4);
        s.restore(&mut app);

        // Shift (non-planar) = 0.1x precision scrub
        let mut s = transforms::Scrub::begin(&mut state, &app, "Pos_X", 100.0, false).unwrap();
        assert!(s.preview_with_modifiers(&state, &mut app, 200.0, true, false, false));
        assert!((app.world.get::<LocalTransform>(e).unwrap().translation[0] - 0.2).abs() < 1e-4);
        s.restore(&mut app);

        // Ctrl = snap to 1.0 (Pos), 15.0 (Rot), 0.25 (Scale)
        let mut s = transforms::Scrub::begin(&mut state, &app, "Pos_X", 100.0, false).unwrap();
        assert!(s.preview_with_modifiers(&state, &mut app, 130.0, false, false, true));
        assert_eq!(app.world.get::<LocalTransform>(e).unwrap().translation[0], 1.0);
        s.restore(&mut app);

        let mut s = transforms::Scrub::begin(&mut state, &app, "Rot_Y", 100.0, false).unwrap();
        assert!(s.preview_with_modifiers(&state, &mut app, 120.0, false, false, true));
        assert!((crate::state::quat_to_euler_deg(app.world.get::<LocalTransform>(e).unwrap().rotation)[1] - 15.0).abs() < 1e-2);
        s.restore(&mut app);

        // Planar XY preserve when uniform scale lock + shift at start on Scale_X
        state.uniform_scale_lock = true;
        app.world.get_mut::<LocalTransform>(e).unwrap().scale = [1.0, 1.0, 3.0];
        let mut s = transforms::Scrub::begin(&mut state, &app, "Scale_X", 100.0, true).unwrap();
        assert!(s.preview_with_modifiers(&state, &mut app, 150.0, true, false, false));
        let sc = app.world.get::<LocalTransform>(e).unwrap().scale;
        assert!((sc[0] - 2.0).abs() < 1e-4);
        assert!((sc[1] - 2.0).abs() < 1e-4);
        assert_eq!(sc[2], 3.0);
    }

    #[test]
    fn world_space_read_write_and_copy_paste_vector_roundtrip() {
        let (mut state, mut app) = setup();
        let parent = app.world.spawn((
            LocalTransform { translation: [10.0, 0.0, 0.0], ..LocalTransform::IDENTITY },
            WorldTransform::from_affine(me_base::Affine3A::from_translation(me_base::Vec3::new(10.0, 0.0, 0.0))),
        )).id();
        let child = app.world.spawn((
            ParentEntity(parent),
            LocalTransform { translation: [2.0, 3.0, 4.0], ..LocalTransform::IDENTITY },
            WorldTransform::from_affine(me_base::Affine3A::from_translation(me_base::Vec3::new(12.0, 3.0, 4.0))),
        )).id();
        state.select_entity(Some(child), &app);

        let local_vals = transforms::common_in_space(&state, &app, false).unwrap();
        let world_vals = transforms::common_in_space(&state, &app, true).unwrap();
        assert_eq!(local_vals[0], [Some(2.0), Some(3.0), Some(4.0)]);
        assert_eq!(world_vals[0], [Some(12.0), Some(3.0), Some(4.0)]);

        let axis = transforms::Axis::parse("Pos_X").unwrap();
        axis.apply_in_space(&mut state, &mut app, &NumberEdit::Set(25.0), true);
        assert!((app.world.get::<LocalTransform>(child).unwrap().translation[0] - 15.0).abs() < 1e-4);

        let copied = transforms::copy_transform_vector(&mut state, &app, 0).unwrap();
        assert_eq!(copied, "15, 3, 4");
        assert!(transforms::paste_transform_vector(&mut state, &mut app, 0, "[1, 2, 3]"));
        assert_eq!(app.world.get::<LocalTransform>(child).unwrap().translation, [1.0, 2.0, 3.0]);
        assert!(transforms::paste_transform_vector(&mut state, &mut app, 0, "4 5 6"));
        assert_eq!(app.world.get::<LocalTransform>(child).unwrap().translation, [4.0, 5.0, 6.0]);
        assert_eq!(read_field_display_value(&state, &app, "Scrub_Pos_X").as_deref(), Some("4"));
    }

    #[test]
    fn nav_surface_multi_select_and_stale_draft_and_mesh_target_regressions() {
        let (mut state, mut app) = setup();
        let a = spawn_obj(&mut app, LocalTransform::IDENTITY);
        let b = spawn_obj(&mut app, LocalTransform::IDENTITY);
        app.world.entity_mut(a).insert(me_scene::NavMeshSurface3D::default());
        app.world.entity_mut(b).insert(me_scene::NavMeshSurface3D::default());
        state.select_entities(Selection::group(vec![a, b]), &app);

        // Bug #1: NavSurface3D Reset/Remove must NOT mutate only the last entity in multi-selection
        state.context_comp = Some(CompKind::NavSurface3D);
        assert!(crate::inspector_actions::handle_inspector_command("CompCtx_Remove", &mut state, &mut app, None));
        assert!(app.world.get::<me_scene::NavMeshSurface3D>(a).is_some());
        assert!(app.world.get::<me_scene::NavMeshSurface3D>(b).is_some());
        assert!(state.status_message.contains("Multi-object"));

        // Bug #2: clear_stale_number_draft clears ghost draft after focus loss while keeping status_message
        state.focused_input = FocusedInput::InspectorNumber;
        state.numeric_field = Some("Slider_Roughness_Val".into());
        state.numeric_draft = "1/0".into();
        crate::inspector_actions::commit_inspector_number(&mut state, &mut app);
        assert!(state.status_message.contains("Invalid numeric expression"));
        state.focused_input = FocusedInput::None;
        crate::inspector_actions::clear_stale_number_draft(&mut state);
        assert_eq!(state.numeric_field, None);
        assert!(state.numeric_draft.is_empty());

        // Bug #3: target_mesh / has_mesh_target refuse non-mesh entities
        assert!(!crate::asset_db::material_inspector::has_mesh_target(&state, &app));
        assert!(crate::asset_db::material_inspector::target_mesh(&state, &app).is_none());
        app.world.entity_mut(a).insert(MeshRenderer::default());
        assert!(!crate::asset_db::material_inspector::has_mesh_target(&state, &app));
        app.world.entity_mut(b).insert(MeshRenderer::default());
        assert!(crate::asset_db::material_inspector::has_mesh_target(&state, &app));
    }

    #[test]
    fn multi_edit_decal_sorting_group_light2d_and_unsupported_banner() {
        let (mut state, mut app) = setup();
        let a = spawn_obj(&mut app, LocalTransform::IDENTITY);
        let b = spawn_obj(&mut app, LocalTransform::IDENTITY);
        app.world.entity_mut(a).insert((DecalProjector::default(), SortingGroup::default(), Light2D::default(), me_render::TrailRenderer2D::default()));
        app.world.entity_mut(b).insert((DecalProjector::default(), SortingGroup::default(), Light2D::default(), me_render::TrailRenderer2D::default()));
        state.select_entities(Selection::group(vec![a, b]), &app);

        // Decal Blend Mode + Sort Order editable in multi-select
        assert!(handle_multi_command("MultiDecalBlendAdditive", &mut state, &mut app));
        assert_eq!(app.world.get::<DecalProjector>(a).unwrap().blend_mode, DecalBlendMode::Additive);
        assert_eq!(app.world.get::<DecalProjector>(b).unwrap().blend_mode, DecalBlendMode::Additive);
        assert!(paste_field_value(&mut state, &mut app, "Slider_MultiDecalOrder_Val", "7"));
        assert_eq!(app.world.get::<DecalProjector>(a).unwrap().sort_order, 7);
        assert_eq!(app.world.get::<DecalProjector>(b).unwrap().sort_order, 7);

        // SortingGroup Order editable in multi-select
        assert!(paste_field_value(&mut state, &mut app, "MultiSortingGroupOrder_Val", "L(1, 5)"));
        assert_eq!(app.world.get::<SortingGroup>(a).unwrap().order_in_layer, 1);
        assert_eq!(app.world.get::<SortingGroup>(b).unwrap().order_in_layer, 5);
        assert!(handle_multi_command("MultiSortingGroupSortAtRoot", &mut state, &mut app));
        assert!(app.world.get::<SortingGroup>(a).unwrap().sort_at_root);
        assert!(app.world.get::<SortingGroup>(b).unwrap().sort_at_root);

        // Light2D editable in multi-select
        assert!(paste_field_value(&mut state, &mut app, "Slider_MultiLight2DIntensity_Val", "3.5"));
        assert_eq!(app.world.get::<Light2D>(a).unwrap().intensity, 3.5);
        assert_eq!(app.world.get::<Light2D>(b).unwrap().intensity, 3.5);
        assert!(handle_multi_command("MultiLight2DShadows", &mut state, &mut app));
        assert!(!app.world.get::<Light2D>(a).unwrap().shadows_enabled);
        assert!(!app.world.get::<Light2D>(b).unwrap().shadows_enabled);

        // Unsupported banner rendered when all targets share TrailRenderer2D
        let tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut app, &state, 1600.0, 1000.0);
        assert!(tree.iter().any(|(_, n)| n.name == "Fold_MultiUnsupported_TrailRenderer2D"));
        assert!(tree.iter().any(|(_, n)| n.name == "Fold_MultiUnsupported_TrailRenderer2D::msg"));
        assert!(tree.iter().any(|(_, n)| n.name == "Fold_SortingGroup"));
        assert!(tree.iter().any(|(_, n)| n.name == "Fold_Light2D"));
        assert!(crate::inspector_2d_actions::handle_command("Fold_SortingGroup", &mut state, &mut app));
        assert!(state.canvas_fields_folded.contains("Fold_SortingGroup"));
        let folded_tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut app, &state, 1600.0, 1000.0);
        assert!(folded_tree.iter().any(|(_, n)| n.name == "Fold_SortingGroup"));
        assert!(!folded_tree.iter().any(|(_, n)| n.name == "Fold_SortingGroupBody"));
        assert!(crate::inspector_2d_actions::handle_command("Fold_SortingGroup", &mut state, &mut app));
        assert!(!state.canvas_fields_folded.contains("Fold_SortingGroup"));
    }

    #[test]
    fn world_space_transform_edit_scrub_and_zero_scale_safety() {
        let (mut state, mut app) = setup();
        let parent_rot = crate::state::euler_deg_to_quat([0.0, 90.0, 0.0]);
        let parent_pos = me_base::Vec3::new(10.0, 2.0, -3.0);
        let parent_q = me_base::Quat::from_xyzw(parent_rot[0], parent_rot[1], parent_rot[2], parent_rot[3]);
        let parent_affine = me_base::Affine3A::from_scale_rotation_translation(me_base::Vec3::ONE, parent_q, parent_pos);
        let parent = app.world.spawn((
            LocalTransform { translation: parent_pos.to_array(), rotation: parent_rot, ..LocalTransform::IDENTITY },
            WorldTransform::from_affine(parent_affine),
        )).id();
        let child_local = LocalTransform { translation: [0.0, 0.0, 5.0], ..LocalTransform::IDENTITY };
        let child_world_pos = parent_affine.transform_point3(me_base::Vec3::from_array(child_local.translation));
        let child = app.world.spawn((
            ParentEntity(parent),
            child_local,
            WorldTransform::from_affine(me_base::Affine3A::from_scale_rotation_translation(me_base::Vec3::ONE, parent_q, child_world_pos)),
        )).id();
        state.select_entity(Some(child), &app);
        state.inspector_pro.transform_world_space = true;

        // Draft and copy read world position (~15, 2, -3), not local (0, 0, 5).
        crate::inspector_actions::begin_transform_edit(&mut state, &app, "Pos_X");
        assert!((state.numeric_draft.parse::<f32>().unwrap() - child_world_pos.x).abs() < 1e-3);
        assert!((read_field_display_value(&state, &app, "Scrub_Pos_X").unwrap().parse::<f32>().unwrap() - child_world_pos.x).abs() < 1e-3);

        // Typing World Position X = 20 updates LocalTransform so resulting world position matches 20.
        state.focused_input = FocusedInput::InspectorNumber;
        state.numeric_field = Some("Pos_X".into());
        state.numeric_draft = "20".into();
        crate::inspector_actions::commit_inspector_number(&mut state, &mut app);
        let next_local = *app.world.get::<LocalTransform>(child).unwrap();
        let next_world = parent_affine.transform_point3(me_base::Vec3::from_array(next_local.translation));
        assert!((next_world.x - 20.0).abs() < 1e-3);
        assert!((next_world.y - child_world_pos.y).abs() < 1e-3);
        assert!((next_world.z - child_world_pos.z).abs() < 1e-3);

        // Refresh child WorldTransform, then scrub World Position X in world space.
        *app.world.get_mut::<WorldTransform>(child).unwrap() = WorldTransform::from_affine(me_base::Affine3A::from_scale_rotation_translation(me_base::Vec3::ONE, parent_q, next_world));
        let mut s = transforms::Scrub::begin(&mut state, &app, "Pos_X", 100.0, false).unwrap();
        assert!(s.preview_with_modifiers(&state, &mut app, 200.0, false, false, false)); // +100px * 0.02 = +2.0 world X
        let scrubbed_local = *app.world.get::<LocalTransform>(child).unwrap();
        let scrubbed_world = parent_affine.transform_point3(me_base::Vec3::from_array(scrubbed_local.translation));
        assert!((scrubbed_world.x - 22.0).abs() < 1e-3);
        assert!((scrubbed_world.z - child_world_pos.z).abs() < 1e-3);
        s.finish_with_modifiers(&mut state, &mut app, 200.0, false, false, false);
        let committed_local = *app.world.get::<LocalTransform>(child).unwrap();
        let committed_world = parent_affine.transform_point3(me_base::Vec3::from_array(committed_local.translation));
        assert!((committed_world.x - 22.0).abs() < 1e-3);

        // Zero-scale child under translated+rotated parent: never panics and preserves accurate world position.
        let zlocal = LocalTransform { translation: [1.0, 2.0, 3.0], scale: [0.0, 1.0, 1.0], ..LocalTransform::IDENTITY };
        let zworld_pos = parent_affine.transform_point3(me_base::Vec3::from_array(zlocal.translation));
        let zchild = app.world.spawn((
            ParentEntity(parent),
            zlocal,
            WorldTransform::from_affine(me_base::Affine3A::from_scale_rotation_translation(
                me_base::Vec3::new(0.0, 1.0, 1.0),
                parent_q,
                zworld_pos,
            )),
        )).id();
        state.select_entity(Some(zchild), &app);
        let wr = transforms::common_in_space(&state, &app, true).unwrap();
        assert!((wr[0][0].unwrap() - zworld_pos.x).abs() < 1e-3);
        assert!((wr[0][1].unwrap() - zworld_pos.y).abs() < 1e-3);
        assert!((wr[0][2].unwrap() - zworld_pos.z).abs() < 1e-3);
        assert_eq!(wr[2][0], Some(0.0));
        assert!((wr[2][1].unwrap() - 1.0).abs() < 1e-5, "got {:?}", wr[2][1]);
        assert!((wr[2][2].unwrap() - 1.0).abs() < 1e-5, "got {:?}", wr[2][2]);

        let axis = transforms::Axis::parse("Pos_X").unwrap();
        axis.apply_in_space(&mut state, &mut app, &NumberEdit::Set(25.0), true);
        let znext = *app.world.get::<LocalTransform>(zchild).unwrap();
        let znext_world = parent_affine.transform_point3(me_base::Vec3::from_array(znext.translation));
        assert!((znext_world.x - 25.0).abs() < 1e-3);
        assert!((znext_world.y - zworld_pos.y).abs() < 1e-3);
        assert!((znext_world.z - zworld_pos.z).abs() < 1e-3);
        assert_eq!(znext.scale[0], 0.0);
        assert_eq!(znext.scale[1], 1.0);
        assert_eq!(znext.scale[2], 1.0);
    }
}
