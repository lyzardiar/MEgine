use me_scene::{
    PrefabAsset, PrefabSourceRef, SceneAsset, SerializedPrefabLink,
    prefab_diff::diff_prefab_instance, upgrade_prefab,
};
use std::{collections::HashMap, path::Path};

/// Publish the imported UI subtree as a native source and link the host's existing records.
pub(super) fn with_prefab(
    project: &Path,
    relative: &str,
    scene: &SceneAsset,
    root_id: u64,
) -> Result<SceneAsset, String> {
    let mut positions = HashMap::new();
    let mut children = HashMap::<u64, Vec<usize>>::new();
    for (index, record) in scene.entities.iter().enumerate() {
        if positions.insert(record.stable_id, index).is_some() {
            return Err(format!("Duplicate scene entity ID {}", record.stable_id));
        }
        if let Some(parent) = record.parent_id {
            children.entry(parent).or_default().push(index);
        }
    }
    let root_index = *positions
        .get(&root_id)
        .ok_or_else(|| format!("Missing Prefab root {root_id}"))?;
    let root = &scene.entities[root_index];
    let mut stack = vec![root_index];
    let mut entities = Vec::new();
    while let Some(index) = stack.pop() {
        let record = &scene.entities[index];
        if record.prefab_link.is_some() {
            return Err(format!(
                "Imported entity {} is already linked to a Prefab",
                record.stable_id
            ));
        }
        if let Some(descendants) = children.remove(&record.stable_id) {
            stack.extend(descendants.into_iter().rev());
        }
        entities.push(record.clone());
    }
    // A host-relative parent and sibling slot are instance placement. Keep the actual
    // authored transform in the template, including the UI pivot and anchored position.
    entities[0].parent_id = None;
    entities[0].sibling_index = 0;
    let prefab = upgrade_prefab(PrefabAsset {
        schema_version: scene.schema_version,
        name: root.name.clone(),
        entities,
    })
    .map_err(|error| error.to_string())?;

    let ids = prefab
        .entities
        .iter()
        .map(|r| (r.stable_id, r.stable_id))
        .collect();
    let mut host = scene.clone();
    for source in &prefab.entities {
        let instance = &mut host.entities[positions[&source.stable_id]];
        let differs = instance != source;
        instance.prefab_link = Some(SerializedPrefabLink {
            source: PrefabSourceRef::default(),
            instance_root_id: root_id,
            source_entity_id: source.stable_id,
            overridden_fields: Default::default(),
        });
        instance.prefab_audio_tracked = true;
        if differs {
            // External entity references belong to the host. The native source upgrade
            // marks them missing there, so keep the original host binding as an override.
            let differences = diff_prefab_instance(instance, Some(source), &ids)
                .map_err(|error| error.to_string())?;
            instance.prefab_link.as_mut().unwrap().overridden_fields = differences
                .into_iter()
                .filter(|difference| !difference.is_root_placement)
                .map(|difference| difference.field.to_string())
                .collect();
        }
    }
    let text = ron::ser::to_string_pretty(&prefab, ron::ser::PrettyConfig::default())
        .map_err(|error| error.to_string())?;
    let asset = me_asset::create_prefab_asset(project, relative, text.as_bytes())
        .map_err(|error| error.to_string())?;
    // The host is not part of the Prefab. Record its design viewport as
    // authoring metadata so opening this asset from any scene preserves its
    // intended geometry even for a fully stretched (zero sizeDelta) root.
    if root.ui_canvas.is_none()
        && root.rect_transform.is_some()
        && let Some(parent) = root.parent_id.and_then(|id| positions.get(&id))
        && let Some(canvas) = scene.entities[*parent].ui_canvas
    {
        let mut meta = me_asset::AssetMeta::read(&asset.path, &asset.relative, me_asset::ImporterKind::Prefab)
            .map_err(|error| error.to_string())?;
        meta.prefab_canvas = Some(canvas.reference_resolution.map(|v| v.round() as u32));
        meta.write(&asset.path).map_err(|error| error.to_string())?;
    }
    let source = PrefabSourceRef::from(&asset);
    for record in &prefab.entities {
        host.entities[positions[&record.stable_id]]
            .prefab_link
            .as_mut()
            .unwrap()
            .source = source.clone();
    }
    Ok(host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::{
        CanvasEntityBinding, EntityRecord, PrefabSourceRegistry, RectTransform,
        SerializedUiNavigation,
    };

    fn record(id: u64, parent: Option<u64>) -> EntityRecord {
        let mut value: EntityRecord = ron::from_str(r#"(stable_id:1,name:"Node",tag:"",parent_id:None,translation:(0,0,0),rotation:(0,0,0,1),scale:(1,1,1))"#).unwrap();
        value.stable_id = id;
        value.parent_id = parent;
        value
    }

    #[test]
    fn converted_ui_prefab_keeps_host_placement_order_bindings_and_edits_on_reopen() {
        let folder = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let relative = "assets/prefabs/Panel.prefab.ron";
        let mut canvas = record(1, None);
        canvas.ui_canvas = Some(Default::default());
        let mut panel = record(7, Some(1));
        panel.name = "Panel".into();
        panel.sibling_index = 4;
        panel.translation = [7.0, 8.0, 0.0];
        panel.rect_transform = Some(RectTransform {
            anchored_position: [31.0, -13.0],
            ..Default::default()
        });
        let mut first = record(8, Some(7));
        first.active = false;
        first.ui_navigation = Some(SerializedUiNavigation {
            select_on_up: CanvasEntityBinding::Entity(9),
            select_on_down: CanvasEntityBinding::Entity(1),
            ..Default::default()
        });
        let mut last = record(9, Some(7));
        last.sibling_index = 1;
        let scene = SceneAsset {
            schema_version: me_scene::SCENE_SCHEMA_VERSION,
            name: "Host".into(),
            physics_2d: Default::default(),
            physics_3d: Default::default(),
            audio_startup_snapshot: None,
            entities: vec![canvas.clone(), last.clone(), panel.clone(), first.clone()],
        };
        let mut host = with_prefab(folder.path(), relative, &scene, 7).unwrap();
        let path = folder.path().join(relative);
        let source: PrefabAsset = ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            source
                .entities
                .iter()
                .map(|r| r.stable_id)
                .collect::<Vec<_>>(),
            [7, 8, 9]
        );
        assert_eq!(source.entities[0].parent_id, None);
        assert_eq!(source.entities[0].rect_transform, panel.rect_transform);
        assert_eq!(
            source.entities[1].ui_navigation.unwrap().select_on_down,
            CanvasEntityBinding::Missing(1)
        );
        assert!(me_asset::AssetMeta::sidecar_path(&path).is_file());
        let binding = host.entities[3].prefab_link.as_ref().unwrap();
        assert!(binding.source.guid.is_some());
        assert!(
            binding
                .overridden_fields
                .contains("ui_navigation.select_on_down")
        );
        // Use the same override tracking as an authored Inspector edit.
        let before = host.entities[1].clone();
        host.entities[1].name = "Changed".into();
        let edit = me_scene::prefab_diff::track_prefab_edits(
            &before,
            &host.entities[1],
            Some(&source.entities[2]),
            &HashMap::from([(7, 7), (8, 8), (9, 9)]),
        )
        .unwrap();
        host.entities[1]
            .prefab_link
            .as_mut()
            .unwrap()
            .overridden_fields = edit.overridden_fields;
        let scene_path = folder.path().join("assets/scenes/Host.mscene.ron");
        me_scene::save_scene_ron(&scene_path, &host).unwrap();
        let mut reopened = me_scene::load_scene_ron(&scene_path).unwrap();
        let mut registry = PrefabSourceRegistry::scan(folder.path()).unwrap();
        let report =
            me_scene::prefab_diff::reconcile_scene_prefabs(&mut reopened, &mut registry).unwrap();
        assert_eq!(report.resolved_instances, 1);
        assert_eq!(
            reopened
                .entities
                .iter()
                .map(|r| r.stable_id)
                .collect::<Vec<_>>(),
            [1, 9, 7, 8]
        );
        assert!(reopened.entities[0].prefab_link.is_none());
        assert_eq!(reopened.entities[1].name, "Changed");
        assert_eq!(reopened.entities[2].parent_id, Some(1));
        assert_eq!(reopened.entities[2].sibling_index, 4);
        assert_eq!(reopened.entities[2].translation, panel.translation);
        assert_eq!(reopened.entities[2].rect_transform, panel.rect_transform);
        assert!(!reopened.entities[3].active);
        assert_eq!(reopened.entities[3].ui_navigation, first.ui_navigation);
    }
}
