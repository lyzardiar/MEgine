use super::{App, EditorState};
use me_ecs::{Entity, ParentEntity, Resource, SceneRecordId, bevy_ecs};
use me_render::{SpriteRenderer, SpriteSkin2D, sprite_skin::{SharedSpriteSkeleton2D, SpritePartMember2D}};
use me_scene::sprite_parts_2d::{SpritePartBindingFault2D, SpritePartRuntime2D};
use std::{collections::HashSet, path::PathBuf, time::{Duration, Instant, SystemTime}};

type MemberStamp = (Entity, SpritePartMember2D, bool, bool, Option<me_base::SpriteDrawMode>, Vec<Entity>);

#[derive(Default, Resource)]
struct SharedPartsStamp {
    revision: u64,
    roots: Vec<(Entity, u64, SharedSpriteSkeleton2D)>,
    members: Vec<MemberStamp>,
    disk: Vec<(PathBuf, Option<SystemTime>, Option<SystemTime>)>,
    checked: Option<Instant>,
    faults: HashSet<SpritePartBindingFault2D>,
}

fn has_component<T: bevy_ecs::prelude::Component>(world: &me_ecs::World) -> bool {
    let Some(id) = world.components().component_id::<T>() else { return false };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}

pub(super) fn refresh(state: &mut EditorState, app: &mut App, force: bool) -> bool {
    let world = &mut app.world;
    let mut stamp = world.remove_resource::<SharedPartsStamp>().unwrap_or_default();
    let mut roots: Vec<_> = if has_component::<SharedSpriteSkeleton2D>(world) {
        world.query::<(Entity, &SceneRecordId, &SharedSpriteSkeleton2D)>().iter(world)
            .map(|(entity, id, root)| (entity, id.0, root.clone())).collect()
    } else {
        Vec::new()
    };
    roots.sort_unstable_by_key(|(entity, ..)| *entity);
    let mut members: Vec<_> = if has_component::<SpriteSkin2D>(world) {
        world.query::<(Entity, &SpriteSkin2D, Option<&SpriteRenderer>)>().iter(world).filter_map(|(entity, skin, sprite)| {
            let member = skin.shared_member?;
            let mut parents = Vec::new();
            let mut next = entity;
            while let Some(parent) = world.get::<ParentEntity>(next).map(|parent| parent.0) {
                if parent == entity || parents.contains(&parent) { break; }
                parents.push(parent);
                next = parent;
            }
            Some((entity, member, skin.enabled, skin.rig_guid.is_some() || !skin.rig_path.is_empty(),
                sprite.map(|sprite| sprite.draw_mode), parents))
        }).collect()
    } else {
        Vec::new()
    };
    members.sort_unstable_by_key(|(entity, ..)| *entity);
    let mut republish = false;
    let changed = force || !world.contains_resource::<SpritePartRuntime2D>() || stamp.revision != state.asset_index_revision || stamp.roots != roots || stamp.members != members;
    if changed || ((!roots.is_empty() || !members.is_empty()) && stamp.checked.is_none_or(|time| time.elapsed() >= Duration::from_millis(750))) {
        if roots.is_empty() && members.is_empty() {
            republish = !stamp.members.is_empty();
            let had_runtime = !stamp.roots.is_empty() || !stamp.members.is_empty()
                || world.get_resource::<SpritePartRuntime2D>().is_some_and(|runtime| !runtime.is_empty());
            if had_runtime {
                if force { SpritePartRuntime2D::prepare(world, &state.project_root); }
                else { SpritePartRuntime2D::load(world, &state.project_root); }
            } else if !world.contains_resource::<SpritePartRuntime2D>() {
                world.insert_resource(SpritePartRuntime2D::default());
            }
            stamp.faults.clear();
            stamp.revision = state.asset_index_revision;
            stamp.roots.clear();
            stamp.members.clear();
            stamp.disk.clear();
        } else {
            let modified = |path: &std::path::Path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
            let disk: Vec<_> = state.asset_index.iter().filter(|asset| {
                if roots.is_empty() { return false; }
                let name = asset.path.to_string_lossy().to_ascii_lowercase();
                name.ends_with(".spriteskeleton.ron") || name.ends_with(".spriteparts.ron") || asset.path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "tga" | "webp"))
            }).map(|asset| (asset.path.clone(), modified(&asset.path), modified(&me_asset::AssetMeta::sidecar_path(&asset.path)))).collect();
            if changed || stamp.disk != disk {
                republish = !stamp.members.is_empty() || !members.is_empty();
                if force { SpritePartRuntime2D::prepare(world, &state.project_root); }
                else { SpritePartRuntime2D::load(world, &state.project_root); }
                let faults: HashSet<_> = world.resource::<SpritePartRuntime2D>().binding_faults().iter().cloned().collect();
                for fault in faults.difference(&stamp.faults) {
                    state.log("ERR", format!("Shared Sprite member #{} {:?}: {:?}", fault.member_id, fault.selection, fault.reason));
                }
                stamp.faults = faults;
                stamp.revision = state.asset_index_revision;
                stamp.roots = roots;
                stamp.members = members;
                stamp.disk = disk;
            }
        }
        stamp.checked = Some(Instant::now());
    }
    world.insert_resource(stamp);
    republish
}
