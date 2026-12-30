//! Read-only evidence for scene archives authored before Sprite IK.
use super::*;
use me_scene::{SceneAsset, load_scene_bin, load_scene_ron};

pub(super) fn run(output: &Path, project: &Path, manifest: &Path) -> VerifyResult {
    let paths: Vec<std::path::PathBuf> = serde_json::from_slice(&fs::read(manifest)?)?;
    let project = project.canonicalize()?;
    let mut rows = Vec::new();
    let mut failed = 0;
    for path in paths {
        let path = if path.is_absolute() { path } else { project.join(path) };
        match probe(&project, &path) {
            Ok((row, passed)) => { failed += usize::from(!passed); rows.push(row); }
            Err(error) => { failed += 1; rows.push(json!({"path": path, "error": error.to_string()})); }
        }
    }
    fs::write(output, serde_json::to_vec_pretty(&json!({"samples": rows, "failed": failed}))?)?;
    if failed > 0 || rows.is_empty() { return Err(format!("{failed} archive failures in {} samples", rows.len()).into()); }
    Ok(())
}

fn probe(project: &Path, path: &Path) -> Result<(Value, bool), Box<dyn std::error::Error>> {
    let before = fs::read(path)?;
    let binary = path.to_string_lossy().ends_with(".mscene.bin");
    let version = if binary && before.starts_with(me_scene::format::SCENE_BIN_MAGIC) { Some(me_scene::SCENE_SCHEMA_VERSION) } else if binary {
        before.strip_prefix(b"MSCENE").and_then(|bytes| std::str::from_utf8(bytes.get(..2)?).ok())
            .and_then(|v| v.parse::<u32>().ok()).or_else(|| (!before.starts_with(b"MSCENE")).then_some(2))
    } else {
        std::str::from_utf8(&before)?.split_once("schema_version:")
            .and_then(|(_, tail)| tail.trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
    };
    let before_hash = blake3::hash(&before).to_hex().to_string();
    let mut row = json!({"path": path, "encoding": if binary { "bin" } else { "ron" }, "source_version": version,
        "file_blake3_before": before_hash, "file_blake3_after": before_hash});
    let decoded = match if binary { load_scene_bin(path) } else { load_scene_ron(path) } {
        Ok(decoded) => decoded,
        Err(error) => {
            row["decode"] = json!({"ok": false, "error": error.to_string()});
            return Ok((row, false));
        }
    };
    row["decode"] = json!({"ok": true, "schema_version": decoded.schema_version, "entities": entities(&decoded)});
    let mut app = crate::build_editor_app(true);
    let mut state = crate::state::EditorState::default();
    state.project_root = project.to_owned();
    state.open_project_assets_dir(project.join("assets"));
    let dirty_before = state.scene_dirty;
    let loaded = state.open_scene_document(path, &mut app);
    let after = fs::read(path)?;
    row["file_blake3_after"] = json!(blake3::hash(&after).to_hex().to_string());
    row["bytes_unchanged"] = json!(before == after);
    if let Err(error) = loaded {
        row["editor_load"] = json!({"ok": false, "error": error});
        return Ok((row, false));
    }
    let reconciled = state.console_logs.iter().any(|log| log.message.starts_with("Updated Prefab instances from source"));
    let has_prefabs = decoded.entities.iter().any(|e| e.prefab_link.is_some());
    let snapshot = me_scene::capture_scene_document(&mut app.world, &decoded.name);
    row["editor_load"] = json!({"ok": true, "scene_dirty_before": dirty_before, "scene_dirty_after": state.scene_dirty,
        "has_prefabs": has_prefabs, "prefab_reconciled": reconciled, "entities": entities(&snapshot)});
    let empty = |s: &SceneAsset| s.entities.iter().all(|e| e.sprite_ik_2d.is_none());
    let passed = version.is_some_and(|v| (2..=62).contains(&v)) && before == after && !dirty_before
        && (!state.scene_dirty || (has_prefabs && reconciled)) && empty(&decoded) && empty(&snapshot);
    Ok((row, passed))
}

fn entities(scene: &SceneAsset) -> Value {
    json!(scene.entities.iter().map(|e| json!({"id": e.stable_id, "name": e.name,
        "prefab": e.prefab_link.is_some(), "sprite_ik_2d_present": e.sprite_ik_2d.is_some()})).collect::<Vec<_>>())
}
