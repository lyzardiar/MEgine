//! Searchable 3D rigid-body binding picker and Hierarchy drop routing.

use super::*;
use winit::keyboard::KeyCode;

pub(super) struct Picker { owner: Entity, kind: JointKind3D, index: usize, search: String }

impl Picker {
    pub(super) fn new(owner: Entity, kind: JointKind3D) -> Self { Self { owner, kind, index: 0, search: String::new() } }
}

impl JointUi { pub(in super::super) fn close_picker(&mut self) { self.picker = None; } }
pub(in super::super) fn picking(state: &EditorState) -> bool { state.physics_3d_ui.joints.picker.is_some() }

fn bodies(app: &App, owner: Entity, search: &str) -> Vec<Entity> {
    let Some(mut query) = app.world.try_query::<(Entity, &RigidBody3D, Option<&me_ecs::HierarchyOrder>)>() else { return Vec::new() };
    let mut bodies: Vec<_> = query.iter(&app.world).filter(|(entity, _, _)| valid_body(app, owner, *entity)).collect();
    bodies.sort_unstable_by_key(|(entity, _, order)| (order.map_or(u32::MAX, |order| order.0), entity.to_bits()));
    let search = search.trim().to_lowercase();
    bodies.into_iter().map(|(entity, _, _)| entity).filter(|&entity| search.is_empty()
        || app.world.get::<SceneName>(entity).is_some_and(|name| name.0.to_lowercase().contains(&search))
        || scene_record_id(&app.world, entity).is_some_and(|id| if let Some(id_text) = search.strip_prefix('#') { id.to_string() == id_text } else { id.to_string().contains(&search) })).collect()
}

fn valid_body(app: &App, owner: Entity, entity: Entity) -> bool {
    entity != owner && app.world.get::<RigidBody3D>(entity).is_some_and(|body| body.enabled) && EditorState::is_entity_active(app, entity)
}

pub(super) fn aligned_secondary_axis_b(world: &World, target: Entity, g: EffectiveJointGizmo3D, primary: [f32; 3]) -> [f32; 3] {
    if let (Some(origin), Some(sec_tip)) = (
        me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a),
        me_physics::joint_anchor_world_to_local_3d(world, target, g.world_anchor_a + g.world_frame_a * Vec3::Y),
    ) {
        let sec = (Vec3::from_array(sec_tip) - Vec3::from_array(origin)).normalize_or_zero().to_array();
        if me_physics::validate_configurable_axes(primary, sec) { return sec; }
    }
    let p = Vec3::from_array(primary).normalize_or_zero();
    let ref_axis = if p.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let ortho = p.cross(ref_axis).normalize_or_zero().to_array();
    if me_physics::validate_configurable_axes(primary, ortho) { ortho } else { [0.0, 1.0, 0.0] }
}

pub(in super::super) fn bind(app: &mut App, state: &mut EditorState, owner: Entity, kind: JointKind3D, target: Option<Entity>) {
    if state.is_playing || state.inspected_entity() != Some(owner) || target.is_some_and(|target| !valid_body(app, owner, target)) { return; }
    let Some(old) = Joint::read(&app.world, owner, kind) else { return };
    if target.is_some() && target == self::target(old.binding()) { return; }
    let mut next = old;
    *joint_field_mut!(&mut next, connected_body) = target.map_or(RuntimeBodyBinding::Unassigned, |entity| RuntimeBodyBinding::Entity { entity, stable_id: scene_record_id(&app.world, entity).unwrap_or(0) });
    let auto_distance = matches!(next, Joint::Distance(j) if j.auto_configure_distance)
        || matches!(next, Joint::Spring(j) if j.auto_configure_distance);
    if (next.auto() || auto_distance) && let Some(target_entity) = target {
        next.set(&mut app.world, owner);
        let geometry = effective_joint_gizmo_3d(&app.world, owner, kind);
        old.set(&mut app.world, owner);
        if let Some(g) = geometry.filter(|g| g.world_anchor_b.is_some()) {
            if next.auto() {
                next.set_anchor(true, g.local_anchor_b);
                match &mut next {
                    Joint::Fixed(j) => j.reference_rotation = g.reference_rotation,
                    Joint::Hinge(j) => { j.local_axis_b = g.local_axis_b; j.reference_angle_deg = g.reference_angle_deg; }
                    Joint::Prismatic(j) => { j.local_axis_b = g.local_axis_b; j.reference_angle_deg = g.reference_angle_deg; }
                    Joint::Configurable(j) => {
                        j.local_axis_b = g.local_axis_b;
                        j.local_secondary_axis_b = aligned_secondary_axis_b(&app.world, target_entity, g, j.local_axis_b);
                    }
                    Joint::Distance(_) | Joint::Spring(_) => {}
                }
            }
            if let Some(d) = g.target_distance {
                match &mut next {
                    Joint::Distance(j) if j.auto_configure_distance => j.distance = d,
                    Joint::Spring(j) if j.auto_configure_distance => j.rest_length = d,
                    _ => {}
                }
            }
        }
    }
    commit_joint(app, state, owner, old, next);
}

pub(in super::super) fn picker_press(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(picker) = state.physics_3d_ui.joints.picker.as_ref() else { return false };
    if matches!(name, "Popover_ConnectedBody3D" | "Joint3dBodySearch") { return true; }
    let (owner, kind) = (picker.owner, picker.kind);
    let target = name.strip_prefix("Joint3dBody_").and_then(|bits| bits.parse::<u64>().ok()).and_then(Entity::try_from_bits);
    if target.is_some() || name == "Joint3dBody_None" { bind(app, state, owner, kind, target); }
    state.close_menus();
    state.physics_3d_ui.keyboard_target = Some(format!("Btn_{}BodyPick", prefix(kind)));
    true
}

pub(in super::super) fn picker_key(code: Option<KeyCode>, text: Option<&str>, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    let Some(picker) = state.physics_3d_ui.joints.picker.as_mut() else { return false };
    let rows = bodies(app, picker.owner, &picker.search);
    picker.index = picker.index.min(rows.len());
    match code {
        Some(KeyCode::ArrowUp) => picker.index = picker.index.saturating_sub(1),
        Some(KeyCode::ArrowDown) => picker.index = (picker.index + 1).min(rows.len()),
        Some(KeyCode::Tab) => picker.index = (picker.index.min(rows.len()) + if reverse { rows.len() } else { 1 }) % (rows.len() + 1),
        Some(KeyCode::Enter) => {
            let name = picker.index.checked_sub(1).and_then(|i| rows.get(i)).map_or_else(|| "Joint3dBody_None".to_owned(), |entity| format!("Joint3dBody_{}", entity.to_bits()));
            picker_press(&name, state, app);
        }
        Some(KeyCode::Escape) => { picker_press("", state, app); }
        Some(KeyCode::Backspace) => { picker.search.pop(); picker.index = 0; }
        _ => if let Some(text) = text {
            picker.search.extend(text.chars().filter(|c| !c.is_control()).take(96usize.saturating_sub(picker.search.chars().count())));
            picker.index = 0;
        },
    }
    true
}

pub(in super::super) fn attach_picker(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, [width, height]: [f32; 2]) {
    let Some(Picker { owner, kind, index, search }) = state.physics_3d_ui.joints.picker.as_ref() else { return };
    let (owner, kind, index) = (*owner, *kind, *index);
    if state.is_playing || state.inspected_entity() != Some(owner) { return; }
    let Some(anchor) = crate::workspace::find_rect(tree, &format!("Btn_{}BodyPick", prefix(kind))) else { return };
    let rows = bodies(app, owner, search);
    let index = index.min(rows.len());
    let first = index.saturating_sub(5).max(1);
    let visible = rows.iter().enumerate().skip(first - 1).take(6);
    let inner_w = anchor.width.clamp(160.0, 300.0);
    let count = (2 + visible.clone().count()) as f32;
    let content_h = count * 24.0 + (count - 1.0) * 4.0 + 12.0;
    let y = if anchor.y + anchor.height + content_h < height { anchor.y + anchor.height } else { (anchor.y - content_h).max(0.0) };
    let menu = tree.spawn("Popover_ConnectedBody3D", WidgetKind::Panel, UiStyle { absolute_pos: Some([(width - inner_w).min(anchor.x).max(0.0), y]), popup: true, width: Some(inner_w), height: Some(content_h), pad: Some([6.0; 4]), direction: me_ui::FlexDir::Column, gap: 4.0, fill_color: pk::INPUT, border_color: pk::INPUT_BORDER, border_width: 1.0, ..Default::default() });
    tree.add_child(root, menu);
    let search_label = if search.is_empty() { "Search name or #ID" } else { search };
    let search_row = kit::text_btn(tree, state, "Joint3dBodySearch", None, search_label, false, 24.0, true, false, pk::TEXT);
    full_row(tree, menu, search_row);
    let item = kit::text_btn(tree, state, "Joint3dBody_None", None, "None (Unassigned)", index == 0, 24.0, true, false, pk::TEXT);
    full_row(tree, menu, item);
    for (i, &entity) in visible {
        let name = app.world.get::<SceneName>(entity).map_or("GameObject", |name| name.0.as_str());
        let label = format!("{} · #{} · {:?}", name.chars().take(11).collect::<String>(), scene_record_id(&app.world, entity).unwrap_or(0), app.world.get::<RigidBody3D>(entity).unwrap().kind);
        let item = kit::text_btn(tree, state, &format!("Joint3dBody_{}", entity.to_bits()), None, &label, index == i + 1, 24.0, true, false, pk::TEXT);
        full_row(tree, menu, item);
    }
}

fn full_row(tree: &mut UiTree, parent: UiNodeId, row: UiNodeId) {
    let style = tree.get(row).unwrap().style;
    tree.set_style(row, UiStyle { width: None, clip_children: true, ..style });
    tree.add_child(parent, row);
}

pub(in super::super) fn drop_body(state: &mut EditorState, app: &mut App, name: &str, dragged: Entity) -> bool {
    let Some((kind, "BodyPick")) = parse(name) else { return false };
    if let Some(owner) = state.inspected_entity() { bind(app, state, owner, kind, Some(dragged)); }
    true
}
