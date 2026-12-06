//! Composite 2D Inspector commands and presentation of the published physics state.

use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_physics::{BodyKind, Collider2D, CompositeBuildError2D, CompositeCollider2D, CompositeIssue2D, CompositeMember2D, CompositeMemberStatus2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding, TilemapCollider2D};
use me_scene::{SceneOp, TransactionBatch, scene_record_id};
use me_ui::icons::lucide as ic;

pub(crate) const ADD: &str = "P2AddCompositeCollider2D";
pub(crate) const FOLD: &str = "P2FoldComposite";
pub(crate) const MENU: &str = "P2CompositeMenu";
pub(crate) const REMOVE: &str = "P2RemoveCompositeCollider2D";
pub(crate) const ENABLED: &str = "P2CompositeEnabled";
pub(crate) const MASK: &str = "P2CompositeMask";
pub(crate) const MEMBERS: &str = "P2CompositeSelectMembers";
pub(crate) const LOCATE_MEMBER: &str = "P2CompositeLocateMember_";
pub(crate) const LOCATE: &str = "P2CompositeLocateGroup";
pub(crate) const CHANGE: &str = "P2CompositeChangeGroup";
pub(crate) const CLEAR: &str = "P2CompositeClearGroup";
pub(crate) const AUTHOR_OUTLINE: &str = "P2CompositeAuthoredSource";
pub(crate) const GROUP_STATUS: &str = "P2CompositeGroupStatus";
pub(crate) const GROUP_REASON: &str = "P2CompositeGroupReason";
pub(crate) const REFERENCE: &str = "P2CompositeGroupReference";
pub(crate) const SOURCE_STATUS: &str = "P2CompositeSourceStatus";
pub(crate) const SOURCE_REASON: &str = "P2CompositeSourceReason";
pub(crate) const ERROR: &str = "P2CompositeError";
pub(super) const GROUP_CONFLICT: &str = "Group conflicts with a Rigidbody 2D, Collider 2D or Tilemap Collider 2D on this object";

pub(super) fn is_control(name: &str) -> bool {
    matches!(name, FOLD | MENU | ENABLED | MASK | MEMBERS | LOCATE | CHANGE | CLEAR | AUTHOR_OUTLINE) || name.starts_with(LOCATE_MEMBER)
}

pub(super) fn group_target(state: &EditorState) -> Option<Entity> {
    if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() }
}

pub(super) fn menu_entry(state: &EditorState, app: &App, target: Option<Entity>) -> MenuEntry {
    let hint = if state.is_playing { "Read-only while playing" } else if let Some(entity) = target {
        if app.world.get::<CompositeCollider2D>(entity).is_some() { "Already added" }
        else { group_allowed(&app.world, entity).err().unwrap_or_default() }
    } else { "Select an object" };
    item_ex(ADD, Some(ic::PACKAGE), "Composite Collider 2D", hint, hint.is_empty(), false)
}

pub(super) fn group_allowed(world: &World, entity: Entity) -> Result<(), &'static str> {
    if world.get::<LocalTransform>(entity).is_none() { return Err("Group is outside the scene"); }
    if world.get::<RigidBody2D>(entity).is_some() || world.get::<Collider2D>(entity).is_some() || world.get::<TilemapCollider2D>(entity).is_some() { return Err(GROUP_CONFLICT); }
    Ok(())
}

pub(super) fn stable_id(world: &World, entity: Entity) -> u64 { scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits()) }

pub(super) fn entity_label(world: &World, entity: Entity) -> String {
    format!("{} · #{}", super::joints::body_name(world, entity), stable_id(world, entity))
}

pub(super) fn binding(world: &World, entity: Entity) -> RuntimeBodyBinding {
    world.get::<CompositeMember2D>(entity).map_or(RuntimeBodyBinding::Unassigned, |member| member.group)
}

pub(super) fn resolve_group(world: &World, binding: RuntimeBodyBinding) -> Option<Entity> {
    let RuntimeBodyBinding::Entity { entity, stable_id: id } = binding else { return None };
    (world.get::<CompositeCollider2D>(entity).is_some() && stable_id(world, entity) == id).then_some(entity)
}

pub(super) fn entities_with<T: me_ecs::Component>(world: &World) -> impl Iterator<Item = Entity> + '_ {
    let component = world.component_id::<T>();
    world.archetypes().iter().filter(move |a| component.is_some_and(|id| a.contains(id))).flat_map(|a| a.entities()).map(|e| e.id())
}

pub(super) fn members(world: &World, group: Entity) -> Vec<Entity> {
    let mut members: Vec<_> = entities_with::<CompositeMember2D>(world).filter(|&entity| resolve_group(world, binding(world, entity)) == Some(group)).collect();
    members.sort_by_key(|&entity| stable_id(world, entity));
    members
}

pub(super) fn source_issue(world: &World, entity: Entity) -> Option<CompositeIssue2D> {
    use CompositeIssue2D::*;
    let (matrix, active) = me_physics::live_physics_transform_2d(world, entity);
    if !active { return Some(InactiveMember); }
    let Some(collider) = world.get::<Collider2D>(entity) else {
        return Some(if world.get::<TilemapCollider2D>(entity).is_some() { TilemapOnly } else { MissingCollider });
    };
    if matches!(collider.shape, me_physics::ColliderShape2D::Edge { .. }) { return Some(OpenEdgeSource); }
    if !collider.enabled { return Some(DisabledCollider); }
    if collider.is_sensor { return Some(Sensor); }
    if world.get::<RigidBody2D>(entity).is_some_and(|body| body.enabled && body.kind != BodyKind::Fixed) { return Some(MovingBody); }
    world.get::<LocalTransform>(entity)
        .and_then(|local| me_physics::effective_collider_2d(collider, local, &WorldTransform { matrix: matrix.to_cols_array() })).is_none().then_some(InvalidCollider)
}

pub(super) fn reason(world: &World, entity: Entity, issue: CompositeIssue2D) -> String {
    use CompositeIssue2D::*;
    match issue {
        Unassigned => "No group assigned",
        MissingGroup(_) => "Group missing",
        InactiveGroup => "Group inactive",
        DisabledGroup => "Group disabled",
        ConflictingGroupComponents => GROUP_CONFLICT,
        Empty => "No eligible sources",
        InactiveMember => "Source inactive",
        MissingCollider => "No Collider 2D on source",
        TilemapOnly => "Tilemap-only source",
        OpenEdgeSource => "Edge Collider 2D has no area for a Composite",
        DisabledCollider => "Collider 2D disabled",
        Sensor => "Sensor",
        MovingBody if world.get::<RigidBody2D>(entity).is_some_and(|body| body.kind == BodyKind::KinematicPosition) => "Kinematic body",
        MovingBody => "Dynamic body",
        InvalidCollider => "Invalid collider geometry or transform",
        BuildFailed(CompositeBuildError2D::NoSources) => "No eligible sources",
        BuildFailed(CompositeBuildError2D::BoundaryTopology) => "Union boundary topology is invalid",
        BuildFailed(CompositeBuildError2D::RuntimeTopology) => "Union geometry cannot be represented at runtime precision",
        BuildFailed(CompositeBuildError2D::Decomposition) => "Union decomposition failed",
        BuildFailed(CompositeBuildError2D::AreaMismatch) => "Decomposition area does not match the union",
        BuildFailed(CompositeBuildError2D::SolverShape) => "Union cannot be represented by the solver",
        BuildFailed(CompositeBuildError2D::EmptyUnion) => "Union has no representable area",
        BuildFailed(issue) => return issue.to_string(),
    }.into()
}

pub(super) fn member_display(world: &World, physics: Option<&PhysicsWorld2D>, entity: Entity) -> (&'static str, Option<String>) {
    use CompositeIssue2D::*;
    let authored = binding(world, entity);
    let published = physics.and_then(|p| p.composite_member_status(entity));
    let fallback = |issue| {
        let status = if physics.is_some_and(|p| p.independent_collider_2d(entity).is_some()) { "Independent fallback" } else { "Not consumed" };
        (status, Some(reason(world, entity, issue)))
    };
    let issue = match published {
        Some(CompositeMemberStatus2D::Consumed { group }) if resolve_group(world, authored) == Some(group) => return ("Consumed by group", None),
        Some(CompositeMemberStatus2D::Fallback { issue: issue @ (InactiveGroup | DisabledGroup | ConflictingGroupComponents | BuildFailed(_)), .. }) => return fallback(issue),
        Some(CompositeMemberStatus2D::Fallback { issue: issue @ MissingGroup(_), .. }) => {
            if let Some(source) = source_issue(world, entity) { Some(source) } else { return fallback(issue); }
        }
        Some(CompositeMemberStatus2D::Fallback { issue, .. }) if issue != Unassigned => Some(issue),
        _ => source_issue(world, entity),
    };
    if let Some(issue) = issue { return ("Not consumed", Some(reason(world, entity, issue))); }
    match authored {
        RuntimeBodyBinding::Unassigned => ("Not consumed", Some(reason(world, entity, Unassigned))),
        _ if resolve_group(world, authored).is_none() => ("Not consumed", Some("Group missing".into())),
        _ => ("Not consumed", Some("Awaiting physics synchronization".into())),
    }
}

pub(super) fn reject(state: &mut EditorState, owner: Entity, error: impl Into<String>) {
    let error = error.into();
    state.status_message.clone_from(&error);
    state.physics_ui.composite_error = Some((owner, error));
}

pub(super) fn set_group(state: &mut EditorState, app: &mut App, entity: Entity, value: Option<CompositeCollider2D>, label: &str) -> bool {
    if state.is_playing { return false; }
    state.physics_ui.composite_error = None;
    let ops = vec![SceneOp::SetCompositeCollider2D { entity_bits: entity.to_bits(), value }];
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some() { return true; }
    state.physics_ui.composite_error = Some((entity, state.status_message.clone()));
    false
}

pub(super) fn apply_membership(state: &mut EditorState, app: &mut App, owner: Entity, target: Option<Entity>, changes: impl IntoIterator<Item = (Entity, bool)>, label: &str) {
    if state.is_playing { return; }
    let world = &app.world;
    let target_binding = target.map_or(RuntimeBodyBinding::Unassigned, |entity| RuntimeBodyBinding::Entity { entity, stable_id: stable_id(world, entity) });
    let mut assign_to_group = Vec::new();
    let mut clear_group = Vec::new();
    for (source, assign) in changes {
        let next = if assign { target_binding } else { RuntimeBodyBinding::Unassigned };
        if binding(world, source) == next { continue; }
        if assign {
            if let Some(issue) = source_issue(world, source) {
                reject(state, owner, format!("{} · {}", entity_label(world, source), reason(world, source, issue)));
                return;
            }
            assign_to_group.push(source.to_bits());
        } else {
            clear_group.push(source.to_bits());
        }
    }
    let mut ops = Vec::new();
    if !assign_to_group.is_empty() {
        let Some(group) = target.filter(|&group| world.get::<CompositeCollider2D>(group).is_some()) else {
            reject(state, owner, "Group no longer exists");
            return;
        };
        if let Err(issue) = group_allowed(world, group) { reject(state, owner, issue); return; }
        ops.push(SceneOp::SetCompositeMembers2D { group_bits: Some(group.to_bits()), members: assign_to_group });
    }
    if !clear_group.is_empty() { ops.push(SceneOp::SetCompositeMembers2D { group_bits: None, members: clear_group }); }
    state.physics_ui.composite_error = None;
    if ops.is_empty() { return; }
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_none() {
        state.physics_ui.composite_error = Some((owner, state.status_message.clone()));
    }
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == ADD {
        let target = group_target(state);
        state.close_menus();
        if state.is_playing { return true; }
        if let Some(entity) = target {
            if let Err(issue) = group_allowed(&app.world, entity) { reject(state, entity, issue); }
            else if app.world.get::<CompositeCollider2D>(entity).is_none() && set_group(state, app, entity, Some(CompositeCollider2D::default()), "Add Composite Collider 2D") {
                state.scene_is_2d = true;
            }
        }
        return true;
    }
    if !is_control(name) && name != REMOVE { return false; }
    let Some(entity) = state.inspected_entity() else { return true };
    state.focus_panel = FocusPanel::Inspector;
    match name {
        FOLD => if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); },
        LOCATE => if let Some(group) = resolve_group(&app.world, binding(&app.world, entity)) {
            crate::canvas_binding_ui::select_in_hierarchy(state, app, group);
        },
        _ if name.starts_with(LOCATE_MEMBER) => if let Some(id) = name.strip_prefix(LOCATE_MEMBER).and_then(|bits| bits.parse::<u64>().ok())
            && let Some(member) = members(&app.world, entity).into_iter().find(|&member| stable_id(&app.world, member) == id) {
            crate::canvas_binding_ui::select_in_hierarchy(state, app, member);
        },
        _ if state.is_playing => {}
        ENABLED | REMOVE => if let Some(mut config) = app.world.get::<CompositeCollider2D>(entity).copied() {
            config.enabled ^= true;
            let label = if name == REMOVE { "Remove Composite Collider 2D" } else { "Edit Composite Collider 2D" };
            set_group(state, app, entity, (name != REMOVE).then_some(config), label);
        },
        MENU => { state.open_menu = OpenMenu::CanvasPicker; state.canvas_picker = Some(MENU.into()); }
        CHANGE | MEMBERS => super::composite_picker::open(state, app, entity, name == MEMBERS),
        CLEAR => apply_membership(state, app, entity, None, [(entity, false)], "Clear Composite Group"),
        AUTHOR_OUTLINE => {
            let visible = crate::composite_scene::authored_source_visible(state, entity);
            crate::composite_scene::set_authored_source_visible(app, state, entity, !visible);
        }
        _ => {}
    }
    true
}
