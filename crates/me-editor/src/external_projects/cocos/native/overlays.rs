//! Mount already converted Prefabs as independently editable instances in the host scene.
use super::{convert::HOST_CANVAS, error, ports::Ports};
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::World;
use me_scene::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, SceneAsset};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Overlay {
    scene: String,
    prefab: String,
    active: bool,
}

pub(super) fn validate(overlays: &[Overlay], documents: &[String]) -> Result<(), String> {
    if overlays.len() > 64 {
        return Err("Expected at most 64 scene overlays".into());
    }
    let mut seen = HashSet::new();
    for overlay in overlays {
        if !documents.contains(&overlay.scene)
            || !documents.contains(&overlay.prefab)
            || !overlay.prefab.to_ascii_lowercase().ends_with(".prefab")
            || overlay.scene == overlay.prefab
            || !seen.insert((&overlay.scene, &overlay.prefab))
        {
            return Err(format!(
                "Invalid or duplicate overlay selection: {} <- {}",
                overlay.scene, overlay.prefab
            ));
        }
    }
    Ok(())
}

pub(super) fn apply(
    project: &Path,
    overlays: &[Overlay],
    ports: &Ports,
) -> Result<HashMap<String, usize>, String> {
    let mut by_scene = BTreeMap::<&str, Vec<&Overlay>>::new();
    for overlay in overlays {
        by_scene.entry(&overlay.scene).or_default().push(overlay);
    }
    let mut counts = HashMap::new();
    for (document, overlays) in by_scene {
        let path = project.join(ports.scene_path(document)?);
        let mut scene = me_scene::load_scene_ron(&path).map_err(error)?;
        for overlay in overlays {
            let relative = format!(
                "assets/prefabs/{}.prefab.ron",
                ports.output_name(&overlay.prefab)?
            );
            let file = project.join(&relative);
            let prefab: PrefabAsset =
                ron::from_str(&fs::read_to_string(&file).map_err(error)?).map_err(error)?;
            let meta = AssetMeta::read(&file, &relative, ImporterKind::Prefab).map_err(error)?;
            let source = PrefabSourceRef {
                guid: Some(meta.guid),
                path: relative,
            };
            append(&mut scene, prefab, source, overlay.active)?;
        }
        me_scene::save_scene_ron(&path, &scene).map_err(error)?;
        if me_scene::load_scene_ron(&path).map_err(error)? != scene {
            return Err(format!(
                "Overlay composition changed during scene serialization: {document}"
            ));
        }
        counts.insert(document.to_owned(), scene.entities.len());
    }
    Ok(counts)
}

fn append(
    scene: &mut SceneAsset,
    prefab: PrefabAsset,
    source: PrefabSourceRef,
    active: bool,
) -> Result<(), String> {
    if !scene.entities.iter().any(|e| {
        e.stable_id == HOST_CANVAS
            && e.ui_canvas.is_some()
            && e.parent_id.is_none()
            && e.prefab_link.is_none()
    }) {
        return Err(format!(
            "{} requires a synthetic host Canvas for overlays",
            scene.name
        ));
    }
    let prefab = me_scene::upgrade_prefab(prefab).map_err(error)?;
    let root = &prefab.entities[0];
    let mut next_slot = 0;
    for child in scene
        .entities
        .iter()
        .filter(|e| e.parent_id == Some(HOST_CANVAS))
    {
        if child.name == root.name {
            return Err(format!(
                "Ambiguous overlay name under host Canvas: {}",
                root.name
            ));
        }
        next_slot = next_slot.max(
            child
                .sibling_index
                .checked_add(1)
                .ok_or("Host sibling index exhausted")?,
        );
    }
    if scene.entities.len().saturating_add(prefab.entities.len()) > 100_000 {
        return Err("Overlay composition exceeds 100000 records".into());
    }
    // Use the same allocator and link identities as dragging a Prefab into the Editor.
    // Project those identities onto serialized records so unrelated host components and
    // sparse authored fields never pass through an ECS capture/save round trip.
    let mut world = World::new();
    me_scene::format::try_restore_scene_snapshot(&mut world, scene).map_err(error)?;
    let spawned =
        me_scene::instantiate_linked_prefab(&mut world, &prefab, source, me_base::Vec3::ZERO)
            .map_err(error)?;
    let mut ids = HashMap::new();
    let mut links = HashMap::new();
    let mut occupied: HashSet<_> = scene.entities.iter().map(|r| r.stable_id).collect();
    for entity in spawned {
        let link = world
            .get::<PrefabInstanceNode>(entity)
            .ok_or("Overlay instance lost its Prefab link")?
            .serialized_link();
        let id = me_scene::scene_record_id(&world, entity)
            .ok_or("Overlay instance lost its document ID")?;
        if !occupied.insert(id) || ids.insert(link.source_entity_id, id).is_some() {
            return Err("Duplicate overlay instance identity".into());
        }
        links.insert(link.source_entity_id, link);
    }
    let root_id = root.stable_id;
    for template in &prefab.entities {
        let mut record = template.clone();
        record.stable_id = *ids
            .get(&template.stable_id)
            .ok_or("Missing overlay instance identity")?;
        me_scene::prefab_instance::remap_prefab_record_references(&mut record, &ids);
        let mut link = links
            .remove(&template.stable_id)
            .ok_or("Missing overlay source link")?;
        if link.instance_root_id != ids[&root_id] {
            return Err("Invalid overlay root link".into());
        }
        if template.stable_id == root_id {
            record.parent_id = Some(HOST_CANVAS);
            record.sibling_index = next_slot;
            record.active = active;
            if active != template.active {
                link.overridden_fields.insert("active".into());
            }
        }
        record.prefab_link = Some(link);
        record.prefab_audio_tracked = true;
        let differences =
            me_scene::prefab_diff::diff_prefab_instance(&record, Some(template), &ids)
                .map_err(error)?;
        for difference in differences {
            if template.stable_id != root_id
                || !matches!(
                    difference.field.as_str(),
                    "parent_id" | "sibling_index" | "active"
                )
            {
                return Err(format!(
                    "Unexpected overlay difference on {}: {}",
                    template.name, difference.field
                ));
            }
        }
        scene.entities.push(record);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::{AnimationTarget2D, SerializedAnimationBinding2D, SerializedAnimationPlayer2D};
    use serde_json::{Value, json};
    use std::ffi::OsString;

    #[test]
    fn imported_overlay_reopens_as_an_independent_inactive_sibling() {
        let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = temp.path().join("Source");
        let out = temp.path().join("Native");
        super::super::tests::fixture(&root);
        let host = "assets/Menu.prefab";
        let overlay = "assets/Cloud.prefab";
        let mut doc: Value = serde_json::from_slice(&fs::read(root.join(host)).unwrap()).unwrap();
        doc[1]["_name"] = json!("Cloud");
        doc[0]["_name"] = json!("Cloud");
        fs::write(root.join(overlay), doc.to_string()).unwrap();
        fs::write(
            root.join("assets/Cloud.prefab.meta"),
            json!({"uuid":"00000000-0000-4000-8000-000000000124","importer":"prefab"}).to_string(),
        )
        .unwrap();
        let recipe = temp.path().join("scene.meimport.json");
        let args: Vec<OsString> = vec![
            "--import-cocos".into(),
            root.into_os_string(),
            "--import-to".into(),
            out.clone().into_os_string(),
            "--import-recipe".into(),
            recipe.clone().into_os_string(),
        ];
        let choice = json!({"scene":host,"prefab":overlay,"active":false});
        let mut settings =
            json!({"schemaVersion":1,"documents":[host,overlay],"overlays":[choice]});
        for invalid in [
            json!([choice, choice]),
            json!([{"scene":host,"prefab":host,"active":false}]),
            json!([{"scene":host,"prefab":"assets/NotSelected.prefab","active":false}]),
        ] {
            settings["overlays"] = invalid;
            fs::write(&recipe, settings.to_string()).unwrap();
            assert!(super::super::parse(&args).is_err());
        }
        settings["overlays"] = json!([choice]);
        fs::write(&recipe, settings.to_string()).unwrap();
        super::super::import(&args).unwrap();
        let read_prefab = |name| -> PrefabAsset {
            ron::from_str(
                &fs::read_to_string(out.join(format!("assets/prefabs/{name}.prefab.ron"))).unwrap(),
            )
            .unwrap()
        };
        let template = read_prefab("Cloud");
        assert!(template.entities[0].active);
        assert_eq!(read_prefab("Menu").entities.len(), 2);
        let path = out.join("assets/scenes/Menu.mscene.ron");
        let mut scene = me_scene::load_scene_ron(&path).unwrap();
        let mut registry = me_scene::PrefabSourceRegistry::scan(&out).unwrap();
        let report =
            me_scene::prefab_diff::reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
        assert_eq!(report.resolved_instances, 2);
        let cloud = scene.entities.iter().find(|r| r.name == "Cloud").unwrap();
        assert_eq!(cloud.parent_id, Some(HOST_CANVAS));
        assert_eq!(cloud.sibling_index, 1);
        assert!(!cloud.active);
        let link = cloud.prefab_link.as_ref().unwrap();
        assert_eq!(link.source.path, "assets/prefabs/Cloud.prefab.ron");
        assert_eq!(link.instance_root_id, cloud.stable_id);
        assert!(link.overridden_fields.contains("active"));
        assert!(
            scene
                .entities
                .iter()
                .any(|r| r.name == "Title" && r.parent_id == Some(cloud.stable_id))
        );

        let source = link.source.clone();
        let cloud_id = cloud.stable_id;
        let edited = scene
            .entities
            .iter_mut()
            .find(|r| r.stable_id == cloud_id)
            .unwrap();
        edited.name = "Edited overlay".into();
        edited
            .prefab_link
            .as_mut()
            .unwrap()
            .overridden_fields
            .insert("name".into());
        me_scene::save_scene_ron(&path, &scene).unwrap();
        scene = me_scene::load_scene_ron(&path).unwrap();
        me_scene::prefab_diff::reconcile_scene_prefabs(&mut scene, &mut registry).unwrap();
        assert!(
            scene
                .entities
                .iter()
                .any(|r| r.stable_id == cloud_id && r.name == "Edited overlay" && !r.active)
        );
        assert_eq!(read_prefab("Cloud").entities[0].name, "Cloud");

        // Remap an authored animation slot when source IDs collide with this host's existing IDs.
        let mut animated = template;
        animated.entities[0].name = "Animated".into();
        animated.entities[0].animation_player_2d = Some(SerializedAnimationPlayer2D {
            bindings: vec![SerializedAnimationBinding2D {
                slot: 1,
                target: AnimationTarget2D::Entity(animated.entities[1].stable_id),
            }],
            ..Default::default()
        });
        let start = scene.entities.len();
        append(&mut scene, animated, source, false).unwrap();
        let instance = &scene.entities[start..];
        let target = &instance[0].animation_player_2d.as_ref().unwrap().bindings[0].target;
        assert_eq!(target, &AnimationTarget2D::Entity(instance[1].stable_id));
    }
}
