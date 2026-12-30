use super::*;
use super::replay::disabled_action;
use me_scene::{PrefabSourceRegistry, SerializedPrefabLink, prefab_instance::nested::{MAX_NESTED_DEPTH, NestedPrefabFailure as Failure, NestedPrefabIssue, scene_position}};

pub(super) const MODES: [&str; 8] = ["self-cycle", "two-cycle", "depth", "variant-source", "missing", "foreign-guid", "illegal-path", "topology"];

pub(super) fn check(replay: &mut Replay<'_>, mode: &str) -> Result {
    let scene = replay.snapshot("before-fault")?;
    let selected_id = replay.truth.slots[2].reference_target;
    let selected = replay.editor.select(selected_id)?;
    let parent = replay.asset_path("P");
    let child = replay.asset_path("C");
    let sidecar = AssetMeta::sidecar_path(&child);
    let originals = [&parent, &child, &sidecar].map(fs::read);
    let [p_bytes, c_bytes, c_meta] = originals;
    let (p_bytes, c_bytes, c_meta) = (p_bytes?, c_bytes?, c_meta?);
    let before = replay.fingerprints()?;
    let extra = inject(replay, mode)?;
    let injected = replay.fingerprints()?;
    let extra_digest = asset_pairs(&extra)?;
    replay.rescan()?;
    let registry = replay.editor.app.world.resource::<PrefabSourceRegistry>();
    let source = replay.truth.assets["P"].source();
    let entry = registry.get(&source).ok_or("missing parent Prefab")?;
    if mode == "variant-source" {
        let path = format!("{PACK}/Prefabs/V.prefab.ron");
        let variant = PrefabSourceRef { guid: Some(AssetGuid::from_hash(path.as_bytes())), path };
        let child = replay.truth.assets["C"].source();
        let nested = entry.nested.as_ref().ok_or("missing nested variant positions")?;
        let dependencies = entry.dependencies().map(PrefabSourceRef::from).collect::<Vec<_>>();
        require(nested.positions.len() == 2 && nested.positions.values().all(|position| position.child == variant)
            && dependencies.len() == 2 && dependencies.contains(&variant) && dependencies.contains(&child), "nested variant dependencies or positions changed")?;
        require(scene_position(&replay.editor.app.world, selected).is_some_and(|position| position.issue.is_none() && position.child == variant)
            && replay.editor.scene().entities == scene.entities, "empty variant changed nested materialization or lost its identity")?;
        require(replay.fingerprints()? == injected && asset_pairs(&extra)? == extra_digest, "variant rescan changed author files")?;
        replay.note("variant-source", json!({"positions": 2, "dependencies": dependencies, "additional_asset": extra_digest}));
        fs::write(&parent, p_bytes)?;
        for path in extra {
            fs::remove_file(AssetMeta::sidecar_path(&path))?;
            fs::remove_file(path)?;
        }
        replay.rescan()?;
        require(replay.editor.entity(selected_id)? == selected && scene_position(&replay.editor.app.world, selected).is_some_and(|position| position.child == child && position.issue.is_none())
            && replay.editor.scene().entities == scene.entities && replay.fingerprints()? == before, "restoring the original nested source changed the scene or authors")?;
        return Ok(());
    }
    let issue = entry.nested_issue.as_ref().ok_or("rescan did not report a nested source failure")?.clone();
    let after_scan = replay.fingerprints()?;
    let text = replay.text(&["InspPrefabBanner", "PrefabSource", "PrefabNested", "PrefabOverridesBtn"]);
    replay.note("fault", json!({"mode": mode, "diagnostic": issue.to_string(), "position": issue.position, "parent": issue.parent, "child": issue.child,
        "before": before, "injected": injected, "after_rescan": after_scan, "inspector": text, "additional_asset": extra_digest}));
    let reason = match (&issue.failure, mode) {
        (Failure::Cycle(chain), "self-cycle") => chain.iter().map(|source| source.guid).collect::<Vec<_>>() == [source.guid, source.guid],
        (Failure::Cycle(chain), "two-cycle") => chain.iter().map(|source| source.guid).collect::<Vec<_>>() == [source.guid, Some(replay.truth.assets["C"].guid), source.guid],
        (Failure::Depth, "depth") | (Failure::Missing, "missing")
        | (Failure::GuidConflict(_), "foreign-guid") | (Failure::InvalidPath(_), "illegal-path") | (Failure::Topology(_), "topology") => true,
        _ => false,
    };
    let outer_position = replay.truth.slots[0].position_id;
    let c = replay.truth.assets["C"].source();
    let (expected_parent, expected_position, expected_child) = match mode {
        "self-cycle" => (source.clone(), outer_position, source.clone()),
        "two-cycle" => (c, replay.truth.child_reference.target, source.clone()),
        "depth" => (depth_source(MAX_NESTED_DEPTH - 2), depth_member(MAX_NESTED_DEPTH - 1), depth_source(MAX_NESTED_DEPTH - 1)),
        "illegal-path" => (source.clone(), outer_position, PrefabSourceRef { guid: None, path: "../../outside.prefab.ron".into() }),
        _ => (source.clone(), outer_position, c),
    };
    require(reason && issue.parent == expected_parent && issue.position == expected_position && issue.child == expected_child,
        format!("unexpected {mode} diagnostic: {issue}"))?;
    require(scene_position(&replay.editor.app.world, selected).is_some_and(|position| position.issue.is_some() && position.ancestry.is_empty()),
        "nested Inspector lost the failed position identity or kept a resolved ancestry")?;
    require(replay.editor.scene().entities == scene.entities, "fault changed materialized values, stable IDs or override keys")?;
    require(after_scan == injected && asset_pairs(&extra)? == extra_digest, "fault rescan wrote author files")?;
    let ui = invalid_feedback(replay, selected_id, &issue);
    fs::write(&parent, p_bytes)?;
    for path in extra {
        fs::remove_file(AssetMeta::sidecar_path(&path))?;
        fs::remove_file(path)?;
    }
    let recovered = if mode == "missing" { child.with_file_name("C-restored.prefab.ron") } else { child };
    fs::write(&recovered, c_bytes)?;
    fs::write(AssetMeta::sidecar_path(&recovered), c_meta)?;
    let recovery_input = replay.fingerprints()?;
    let recovered_pair = asset_pair(&recovered)?;
    replay.editor.select(selected_id)?;
    replay.click(RESCAN)?;
    let identities = replay.snapshot("recovered")?;
    let position = scene_position(&replay.editor.app.world, selected).ok_or("recovered position missing")?;
    require(replay.editor.entity(selected_id)? == selected && position.issue.is_none()
        && position.child.guid == Some(replay.truth.assets["C"].guid)
        && position.child.path == replay.editor.state.rel_path(&recovered), "same-GUID recovery did not preserve the live position identity")?;
    require(identities.entities == scene.entities, "recovery changed materialization or override keys")?;
    require(replay.fingerprints()? == recovery_input && asset_pair(&recovered)? == recovered_pair, "recovery rescan wrote author files")?;
    replay.note("same-guid-recovery", json!({"resolved_child": replay.editor.state.rel_path(&recovered), "inputs_unchanged": true, "files": recovery_input}));
    replay.colors("recovered", "PN-01", false)?;
    ui
}

fn invalid_feedback(replay: &mut Replay<'_>, selected_id: u64, issue: &NestedPrefabIssue) -> Result {
    for (size, width) in [([1600, 900], 360.0), ([880, 640], 200.0)] {
        replay.editor.layout(size, width);
        replay.editor.select(selected_id)?;
        replay.frame("invalid-source", size, width)?;
        let text = replay.text(&["InspPrefabBanner", "PrefabSource", "PrefabNested", "PrefabOverridesBtn"]);
        if issue.failure == Failure::Missing {
            let banner = replay.visible_text("InspectorBody", &["PrefabNestedUnavailable", "InspPrefabBanner::stored", "PrefabNestedIssue::",
                "PrefabNestedIssueChild", "PrefabOverridesBtn::lbl", "PrefabRescanSourceBtn::lbl"])?;
            replay.note("missing-source-banner", json!({"width": width, "text": banner, "issue": issue.to_string()}));
            require(banner.contains("Nested dependency unavailable") && banner.contains("Stored (1)")
                && banner.contains("Revert & Apply disabled while the nested dependency is unavailable")
                && banner.contains(&format!("Position #{} · Child Prefab missing", issue.position))
                && banner.replace(' ', "").contains(&format!("C:{}", issue.child.path).replace(' ', "")) && !text.contains("Corrupt Prefab"),
                format!("{width} px missing-source banner omitted the dependency diagnosis: {banner}"))?;
            let before = replay.fingerprints()?;
            replay.click(RESCAN)?;
            require(replay.text(&["PrefabNestedUnavailable"]).contains("Nested dependency unavailable"), "rescan cleared the missing dependency before C was restored")?;
            require(replay.fingerprints()? == before, "missing-source rescan wrote author files")?;
        }
        replay.click("PrefabOverridesBtn")?;
        replay.frame("stored-overrides", size, width)?;
        disabled_action(replay, "PrefabPopupRevertAllBtn")?;
        disabled_action(replay, "PrefabPopupApplyAllBtn")?;
        replay.editor.key(winit::keyboard::KeyCode::Escape);
        require(text.contains("Stored"), format!("failed source omitted Stored status: {text}"))?;
    }
    Ok(())
}

fn asset_pair(path: &Path) -> Result<[String; 2]> {
    let data = fs::read(path)?;
    let meta = fs::read(AssetMeta::sidecar_path(path))?;
    Ok([blake3::hash(&data).to_hex().to_string(), blake3::hash(&meta).to_hex().to_string()])
}

fn asset_pairs(paths: &[PathBuf]) -> Result<Vec<[String; 2]>> {
    paths.iter().map(|path| asset_pair(path)).collect()
}

fn inject(replay: &Replay<'_>, mode: &str) -> Result<Vec<PathBuf>> {
    let parent_path = replay.asset_path("P");
    let child_path = replay.asset_path("C");
    let parent_ref = replay.truth.assets["P"].source();
    let child_ref = replay.truth.assets["C"].source();
    let mut parent = load_prefab(&parent_path)?;
    let mut child = load_prefab(&child_path)?;
    match mode {
        "missing" => {
            fs::remove_file(AssetMeta::sidecar_path(&child_path))?;
            fs::remove_file(&child_path)?;
        }
        "foreign-guid" => {
            let mut meta: AssetMeta = ron::de::from_bytes(&fs::read(AssetMeta::sidecar_path(&child_path))?)?;
            meta.guid = AssetGuid::from_hash(b"prefab-nested-foreign-guid");
            meta.write(&child_path)?;
        }
        "topology" => {
            let control = child.entities.iter_mut().find(|row| row.stable_id == replay.truth.child_reference.member).ok_or("missing C slider record")?;
            control.parent_id = Some(replay.truth.child_reference.target);
            write_prefab(&child_path, &child)?;
        }
        "self-cycle" | "variant-source" | "illegal-path" => {
            let mut extra = None;
            let source = match mode {
                "self-cycle" => parent_ref,
                "variant-source" => {
                    let path = child_path.with_file_name("V.prefab.ron");
                    let (path_hint, meta) = new_source(replay, &path)?;
                    let variant = me_scene::prefab_variant::PrefabVariantDocument { schema_version: parent.schema_version, name: "V".into(), base: child_ref, patches: Vec::new() };
                    fs::write(&path, ron::to_string(&variant)?)?;
                    extra = Some(path);
                    PrefabSourceRef { guid: Some(meta.guid), path: path_hint }
                }
                _ => PrefabSourceRef { guid: None, path: "../../outside.prefab.ron".into() },
            };
            for link in parent.entities.iter_mut().filter_map(|row| row.prefab_link.as_mut()) { link.source = source.clone(); }
            write_prefab(&parent_path, &parent)?;
            return Ok(extra.into_iter().collect());
        }
        "two-cycle" => {
            let graphic = child.entities.iter_mut().find(|row| row.stable_id == replay.truth.child_reference.target).ok_or("missing C image")?;
            graphic.prefab_link = Some(SerializedPrefabLink { source: parent_ref, instance_root_id: graphic.stable_id,
                source_entity_id: parent.entities[0].stable_id, overridden_fields: Default::default() });
            write_prefab(&child_path, &child)?;
        }
        "depth" => return inject_depth(replay, &child_path, child),
        _ => return Err(format!("unknown fault {mode}").into()),
    }
    Ok(Vec::new())
}

fn depth_member(index: usize) -> u64 { 1000 + index as u64 }

fn depth_source(index: usize) -> PrefabSourceRef {
    let path = format!("{PACK}/Prefabs/Depth-{index:02}.prefab.ron");
    PrefabSourceRef { guid: Some(AssetGuid::from_hash(path.as_bytes())), path }
}

fn inject_depth(replay: &Replay<'_>, child_path: &Path, mut child: PrefabAsset) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut subtree: Option<(PrefabSourceRef, Vec<EntityRecord>)> = None;
    for index in (0..MAX_NESTED_DEPTH).rev() {
        let expected = depth_source(index);
        let path = replay.project.join(&expected.path);
        let mut root = child.entities[0].clone();
        root.stable_id = depth_member(index);
        let mut entities = vec![root];
        if let Some((source, rows)) = subtree {
            let host = entities[0].stable_id;
            attach(&mut entities, host, 0, source, rows);
        }
        let document = PrefabAsset { schema_version: child.schema_version, name: format!("Depth {index}"), entities };
        let source = publish_prefab(replay, &path, &document)?;
        require(source == expected, "depth fixture path or GUID mismatch")?;
        paths.push(path);
        subtree = Some((source, document.entities));
    }
    let (source, rows) = subtree.ok_or("depth fixture is empty")?;
    let root = child.entities[0].stable_id;
    attach(&mut child.entities, root, 2, source, rows);
    write_prefab(child_path, &child)?;
    Ok(paths)
}

fn attach(entities: &mut Vec<EntityRecord>, host: u64, order: u32, source: PrefabSourceRef, mut rows: Vec<EntityRecord>) {
    let position = rows[0].stable_id;
    rows[0].parent_id = Some(host);
    rows[0].sibling_index = order;
    for row in &mut rows {
        row.prefab_link = Some(SerializedPrefabLink { source: source.clone(), instance_root_id: position,
            source_entity_id: row.stable_id, overridden_fields: Default::default() });
    }
    entities.extend(rows);
}

fn new_source(replay: &Replay<'_>, path: &Path) -> Result<(String, AssetMeta)> {
    let relative = replay.editor.state.rel_path(path);
    let meta = AssetMeta::for_path(&relative, ImporterKind::Prefab);
    meta.write(path)?;
    Ok((relative, meta))
}
