//! Authoring controls for the two stable scene record references.

use super::{Issue, apply_fields, change, editable, open_picker, settings, show_result, ui::{Form, button, field_group}};
use crate::{insp_widgets::picker_field, kit, menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World};
use me_scene::{SceneName, scene_record_id};
use me_ui::{FontKind, WidgetKind};
use me_vfx::{ParticleSubEmitterRejection2D as Rejection, ParticleSubEmitterSlot2D as Binding, ParticleSubEmitterTarget2D as Target, ParticleSubEmitterTrigger2D as Trigger, ParticleSystem2D};
use std::collections::HashMap;

const TRIGGER_ONLY: &str = "Particle2DTriggerOnly";
const PAGE_SIZE: usize = 12;

pub(super) struct Slot {
    trigger: Trigger,
    title: &'static str,
    pick: &'static str,
    locate: &'static str,
    clear: &'static str,
    count: &'static str,
}

const SLOTS: [Slot; 2] = [
    Slot { trigger: Trigger::Collision, title: "On Collision", pick: "Particle2DSubCollision", locate: "Particle2DSubCollisionLocate", clear: "Particle2DSubCollisionClear", count: "sub_emitters.on_collision.count" },
    Slot { trigger: Trigger::LifetimeEnd, title: "On Lifetime End", pick: "Particle2DSubLifetime", locate: "Particle2DSubLifetimeLocate", clear: "Particle2DSubLifetimeClear", count: "sub_emitters.on_lifetime_end.count" },
];

impl Slot {
    fn binding(&self, particle: &ParticleSystem2D) -> Option<Binding> {
        match self.trigger { Trigger::Collision => particle.sub_emitters.on_collision, Trigger::LifetimeEnd => particle.sub_emitters.on_lifetime_end }
    }

    pub(super) fn binding_mut<'a>(&self, particle: &'a mut ParticleSystem2D) -> &'a mut Option<Binding> {
        match self.trigger { Trigger::Collision => &mut particle.sub_emitters.on_collision, Trigger::LifetimeEnd => &mut particle.sub_emitters.on_lifetime_end }
    }

    pub(super) fn editable_binding(&self, particle: &ParticleSystem2D) -> Option<Binding> {
        self.binding(particle).filter(|_| !particle.trigger_only)
    }
}

pub(super) fn count_field(field: &str) -> Option<&'static Slot> { SLOTS.iter().find(|slot| slot.count == field) }

fn name(world: &World, entity: Entity) -> &str { world.get::<SceneName>(entity).map_or("GameObject", |name| &name.0) }

fn eligible(config: &ParticleSystem2D) -> bool { config.trigger_only && config.sub_emitters.is_empty() && config.validate().is_ok() }

fn unique_record(world: &World, id: u64) -> Option<Entity> {
    #[allow(deprecated)]
    let mut matches = world.iter_entities().filter(|entity| entity.contains::<LocalTransform>() && scene_record_id(world, entity.id()) == Some(id));
    let entity = matches.next()?.id();
    matches.next().is_none().then_some(entity)
}

fn diagnose(world: &World, owner: Entity, target: Option<Entity>) -> Result<Entity, Rejection> {
    let target = target.ok_or(Rejection::SubEmitterTargetMissing)?;
    if target == owner { return Err(Rejection::SubEmitterSelfReference); }
    if world.get::<LocalTransform>(target).is_none() || !world.get::<ParticleSystem2D>(target).is_some_and(eligible) {
        return Err(Rejection::SubEmitterTargetIneligible);
    }
    Ok(target)
}

fn resolve(world: &World, owner: Entity, binding: Binding) -> (Option<Entity>, Result<Entity, Rejection>) {
    let id = binding.target.record_id();
    let target = unique_record(world, id);
    let result = if scene_record_id(world, owner) == Some(id) { Err(Rejection::SubEmitterSelfReference) } else { diagnose(world, owner, target) };
    (target, result)
}

fn hint(reason: Rejection) -> &'static str {
    match reason {
        Rejection::SubEmitterSelfReference => "Pick a different emitter or clear this slot.",
        Rejection::SubEmitterTargetMissing => "Restore this scene record, choose another target, or clear this slot.",
        _ => "Use a Trigger Only CPU emitter with valid settings and empty slots.",
    }
}

pub(super) fn build(form: &mut Form, value: &ParticleSystem2D) {
    let Some(owner) = form.state.inspected_entity() else { return; };
    let world = &form.app.world;
    form.check(TRIGGER_ONLY, "Trigger Only", value.trigger_only);
    for slot in &SLOTS {
        let binding = slot.binding(value);
        let can_bind = form.editable && !value.trigger_only;
        let (entity, label, issue) = if let Some(binding) = binding {
            let (target, result) = resolve(world, owner, binding);
            let id = binding.target.record_id();
            match result {
                Ok(target) => (Some(target), name(world, target).into(), None),
                Err(reason) => (target, format!("Record #{id}"), Some(format!("{reason:?} · Record #{id}. {}", hint(reason)))),
            }
        } else { (None, "None".into(), None) };
        let title = kit::text(form.tree, format!("{}::title", slot.pick), slot.title, 12.0, pk::TEXT, FontKind::Sans, None);
        form.tree.add_child(form.body, title);
        let row = kit::row(form.tree, format!("{}::row", slot.pick), 24.0, 0.0, [0.0; 2]);
        let open = form.state.open_menu == OpenMenu::CanvasPicker && form.state.canvas_picker.as_deref() == Some(slot.pick);
        let pick = picker_field(form.tree, form.state, slot.pick, None, &label, open);
        if !can_bind { form.tree.get_mut(pick).unwrap().kind = WidgetKind::Panel; }
        form.tree.add_child(row, pick);
        form.tree.add_child(form.body, row);
        if let Some(binding) = binding.filter(|_| can_bind) { form.field("Count", slot.count, binding.count); }
        else {
            let count = binding.map_or_else(|| "—".into(), |binding| binding.count.to_string());
            field_group(form.tree, form.state, form.body, form.width, "Count", &[(slot.count, "", count)], false);
        }
        let actions = kit::row(form.tree, format!("{}::actions", slot.pick), 24.0, 5.0, [0.0; 2]);
        button(form.tree, form.state, actions, slot.locate, "Locate", form.editable && entity.is_some_and(|entity| entity != owner));
        button(form.tree, form.state, actions, slot.clear, "Clear", form.editable && binding.is_some());
        form.tree.add_child(form.body, actions);
        if let Some(issue) = issue { form.note(slot.pick, &issue, pk::ERR, true); }
    }
}

fn picker(id: &str) -> Option<&'static Slot> { SLOTS.iter().find(|slot| slot.pick == id) }

pub(super) fn dismiss_picker(state: &mut EditorState) {
    if state.canvas_picker.as_deref().and_then(picker).is_some() {
        if state.open_menu == OpenMenu::CanvasPicker { state.close_menus(); }
        state.canvas_picker = None;
    }
}

fn candidates(world: &World, owner: Entity) -> Vec<(&str, Option<u64>, u64)> {
    let mut records = HashMap::new();
    let mut candidates = Vec::new();
    #[allow(deprecated)]
    for entity in world.iter_entities().filter(|entity| entity.contains::<LocalTransform>()) {
        let id = scene_record_id(world, entity.id());
        if let Some(id) = id { records.entry(id).and_modify(|unique| *unique = false).or_insert(true); }
        if entity.id() != owner && entity.get::<ParticleSystem2D>().is_some_and(eligible) {
            candidates.push((name(world, entity.id()), id, entity.id().to_bits()));
        }
    }
    candidates.retain(|(_, id, _)| id.is_none_or(|id| records[&id]));
    candidates.sort_unstable();
    candidates
}

pub(crate) fn page_command(name: &str, state: &mut EditorState, app: &App) -> bool {
    if !matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious")
        || state.canvas_picker.as_deref().and_then(picker).is_none() { return false; }
    if state.open_menu != OpenMenu::CanvasPicker || !editable(state, app)
        || !settings(state, app).is_some_and(|source| !source.trigger_only) { return true; }
    let Some(owner) = state.inspected_entity() else { return true; };
    let last = candidates(&app.world, owner).len().saturating_sub(1) / PAGE_SIZE;
    // Targets may have been removed since the previous paint. Navigate from the visible page.
    let page = state.canvas_picker_page.min(last);
    state.canvas_picker_page = if name == "CanvasPickerNext" { (page + 1).min(last) } else { page.saturating_sub(1) };
    true
}

pub(super) fn picker_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    let slot = picker(id)?;
    let Some(owner) = state.inspected_entity().filter(|_| editable(state, app)) else { return Some(Vec::new()); };
    let Some(source) = settings(state, app).filter(|source| !source.trigger_only) else { return Some(Vec::new()); };
    let world = &app.world;
    let candidates = candidates(world, owner);
    let current = slot.binding(source).map(|binding| binding.target.record_id());
    let page = state.canvas_picker_page.min(candidates.len().saturating_sub(1) / PAGE_SIZE);
    let mut entries: Vec<_> = candidates.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE).map(|(name, id, bits)| {
        let detail = id.map_or_else(String::new, |id| format!("#{id}"));
        item_ex(format!("CanvasPick_{}_{:x}-{:x}", slot.pick, owner.to_bits(), bits), None, *name, &detail, true, id.is_some() && *id == current)
    }).collect();
    if entries.is_empty() { entries.push(item_ex("Particle2DSubNoTargets", None, "No eligible targets", "", false, false)); }
    if (page + 1) * PAGE_SIZE < candidates.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    Some(entries)
}

pub(super) fn select(state: &mut EditorState, app: &mut App, field: &str, row: &str) -> bool {
    let Some(slot) = picker(field) else { return false; };
    let Some((owner, target)) = row.split_once('-').and_then(|(owner, target)| {
        let entity = |bits| u64::from_str_radix(bits, 16).ok().and_then(Entity::try_from_bits);
        Some((entity(owner)?, entity(target)?))
    }) else { return true; };
    if state.inspected_entity() != Some(owner) || !editable(state, app) { return true; }
    let Some(mut next) = settings(state, app).cloned() else { return true; };
    let result = bind(app, owner, target, slot, &mut next).and_then(|()| apply_fields(state, app, next, "Bind Particle Sub Emitter"));
    show_result(state, result);
    true
}

fn bind(app: &mut App, owner: Entity, target: Entity, slot: &Slot, value: &mut ParticleSystem2D) -> Result<(), Issue> {
    let issue = |reason| Issue::new(slot.count.trim_end_matches(".count"), format!("{reason:?} · {}", hint(reason)));
    if value.trigger_only { return Err(issue(Rejection::SubEmitterTargetIneligible)); }
    diagnose(&app.world, owner, app.world.get_entity(target).ok().map(|entity| entity.id())).map_err(issue)?;
    if scene_record_id(&app.world, target).is_none() {
        // Reserve missing references and assign the same IDs the document writer would use.
        me_scene::capture_scene_document(&mut app.world, "");
    }
    let id = scene_record_id(&app.world, target).filter(|&id| unique_record(&app.world, id) == Some(target)).ok_or_else(|| issue(Rejection::SubEmitterTargetMissing))?;
    let binding = slot.binding_mut(value);
    if binding.is_some_and(|old| old.target.record_id() == id) { return Ok(()); }
    *binding = Some(Binding { target: Target::Entity(id), count: binding.map_or(1, |old| old.count) });
    Ok(())
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == TRIGGER_ONLY {
        let Some(value) = settings(state, app) else { return true; };
        if !value.trigger_only && !value.sub_emitters.is_empty() {
            show_result(state, Err(Issue::new("trigger_only", "SubEmitterTargetIneligible · Clear both slots before enabling Trigger Only.")));
        } else { change(state, app, "Toggle Particle Trigger Only", |value| value.trigger_only ^= true); }
        return true;
    }
    let Some(slot) = SLOTS.iter().find(|slot| [slot.pick, slot.locate, slot.clear].contains(&name)) else { return false; };
    let Some(owner) = state.inspected_entity() else { return true; };
    let Some(value) = settings(state, app) else { return true; };
    if name == slot.pick {
        if !value.trigger_only { open_picker(state, name); }
    } else if name == slot.clear {
        change(state, app, "Clear Particle Sub Emitter", |value| *slot.binding_mut(value) = None);
    } else if let Some(entity) = slot.binding(value).and_then(|binding| resolve(&app.world, owner, binding).0).filter(|&entity| entity != owner) {
        crate::inspector_panel::script_console::reveal_entity(state, app, entity, None);
    }
    true
}
