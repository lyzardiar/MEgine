//! Editor-session links from particle instances to their Prefab source records.

use crate::{menu_engine::{MenuEntry, item, item_ex}, state::EditorState};
use me_app::App;
use me_ecs::Entity;
use me_scene::{PrefabAsset, PrefabParticleField as Field, TransactionLog, transaction::NOOP_TRANSACTION_ID};
use me_vfx::ParticleSystem2D;
use std::{collections::HashMap, path::{Path, PathBuf}};

pub(crate) const PICKER: &str = "Particle2DPrefabOverrides";

#[derive(Clone)]
struct Source {
    path: PathBuf,
    id: u64,
    particle: ParticleSystem2D,
}

#[derive(Default)]
pub(crate) struct State {
    sources: HashMap<Entity, Source>,
    menu: Option<(Entity, Vec<Field>)>,
}

impl State {
    pub(crate) fn register(&mut self, path: &Path, prefab: &PrefabAsset, spawned: &HashMap<u64, Entity>) {
        for record in &prefab.entities {
            if let (Some(&entity), Some(particle)) = (spawned.get(&record.stable_id), &record.particle_system_2d) {
                self.sources.insert(entity, Source { path: path.to_owned(), id: record.stable_id, particle: particle.clone() });
            }
        }
    }

    pub(crate) fn remap(&mut self, restored: &HashMap<u64, Entity>) {
        self.sources = self.sources.drain().filter_map(|(old, source)| restored.get(&old.to_bits()).map(|&entity| (entity, source))).collect();
        self.menu = None;
    }

    pub(crate) fn linked(&self, entity: Entity) -> bool { self.sources.contains_key(&entity) }

    pub(crate) fn differs(&self, entity: Entity, field: Field, authored: &ParticleSystem2D) -> bool {
        self.sources.get(&entity).is_some_and(|source| !field.canon_eq(&source.particle, authored))
    }

    pub(crate) fn entries(&self) -> Vec<MenuEntry> {
        let mut entries = Vec::new();
        if let Some((_, fields)) = &self.menu {
            for &field in fields {
                let suffix = match field { Field::Sprite => "Sprite", Field::Flipbook => "Flipbook", Field::Noise => "Noise", Field::Prewarm => "Prewarm", Field::Trails => "Trails", Field::LimitVelocity => "LimitVelocity" };
                entries.push(item_ex(format!("{PICKER}::key-{suffix}"), None, field.key(), "", false, false));
                let title = if field == Field::LimitVelocity { "Limit Velocity" } else { suffix };
                for action in ["Revert", "Apply"] {
                    entries.push(item(format!("CanvasPick_{PICKER}_{action}{suffix}"), None, format!("{action} {title}"), ""));
                }
            }
        }
        if entries.is_empty() { entries.push(item_ex(format!("{PICKER}::empty"), None, "No particle overrides", "", false, false)); }
        entries
    }

    fn publish_source(&mut self, link: &Source, prefab: &PrefabAsset) {
        let Some(value) = prefab.entities.iter().find(|record| record.stable_id == link.id).and_then(|record| record.particle_system_2d.as_ref()) else { return; };
        for source in self.sources.values_mut().filter(|source| source.path == link.path && source.id == link.id) {
            source.particle.clone_from(value);
        }
    }
}

fn load_source(link: &Source) -> Result<PrefabAsset, String> {
    let content = std::fs::read_to_string(&link.path).map_err(|error| format!("{}: {error}", link.path.display()))?;
    ron::from_str(&content).map_err(|error| format!("{}: {error}", link.path.display()))
}

pub(crate) fn open(state: &mut EditorState, app: &App, entity: Entity) -> bool {
    let links = &mut state.particle_inspector.prefab;
    links.menu = None;
    let Some(link) = links.sources.get(&entity).cloned() else { return false; };
    let Some(authored) = app.world.get::<ParticleSystem2D>(entity) else { return false; };
    match load_source(&link).and_then(|prefab| {
        let fields = prefab.particle_overrides(link.id, authored).map_err(|error| error.to_string())?;
        links.publish_source(&link, &prefab);
        Ok(fields)
    }) {
        Ok(fields) => { links.menu = Some((entity, fields)); true }
        Err(error) => { state.log("ERR", format!("Particle Prefab overrides: {error}")); false }
    }
}

pub(crate) fn select(state: &mut EditorState, app: &mut App, action: &str) {
    let Some(entity) = state.inspected_entity() else { return; };
    if !crate::particle_2d_ops::writable(state, entity) { return; }
    let links = &state.particle_inspector.prefab;
    let (field, apply) = match action {
        "RevertSprite" => (Field::Sprite, false), "ApplySprite" => (Field::Sprite, true),
        "RevertFlipbook" => (Field::Flipbook, false), "ApplyFlipbook" => (Field::Flipbook, true),
        "RevertPrewarm" => (Field::Prewarm, false), "ApplyPrewarm" => (Field::Prewarm, true),
        "RevertLimitVelocity" => (Field::LimitVelocity, false), "ApplyLimitVelocity" => (Field::LimitVelocity, true),
        "RevertNoise" => (Field::Noise, false), "ApplyNoise" => (Field::Noise, true),
        "RevertTrails" => (Field::Trails, false), "ApplyTrails" => (Field::Trails, true),
        _ => return,
    };
    if !links.menu.as_ref().is_some_and(|(owner, fields)| *owner == entity && fields.contains(&field)) { return; }
    let Some(link) = links.sources.get(&entity).cloned() else { return; };
    crate::inspector_particle_2d::cancel_limit_input(state);
    if let Err(error) = edit(state, app, entity, &link, field, apply) {
        state.log("ERR", format!("Particle Prefab {}: {error}", field.key()));
    }
}

fn edit(state: &mut EditorState, app: &mut App, entity: Entity, link: &Source, field: Field, apply: bool) -> Result<(), String> {
    let mut prefab = load_source(link)?;
    if apply {
        let authored = app.world.get::<ParticleSystem2D>(entity).ok_or("missing particle emitter")?;
        if prefab.apply_particle_override(link.id, field, authored).map_err(|error| error.to_string())? {
            let text = ron::ser::to_string_pretty(&prefab, Default::default()).map_err(|error| error.to_string())?;
            crate::scene_document::atomic_write(&link.path, text.as_bytes()).map_err(|error| error.to_string())?;
            state.log("INFO", format!("Applied Prefab {}", field.key()));
        }
    } else {
        let id = app.world.resource_scope(|world, mut log: me_ecs::Mut<TransactionLog>| {
            prefab.revert_particle_override(link.id, field, world, entity, &mut log)
        }).map_err(|error| error.to_string())?;
        if id != NOOP_TRANSACTION_ID {
            state.scene_dirty = true;
            state.sync_after_scene_edit(app);
            state.log("INFO", format!("Reverted Prefab {} (tx #{id})", field.key()));
        }
    }
    state.particle_inspector.prefab.publish_source(link, &prefab);
    Ok(())
}
