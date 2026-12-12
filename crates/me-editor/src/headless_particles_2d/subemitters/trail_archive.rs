use super::{Editor, Path, Result, require};
use crate::particle_preview::{self, Playback};
use me_asset::{AssetMeta, ImporterKind};
use me_vfx::{ParticleRuntime2D, ParticleSystem2D};
use serde_json::{Value, json};
use std::{fs, time::Instant};

pub(super) fn save_reopen(editor: &mut Editor, path: &Path) -> Result<Value> {
    let artifacts = std::env::current_dir()?.join("tmp/docs-artifacts").canonicalize()?;
    require(path.starts_with(&artifacts), "save/reopen needs a disposable scene under tmp/docs-artifacts")?;
    let sidecar = AssetMeta::sidecar_path(path);
    let relative = editor.state.rel_path(path);
    let guid = AssetMeta::read(path, &relative, ImporterKind::Scene)?.guid;
    let meta = fs::read(&sidecar)?;
    let original = fs::read(path)?;
    editor.state.open_scene_document(path, &mut editor.app)?;
    let count = check_closed(editor)?;
    require(fs::read(path)? == original && fs::read(&sidecar)? == meta, "opening the archive changed source bytes or sidecar")?;

    editor.state.save_current_scene(&mut editor.app);
    let saved = fs::read(path)?;
    require(original != saved && fs::read(&sidecar)? == meta, "explicit Save did not migrate the scene or preserve its sidecar")?;
    editor.state.open_scene_document(path, &mut editor.app)?;
    require(check_closed(editor)? == count && fs::read(path)? == saved && fs::read(&sidecar)? == meta
        && AssetMeta::read(path, &relative, ImporterKind::Scene)?.guid == guid, "reopen changed the saved archive, GUID or emitter count")?;

    // Export the migrated BIN's source data for the same-scene missing-field and explicit-None controls.
    let ron = if path.extension().is_some_and(|ext| ext == "bin") {
        let ron = path.with_extension("ron");
        require(!ron.exists() && !AssetMeta::sidecar_path(&ron).exists(), "archive RON export already exists")?;
        me_scene::save_scene_ron(&ron, &me_scene::load_scene_bin(path)?)?;
        Some(ron.file_name().unwrap().to_string_lossy().into_owned())
    } else { None };
    Ok(json!({ "guid": guid, "emitters": count, "ready_frame": 0, "original_blake3": blake3::hash(&original).to_hex().to_string(),
        "saved_blake3": blake3::hash(&saved).to_hex().to_string(), "sidecar_blake3": blake3::hash(&meta).to_hex().to_string(), "exported_ron": ron }))
}

fn check_closed(editor: &mut Editor) -> Result<usize> {
    let mut query = editor.app.world.query::<(&me_scene::SceneName, &ParticleSystem2D)>();
    let emitters: Vec<_> = query.iter(&editor.app.world).collect();
    require(!emitters.is_empty() && emitters.iter().all(|(_, config)| config.trails.is_none()), "legacy trails must load disabled")?;
    let count = emitters.len();
    let name = emitters[0].0.0.clone();
    editor.select(&name)?;
    particle_preview::sync(&mut editor.state, &mut editor.app, Instant::now());
    let preview = &editor.state.particle_preview;
    require(preview.playback() == Playback::Ready && preview.frame() == 0 && preview.trail_stats().is_none()
        && !editor.state.scene_dirty && !editor.app.world.contains_resource::<ParticleRuntime2D>(), "legacy scene did not reopen at Ready F0")?;
    Ok(count)
}
