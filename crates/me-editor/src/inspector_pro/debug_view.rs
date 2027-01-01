//! Unity Debug Mode read-only Inspector diagnostics view.
//!
//! Renders ECS identity, hierarchy links, raw local/world transforms (including
//! quaternions), and structured key/value dumps of attached built-in components.

use crate::inspector_style as style;
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, quat_to_euler_deg};
use me_app::App;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, SceneLayer, SceneRecordId, SceneStatic, WorldTransform};
use me_physics::{Collider2D, Collider3D, RigidBody2D, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use me_scene::{
    PrefabInstanceNode, RectTransform, SceneTag, ScrollRect, UiButton, UiCanvas, UiImage,
    UiProgressBar, UiText,
};
use me_script::ScriptComponents;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

/// Build the Unity Debug Mode Inspector view for `entity` inside `content`.
#[cfg(test)]
pub fn build_debug_inspector(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    content: UiNodeId,
    entity: Entity,
    width: f32,
) {
    build_debug_inspector_filtered(tree, app, state, content, entity, width, "");
}

/// Build the Unity Debug Mode Inspector view filtered by `filter_query`
/// (case-insensitive multi-word AND match across section titles, keys, and values).
pub fn build_debug_inspector_filtered(
    tree: &mut UiTree,
    _app: &App,
    _state: &EditorState,
    content: UiNodeId,
    entity: Entity,
    width: f32,
    filter_query: &str,
) {
    let words: Vec<String> = filter_query
        .split_whitespace()
        .map(|w| w.to_ascii_lowercase())
        .collect();
    let app = _app;
    if app.world.get_entity(entity).is_err() {
        let msg = kit::text(tree, "DebugInsp_Missing", "Entity no longer exists.", 11.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(content, msg);
        return;
    }

    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    sections.push(collect_identity(app, entity));
    if let Some(tr_sec) = collect_transforms(app, entity) {
        sections.push(tr_sec);
    }
    collect_components(app, entity, &mut sections);

    let key_w = (width * 0.42).clamp(88.0, 160.0);
    let mut rendered = 0usize;
    for (sec_idx, (title, rows)) in sections.into_iter().enumerate() {
        let matched_rows: Vec<(String, String)> = if words.is_empty() {
            rows
        } else {
            let title_lc = title.to_ascii_lowercase();
            rows.into_iter()
                .filter(|(k, v)| {
                    let k_lc = k.to_ascii_lowercase();
                    let v_lc = v.to_ascii_lowercase();
                    words.iter().all(|w| title_lc.contains(w) || k_lc.contains(w) || v_lc.contains(w))
                })
                .collect()
        };
        if matched_rows.is_empty() {
            continue;
        }
        rendered += 1;
        render_debug_section(tree, content, sec_idx, &title, &matched_rows, key_w);
    }

    if rendered == 0 {
        let empty = kit::text(
            tree,
            "DebugInsp_NoMatch",
            "No debug fields match the filter.",
            11.5,
            pk::MUTED,
            FontKind::Sans,
            None,
        );
        tree.add_child(content, empty);
    }
}

fn render_debug_section(
    tree: &mut UiTree,
    content: UiNodeId,
    sec_idx: usize,
    title: &str,
    rows: &[(String, String)],
    key_w: f32,
) {
    let sep = kit::hline(tree, format!("DebugSec_{sec_idx}::top"));
    tree.get_mut(sep).unwrap().style.fill_color = style::EDGE;
    tree.add_child(content, sep);

    let header = tree.spawn(
        format!("DebugSec_{sec_idx}"),
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            height: Some(style::GROUP_H),
            pad: Some([8.0, 0.0, 8.0, 0.0]),
            align_items: Some(Align::Center),
            fill_color: style::HEADER,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let lbl = kit::text_grow(tree, format!("DebugSec_{sec_idx}::lbl"), title, 11.5, pk::ACCENT, FontKind::SansSemibold);
    tree.add_child(header, lbl);
    tree.add_child(content, header);

    let body = tree.spawn(
        format!("DebugSec_{sec_idx}_Body"),
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            gap: 2.0,
            pad: Some([10.0, 4.0, 8.0, 6.0]),
            fill_color: style::SURFACE,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    for (row_idx, (k, v)) in rows.iter().enumerate() {
        let row = tree.spawn(
            format!("DebugSec_{sec_idx}_Row_{row_idx}"),
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Row,
                height: Some(18.0),
                gap: 6.0,
                align_items: Some(Align::Center),
                fill_color: if row_idx % 2 == 1 { style::GROUP } else { pk::CLEAR },
                pad: Some([4.0, 1.0, 4.0, 1.0]),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let key_node = kit::text(tree, format!("DebugSec_{sec_idx}_Row_{row_idx}::k"), k, 10.5, pk::MUTED, FontKind::Sans, Some(key_w));
        let val_node = kit::text_grow(tree, format!("DebugSec_{sec_idx}_Row_{row_idx}::v"), v, 10.5, pk::HI, FontKind::Mono);
        tree.add_child(row, key_node);
        tree.add_child(row, val_node);
        tree.add_child(body, row);
    }
    tree.add_child(content, body);
}

fn collect_identity(app: &App, entity: Entity) -> (String, Vec<(String, String)>) {
    let world = &app.world;
    let bits = entity.to_bits();
    let stable = world.get::<SceneRecordId>(entity).map_or_else(|| "None".into(), |id| id.0.to_string());
    let (arch_id, comp_count) = match world.get_entity(entity) {
        Ok(er) => {
            let arch = er.archetype();
            (arch.id().index().to_string(), arch.component_count().to_string())
        }
        Err(_) => ("N/A".into(), "0".into()),
    };
    let parent = world
        .get::<ParentEntity>(entity)
        .map_or_else(|| "None".into(), |p| format!("{} (gen {})", p.0.index(), p.0.generation()));
    let child_count = world
        .archetypes()
        .iter()
        .flat_map(|a| a.entities())
        .filter(|e| world.get::<ParentEntity>(e.id()).is_some_and(|p| p.0 == entity))
        .count();
    let active = world.get::<SceneActive>(entity).is_none_or(|a| a.0);
    let is_static = world.get::<SceneStatic>(entity).is_some_and(|s| s.0);
    let tag = world.get::<SceneTag>(entity).map_or("Untagged", |t| t.0.as_str()).to_owned();
    let layer = world.get::<SceneLayer>(entity).map_or(0, |l| l.0);

    let rows = vec![
        ("Entity Index".into(), entity.index().to_string()),
        ("Generation".into(), entity.generation().to_string()),
        ("Raw Bits".into(), format!("0x{bits:016X} ({bits})")),
        ("StableId".into(), stable),
        ("Archetype ID".into(), arch_id),
        ("Component Count".into(), comp_count),
        ("Parent Entity".into(), parent),
        ("Child Count".into(), child_count.to_string()),
        ("Scene Active".into(), active.to_string()),
        ("Scene Static".into(), is_static.to_string()),
        ("Tag".into(), tag),
        ("Layer".into(), layer.to_string()),
    ];
    ("ECS Identity & Hierarchy".into(), rows)
}

fn collect_transforms(app: &App, entity: Entity) -> Option<(String, Vec<(String, String)>)> {
    let local = app.world.get::<LocalTransform>(entity);
    let world = app.world.get::<WorldTransform>(entity);
    if local.is_none() && world.is_none() {
        return None;
    }
    let mut rows = Vec::new();
    if let Some(l) = local {
        let euler = quat_to_euler_deg(l.rotation);
        rows.push(("Local Position".into(), fmt_v3(l.translation)));
        rows.push(("Local Rotation (Quat)".into(), fmt_q(l.rotation)));
        rows.push(("Local Rotation (Euler)".into(), fmt_v3(euler)));
        rows.push(("Local Scale".into(), fmt_v3(l.scale)));
    }
    if let Some(w) = world {
        let mat = Mat4::from_cols_array(&w.matrix);
        if mat.is_finite() && mat.determinant().abs() > 1e-12 {
            let (ws, wr, wt) = mat.to_scale_rotation_translation();
            rows.push(("World Position".into(), fmt_v3(wt.to_array())));
            rows.push(("World Rotation (Quat)".into(), fmt_q(wr.to_array())));
            rows.push(("World Scale".into(), fmt_v3(ws.to_array())));
        } else {
            let wt = mat.w_axis.truncate();
            let ws = Vec3::new(
                mat.x_axis.truncate().length(),
                mat.y_axis.truncate().length(),
                mat.z_axis.truncate().length(),
            );
            rows.push(("World Position".into(), fmt_v3(wt.to_array())));
            rows.push(("World Rotation (Quat)".into(), "Singular".into()));
            rows.push(("World Scale".into(), fmt_v3(ws.to_array())));
        }
    } else {
        let _ = (Quat::IDENTITY, Vec3::ZERO);
    }
    Some(("Transform Internals".into(), rows))
}

fn collect_components(app: &App, entity: Entity, out: &mut Vec<(String, Vec<(String, String)>)>) {
    let w = &app.world;
    if let Some(mr) = w.get::<MeshRenderer>(entity) {
        out.push(("MeshRenderer".into(), vec![
            ("mesh_id".into(), mr.mesh_id.to_string()),
            ("enabled".into(), mr.enabled.to_string()),
            ("base_color".into(), fmt_v4(mr.base_color)),
            ("metallic".into(), format!("{:.3}", mr.metallic)),
            ("roughness".into(), format!("{:.3}", mr.roughness)),
            ("shading_model".into(), mr.shading_model.to_string()),
            ("alpha_cutoff".into(), format!("{:.3}", mr.alpha_cutoff)),
            ("double_sided".into(), mr.double_sided.to_string()),
            ("transparent".into(), mr.transparent.to_string()),
        ]));
    }
    if let Some(cam) = w.get::<Camera3D>(entity) {
        out.push(("Camera3D".into(), vec![
            ("active".into(), cam.active.to_string()),
            ("projection".into(), format!("{:?}", cam.projection)),
            ("fov_y_degrees".into(), format!("{:.2}", cam.fov_y_degrees)),
            ("ortho_size".into(), format!("{:.3}", cam.orthographic_size)),
            ("near / far".into(), format!("{:.3} / {:.3}", cam.near, cam.far)),
            ("clear_color".into(), fmt_v4(cam.clear_color)),
        ]));
    }
    if let Some(dl) = w.get::<DirectionalLight>(entity) {
        out.push(("DirectionalLight".into(), vec![
            ("color".into(), fmt_v3(dl.color)),
            ("intensity".into(), format!("{:.3}", dl.intensity)),
            ("cast_shadows".into(), dl.cast_shadows.to_string()),
        ]));
    }
    if let Some(pl) = w.get::<PointLight>(entity) {
        out.push(("PointLight".into(), vec![
            ("color".into(), fmt_v3(pl.color)),
            ("intensity".into(), format!("{:.3}", pl.intensity)),
            ("range".into(), format!("{:.3}", pl.range)),
        ]));
    }
    if let Some(sl) = w.get::<SpotLight>(entity) {
        out.push(("SpotLight".into(), vec![
            ("enabled".into(), sl.enabled.to_string()),
            ("color".into(), fmt_v3(sl.color)),
            ("intensity".into(), format!("{:.3}", sl.intensity)),
            ("range".into(), format!("{:.3}", sl.range)),
            ("inner / outer deg".into(), format!("{:.1} / {:.1}", sl.inner_angle_deg, sl.outer_angle_deg)),
            ("cast_shadows".into(), sl.cast_shadows.to_string()),
        ]));
    }
    if let Some(rb) = w.get::<RigidBody3D>(entity) {
        out.push(("RigidBody3D".into(), vec![
            ("enabled".into(), rb.enabled.to_string()),
            ("kind".into(), format!("{:?}", rb.kind)),
            ("gravity_scale".into(), format!("{:.3}", rb.gravity_scale)),
            ("linear_velocity".into(), fmt_v3(rb.linear_velocity)),
            ("angular_velocity".into(), fmt_v3(rb.angular_velocity)),
            ("ccd_enabled".into(), rb.ccd_enabled.to_string()),
        ]));
    }
    if let Some(col) = w.get::<Collider3D>(entity) {
        out.push(("Collider3D".into(), vec![
            ("enabled".into(), col.enabled.to_string()),
            ("shape".into(), format!("{:?}", col.shape)),
            ("offset".into(), fmt_v3(col.offset)),
            ("friction / restitution".into(), format!("{:.3} / {:.3}", col.friction, col.restitution)),
            ("is_sensor".into(), col.is_sensor.to_string()),
            ("collision_mask".into(), format!("0x{:08X}", col.collision_mask)),
        ]));
    }
    if let Some(rb) = w.get::<RigidBody2D>(entity) {
        out.push(("RigidBody2D".into(), vec![
            ("enabled".into(), rb.enabled.to_string()),
            ("kind".into(), format!("{:?}", rb.kind)),
            ("gravity_scale".into(), format!("{:.3}", rb.gravity_scale)),
            ("linear_velocity".into(), format!("[{:.3}, {:.3}]", rb.linear_velocity[0], rb.linear_velocity[1])),
            ("angular_velocity".into(), format!("{:.3}", rb.angular_velocity)),
        ]));
    }
    if let Some(col) = w.get::<Collider2D>(entity) {
        out.push(("Collider2D".into(), vec![
            ("enabled".into(), col.enabled.to_string()),
            ("shape".into(), format!("{:?}", col.shape)),
            ("offset".into(), format!("[{:.3}, {:.3}]", col.offset[0], col.offset[1])),
            ("is_sensor".into(), col.is_sensor.to_string()),
            ("collision_mask".into(), format!("0x{:08X}", col.collision_mask)),
        ]));
    }
    if let Some(a) = w.get::<me_audio::AudioSource>(entity) {
        out.push(("AudioSource".into(), vec![
            ("bus".into(), format!("{:?}", a.bus)),
            ("volume".into(), format!("{:.3}", a.volume)),
            ("pitch".into(), format!("{:.3}", a.pitch)),
            ("looping".into(), a.looping.to_string()),
            ("spatial".into(), a.spatial.to_string()),
            ("min / max dist".into(), format!("{:.2} / {:.2}", a.min_distance, a.max_distance)),
        ]));
    }
    if let Some(c) = w.get::<UiCanvas>(entity) {
        out.push(("UiCanvas".into(), vec![
            ("render_mode".into(), format!("{:?}", c.render_mode)),
            ("sorting_order".into(), c.sorting_order.to_string()),
            ("pixel_perfect".into(), c.pixel_perfect.to_string()),
            ("plane_distance".into(), format!("{:.3}", c.plane_distance)),
        ]));
    }
    if let Some(r) = w.get::<RectTransform>(entity) {
        out.push(("RectTransform".into(), vec![
            ("anchor_min / max".into(), format!("[{:.2},{:.2}] / [{:.2},{:.2}]", r.anchor_min[0], r.anchor_min[1], r.anchor_max[0], r.anchor_max[1])),
            ("pivot".into(), format!("[{:.2}, {:.2}]", r.pivot[0], r.pivot[1])),
            ("anchored_position".into(), format!("[{:.2}, {:.2}]", r.anchored_position[0], r.anchored_position[1])),
            ("size_delta".into(), format!("[{:.2}, {:.2}]", r.size_delta[0], r.size_delta[1])),
            ("rotation_degrees".into(), format!("{:.2}", r.rotation_degrees)),
        ]));
    }
    if let Some(img) = w.get::<UiImage>(entity) {
        out.push(("UiImage".into(), vec![
            ("sprite_path".into(), img.sprite_path.clone()),
            ("color".into(), fmt_v4(img.color)),
            ("flip_x / flip_y".into(), format!("{} / {}", img.flip_x, img.flip_y)),
            ("raycast_target".into(), img.raycast_target.to_string()),
        ]));
    }
    if let Some(t) = w.get::<UiText>(entity) {
        out.push(("UiText".into(), vec![
            ("font_size".into(), format!("{:.2}", t.font_size)),
            ("color".into(), fmt_v4(t.color)),
            ("wrap".into(), t.wrap.to_string()),
            ("rich_text".into(), t.rich_text.to_string()),
        ]));
    }
    if let Some(b) = w.get::<UiButton>(entity) {
        out.push(("UiButton".into(), vec![
            ("interactable".into(), b.interactable.to_string()),
            ("transition".into(), format!("{:?}", b.transition)),
            ("extra_clicks".into(), b.extra_clicks.len().to_string()),
        ]));
    }
    if let Some(pb) = w.get::<UiProgressBar>(entity) {
        out.push(("UiProgressBar".into(), vec![
            ("enabled".into(), pb.enabled.to_string()),
            ("value".into(), format!("{:.3} [{:.2}..{:.2}]", pb.value, pb.min_value, pb.max_value)),
            ("direction".into(), format!("{:?}", pb.direction)),
        ]));
    }
    if let Some(sr) = w.get::<ScrollRect>(entity) {
        out.push(("ScrollRect".into(), vec![
            ("enabled".into(), sr.enabled.to_string()),
            ("axes H/V".into(), format!("{} / {}", sr.horizontal, sr.vertical)),
            ("normalized_pos".into(), format!("[{:.3}, {:.3}]", sr.normalized_position[0], sr.normalized_position[1])),
        ]));
    }
    if let Some(p) = w.get::<PrefabInstanceNode>(entity) {
        let keys: Vec<String> = p.overridden_fields.iter().cloned().collect();
        out.push(("PrefabInstanceNode".into(), vec![
            ("source_guid".into(), p.source.guid.map_or_else(|| "None".into(), |g| format!("{g:?}"))),
            ("source_path".into(), p.source.path.clone()),
            ("override_count".into(), p.overridden_fields.len().to_string()),
            ("override_keys".into(), if keys.is_empty() { "None".into() } else { keys.join(", ") }),
        ]));
    }
    if let Some(sc) = w.get::<ScriptComponents>(entity) {
        let paths: Vec<&str> = sc.slots.iter().map(|s| s.script_path.as_str()).collect();
        let field_count: usize = sc.slots.iter().map(|s| s.fields.len()).sum();
        out.push(("ScriptSlots".into(), vec![
            ("slot_count".into(), sc.slots.len().to_string()),
            ("field_count".into(), field_count.to_string()),
            ("paths".into(), if paths.is_empty() { "None".into() } else { paths.join(", ") }),
        ]));
    }
}

fn fmt_v3(v: [f32; 3]) -> String {
    format!("({:.4}, {:.4}, {:.4})", v[0], v[1], v[2])
}

fn fmt_v4(v: [f32; 4]) -> String {
    format!("({:.3}, {:.3}, {:.3}, {:.3})", v[0], v[1], v[2], v[3])
}

fn fmt_q(q: [f32; 4]) -> String {
    format!("({:.4}, {:.4}, {:.4}, {:.4})", q[0], q[1], q[2], q[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect_labels(tree: &UiTree, root: UiNodeId) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(node) = tree.get(id) else { continue };
            if let WidgetKind::Label { text, .. } = &node.kind {
                out.push(text.clone());
            }
            for &c in node.children.iter().rev() {
                stack.push(c);
            }
        }
        out
    }

    #[test]
    fn debug_inspector_shows_ecs_metadata_quaternion_and_filters() {
        let mut app = App::new();
        let state = EditorState::default();
        let parent = app.world.spawn(LocalTransform::IDENTITY).id();
        let q = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let entity = app.world.spawn((
            SceneRecordId(42),
            SceneActive(true),
            SceneStatic(true),
            SceneTag("Player".into()),
            SceneLayer(3),
            ParentEntity(parent),
            LocalTransform::from_trs(Vec3::new(1.0, 2.0, 3.0), q, Vec3::ONE),
            WorldTransform::from_affine(LocalTransform::from_trs(Vec3::new(1.0, 2.0, 3.0), q, Vec3::ONE).to_affine()),
            PointLight::default(),
            Camera3D::default(),
        )).id();

        let mut tree = UiTree::new();
        let content = tree.spawn("Content", WidgetKind::Panel, UiStyle::default());
        build_debug_inspector(&mut tree, &app, &state, content, entity, 320.0);
        let labels = collect_labels(&tree, content);
        assert!(labels.iter().any(|l| l == "ECS Identity & Hierarchy"));
        assert!(labels.iter().any(|l| l == "42"));
        assert!(labels.iter().any(|l| l == "Player"));
        assert!(labels.iter().any(|l| l == "Local Rotation (Quat)"));
        assert!(labels.iter().any(|l| l.contains("0.7071")));
        assert!(labels.iter().any(|l| l == "PointLight"));
        assert!(labels.iter().any(|l| l == "Camera3D"));

        let mut filtered = UiTree::new();
        let content2 = filtered.spawn("Content", WidgetKind::Panel, UiStyle::default());
        build_debug_inspector_filtered(&mut filtered, &app, &state, content2, entity, 320.0, "local quat");
        let f_labels = collect_labels(&filtered, content2);
        assert!(f_labels.iter().any(|l| l == "Local Rotation (Quat)"));
        assert!(!f_labels.iter().any(|l| l == "PointLight"));
    }

    #[test]
    fn debug_inspector_handles_singular_zero_scale_without_panic() {
        let mut app = App::new();
        let state = EditorState::default();
        let local = LocalTransform::from_trs(Vec3::new(2.0, 3.0, 4.0), Quat::IDENTITY, Vec3::new(0.0, 1.0, 1.0));
        let entity = app.world.spawn((
            local,
            WorldTransform::from_affine(local.to_affine()),
        )).id();

        let mut tree = UiTree::new();
        let content = tree.spawn("Content", WidgetKind::Panel, UiStyle::default());
        build_debug_inspector(&mut tree, &app, &state, content, entity, 320.0);
        let labels = collect_labels(&tree, content);
        assert!(labels.iter().any(|l| l == "Singular"));
        assert!(labels.iter().any(|l| l == "(2.0000, 3.0000, 4.0000)"));
        assert!(labels.iter().any(|l| l == "(0.0000, 1.0000, 1.0000)"));
    }
}
