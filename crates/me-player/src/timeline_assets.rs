//! Lightweight `.mtimeline.ron` / `.mtimeline.bin` asset loader for standalone Player.

use me_anim::TimelineAsset;
use me_ecs::{Entity, With, World};
use me_scene::TimelineDirector;
use std::path::Path;
use std::sync::Arc;

/// Loads any unresolved `TimelineDirector` asset referenced by `asset_path` from `project`.
pub(crate) fn load_timeline_directors(world: &mut World, project: &Path) {
    let pending: Vec<(Entity, String)> = world
        .query_filtered::<(Entity, &TimelineDirector), With<TimelineDirector>>()
        .iter(world)
        .filter(|(_, director)| {
            director.loaded_asset.is_none() && !director.asset_path.trim().is_empty()
        })
        .map(|(entity, director)| (entity, director.asset_path.trim().to_owned()))
        .collect();

    for (entity, raw_path) in pending {
        let relative = match me_project::relative_path(Path::new(&raw_path)) {
            Ok(rel) => rel,
            Err(err) => {
                eprintln!("[me-player] timeline path rejected ({raw_path}): {err}");
                continue;
            }
        };
        let full_path = project.join(&relative);
        let bytes = match std::fs::read(&full_path) {
            Ok(bytes) => bytes,
            Err(err) => {
                eprintln!("[me-player] failed to read timeline {}: {err}", full_path.display());
                continue;
            }
        };
        match TimelineAsset::from_bytes(&bytes) {
            Ok(asset) => {
                if let Some(mut director) = world.get_mut::<TimelineDirector>(entity) {
                    director.loaded_asset = Some(Arc::new(asset));
                }
            }
            Err(err) => {
                eprintln!("[me-player] failed to parse timeline {raw_path}: {err}");
            }
        }
    }
}
