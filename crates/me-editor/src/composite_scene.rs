//! A Scene and Inspector view of one published Composite Collider 2D state.

mod paint;
#[cfg(test)]
mod tests;

use crate::state::EditorState;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, Or, With, World, WorldTransform};
use me_physics::{Collider2D, CompositeCollider2D, CompositeIssue2D, CompositeMember2D, CompositeMemberStatus2D, EffectiveCollider2D,
    PhysicsWorld2D, RuntimeBodyBinding, effective_collider_2d, live_physics_transform_2d};
use me_scene::SceneName;
use std::{cell::{Cell, Ref, RefCell}, collections::{HashMap, HashSet}, ops::Deref};

pub(crate) const STROKE_PREFIX: &str = "scene_view::composite_stroke::";

#[derive(Default)]
pub(crate) struct CompositeScene {
    preview: RefCell<Option<PhysicsWorld2D>>,
    authored_source: Cell<Option<Entity>>,
}

impl CompositeScene {
    pub(crate) fn clear_authored_source(&self) { self.authored_source.set(None); }
}

/// Called before building the workspace panels. The preview retains the runtime geometry cache
/// across rebuilds, with separate collider handles, time and event storage from Play.
pub(crate) fn refresh_edit_snapshot(app: &mut App, state: &EditorState) {
    let mut preview = state.composite_scene.preview.borrow_mut();
    if state.is_playing {
        *preview = None;
        return;
    }
    let mut composites = app.world.query_filtered::<Entity, Or<(With<CompositeCollider2D>, With<CompositeMember2D>)>>();
    let one_way_tile = state.selected.is_some_and(|entity| app.world.get::<me_physics::OneWayPlatform2D>(entity).is_some()
        && app.world.get::<me_physics::TilemapCollider2D>(entity).is_some_and(|config| config.enabled));
    if composites.iter(&app.world).next().is_none() && !one_way_tile {
        *preview = None;
        return;
    }
    if one_way_tile && let Some(refresh) = app.world.get_resource::<me_physics::TileColliderProvider2D>().map(|provider| provider.0) {
        refresh(&mut app.world);
    }
    preview.get_or_insert_with(PhysicsWorld2D::default).sync_composite_preview_2d(&mut app.world);
}

pub(crate) enum CompositeFrame<'a> {
    Edit(Ref<'a, PhysicsWorld2D>),
    Play(&'a PhysicsWorld2D),
}

impl Deref for CompositeFrame<'_> {
    type Target = PhysicsWorld2D;

    fn deref(&self) -> &Self::Target {
        match self { Self::Edit(physics) => physics, Self::Play(physics) => physics }
    }
}

/// Borrow one publication for Inspector and headless assertions. Play and Pause use the live world.
pub(crate) fn frame<'a>(app: &'a App, state: &'a EditorState) -> Option<CompositeFrame<'a>> {
    if state.is_playing { app.world.get_resource::<PhysicsWorld2D>().map(CompositeFrame::Play) }
    else { Ref::filter_map(state.composite_scene.preview.borrow(), Option::as_ref).ok().map(CompositeFrame::Edit) }
}

pub(crate) fn authored_source_visible(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && state.selected == Some(entity) && state.composite_scene.authored_source.get() == Some(entity)
}

/// Inspector/probe toggle for the currently selected bound source. This is view state.
#[allow(dead_code, reason = "Composite Inspector authoring and headless probe entry point")]
pub(crate) fn set_authored_source_visible(app: &App, state: &EditorState, entity: Entity, visible: bool) -> bool {
    if state.is_playing || state.selected != Some(entity)
        || !app.world.get::<CompositeMember2D>(entity).is_some_and(|member| member.group != RuntimeBodyBinding::Unassigned) { return false; }
    let next = visible.then_some(entity);
    state.composite_scene.authored_source.replace(next) != next
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Scope { Group(Entity), Missing(u64) }

impl Scope {
    fn from_member(status: CompositeMemberStatus2D) -> Option<Self> {
        match status {
            CompositeMemberStatus2D::Consumed { group } | CompositeMemberStatus2D::Fallback { group: Some(group), .. } => Some(Self::Group(group)),
            CompositeMemberStatus2D::Fallback { issue: CompositeIssue2D::MissingGroup(id), .. } => Some(Self::Missing(id)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind { Outer, Hole, Authored, Fallback }

struct Outline { kind: Kind, points: Vec<Vec2>, label: Option<String>, open: bool }

#[derive(Default)]
pub(crate) struct SceneOutline {
    pub(crate) suppressed: HashSet<Entity>,
    group_label: Option<String>,
    outlines: Vec<Outline>,
    notes: Vec<String>,
}

impl SceneOutline {
    pub(crate) fn collect(app: &App, state: &EditorState) -> Self {
        let mut model = Self::default();
        if !state.scene_is_2d { return model; }
        let Some(frame) = frame(app, state) else { return model; };
        model.suppressed.extend(frame.composite_members().filter_map(|(entity, status)| matches!(status, CompositeMemberStatus2D::Consumed { .. }).then_some(entity)));
        let Some(selected) = state.selected.filter(|entity| !hidden(state, *entity)) else { return model; };
        let scope = if frame.composite_snapshot(selected).is_some() || frame.composite_group_issue(selected).is_some() { Some(Scope::Group(selected)) }
            else { frame.composite_member_status(selected).and_then(Scope::from_member) };
        let Some(scope) = scope else { return model; };
        let world = &app.world;
        match scope {
            Scope::Group(group) => {
                model.group_label = Some(display_name(world, group, true));
                if let Some(issue) = frame.composite_group_issue(group) { model.notes.push(issue_text(issue)); }
                if let Some(snapshot) = frame.composite_snapshot(group) {
                    let multiple = snapshot.rings.iter().filter(|ring| !ring.is_hole).take(2).count() == 2;
                    model.outlines.extend(snapshot.rings.iter().map(|ring| Outline {
                        kind: if ring.is_hole { Kind::Hole } else { Kind::Outer },
                        open: false,
                        points: ring.vertices.iter().copied().map(Vec2::from_array).collect(),
                        label: if ring.is_hole { Some("Hole".into()) } else if multiple { Some(format!("Island {}", ring.island + 1)) } else { None },
                    }));
                }
            }
            Scope::Missing(id) => model.group_label = Some(format!("Missing group #{id}")),
        }
        let mut members: Vec<_> = frame.composite_members().filter(|(_, status)| Scope::from_member(*status) == Some(scope)).collect();
        members.sort_unstable_by_key(|(member, _)| (me_scene::scene_record_id(world, *member).unwrap_or(u64::MAX), member.to_bits()));
        let mut names = HashMap::new();
        for &(member, _) in &members {
            *names.entry(entity_name(world, member)).or_insert(0) += 1;
        }
        for (member, status) in members {
            if let CompositeMemberStatus2D::Fallback { .. } = status { model.suppressed.insert(member); }
            if hidden(state, member) { continue; }
            let label = || display_name(world, member, names[entity_name(world, member)] > 1);
            match status {
                CompositeMemberStatus2D::Fallback { issue, .. } => {
                    if let Some(collider) = frame.independent_collider_2d(member) {
                        let note = issue_text(issue);
                        if !model.notes.contains(&note) { model.notes.push(note); }
                        model.add_source(Kind::Fallback, collider, label());
                    } else {
                        model.notes.push(format!("{} · {}", label(), issue_text(issue)));
                    }
                }
                CompositeMemberStatus2D::Consumed { .. } if authored_source_visible(state, member) => {
                    let (matrix, _) = live_physics_transform_2d(world, member);
                    let effective = world.get::<Collider2D>(member).zip(world.get::<LocalTransform>(member))
                        .and_then(|(collider, local)| effective_collider_2d(collider, local, &WorldTransform { matrix: matrix.to_cols_array() }));
                    if let Some(collider) = effective { model.add_source(Kind::Authored, collider, label()); }
                }
                _ => {}
            }
        }
        model
    }

    fn add_source(&mut self, kind: Kind, collider: EffectiveCollider2D, label: String) {
        let rotation = Vec2::from_angle(collider.angle);
        let open = matches!(collider.shape, me_physics::ColliderShape2D::Edge { .. });
        let points = crate::physics_2d::collider_boundary(collider.shape).into_iter().map(|point| collider.center + rotation.rotate(point)).collect();
        self.outlines.push(Outline { kind, points, label: Some(label), open });
    }
}

fn hidden(state: &EditorState, entity: Entity) -> bool { state.hidden_entities.contains(&entity.to_bits()) }

fn entity_name(world: &World, entity: Entity) -> &str { world.get::<SceneName>(entity).map_or("Entity", |name| &name.0) }

fn display_name(world: &World, entity: Entity, disambiguate: bool) -> String {
    let name = entity_name(world, entity);
    if disambiguate { format!("#{} {name}", me_scene::scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits())) }
    else { name.to_owned() }
}

pub(crate) fn issue_text(issue: CompositeIssue2D) -> String {
    use CompositeIssue2D::*;
    match issue {
        Unassigned => "Unassigned",
        MissingGroup(_) => "Group missing",
        InactiveGroup => "Group inactive",
        DisabledGroup => "Group disabled",
        ConflictingGroupComponents => "Conflicting group components",
        Empty => "Empty · No eligible sources",
        InactiveMember => "Source inactive",
        MissingCollider => "Collider missing",
        TilemapOnly => "Tilemap-only source",
        OpenEdgeSource => "Edge Collider 2D has no area for a Composite",
        DisabledCollider => "Collider disabled",
        Sensor => "Sensor",
        MovingBody => "Moving body",
        InvalidCollider => "Invalid collider geometry",
        BuildFailed(reason) => return format!("Build failed · {}", reason.code().replace('_', " ")),
    }.into()
}
