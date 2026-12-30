use super::{Editor, Result, Step, Truth, require, string};
use crate::inspector_panel::prefab::origin_label;
use me_asset::AssetMeta;
use me_scene::{CanvasEntityBinding, PrefabSourceRegistry, PrefabSourceState, SceneAsset, prefab_variant::{PrefabVariantDocument, PrefabVariantOp}};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};

pub(super) fn hash_file(path: &Path) -> Result<String> {
    Ok(blake3::Hasher::new().update_reader(fs::File::open(path)?)?.finalize().to_hex().to_string())
}

pub(super) fn file_tree(root: &Path) -> Result<BTreeMap<String, Option<String>>> {
    fn visit(root: &Path, dir: &Path, hashes: &mut BTreeMap<String, Option<String>>) -> Result {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let relative = path.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            let kind = entry.file_type()?;
            if kind.is_dir() {
                hashes.insert(relative, None);
                visit(root, &path, hashes)?;
            } else {
                require(kind.is_file(), format!("unexpected fixture entry {}", path.display()))?;
                hashes.insert(relative, Some(hash_file(&path)?));
            }
        }
        Ok(())
    }
    let mut hashes = BTreeMap::new();
    if root.exists() {
        hashes.insert(".".into(), None);
        visit(root, root, &mut hashes)?;
    }
    Ok(hashes)
}

fn optional_hash(path: &Path) -> Result<Option<String>> {
    match path.try_exists()? {
        true => Ok(Some(hash_file(path)?)),
        false => Ok(None),
    }
}

fn code(truth: &Truth, color: [f32; 4]) -> Value {
    truth.palette_rgba.iter().find(|(_, rgba)| rgba.map(|value| f32::from(value) / 255.0) == color)
        .map_or_else(|| json!(color), |(name, _)| json!(name))
}

pub(super) struct Snapshot {
    pub scene: SceneAsset,
    pub assets: Value,
    pub state: Value,
    pub history: Value,
    files: BTreeMap<String, Option<String>>,
    slots: BTreeMap<String, Vec<me_scene::EntityRecord>>,
    entities: BTreeMap<u64, u64>,
    sources: Value,
    scene_blake3: String,
}

impl Snapshot {
    pub fn scene_hash(&self) -> &str { &self.scene_blake3 }

    pub fn read(truth: &Truth, editor: &mut Editor) -> Result<Self> {
        let scene = me_scene::capture_scene_document(&mut editor.app.world, "SixInstances");
        let root = editor.state.project_root.clone();
        let mut assets = json!({});
        let mut variant_keys = json!({});
        let mut variant_color = Value::Null;
        let mut v1_inherits_v2 = false;
        for (id, asset) in &truth.assets {
            let path = root.join(&asset.path);
            let sidecar = AssetMeta::sidecar_path(&path);
            let guid = if sidecar.try_exists()? {
                Some(ron::de::from_bytes::<AssetMeta>(&fs::read(&sidecar)?)?.guid.to_string())
            } else { None };
            assets[id] = json!({"path": asset.path, "guid": guid, "blake3": optional_hash(&path)?, "sidecar_blake3": optional_hash(&sidecar)?});
            if id != "B" && path.try_exists()? {
                // Inspect authored keys even when the resolver rejects the document version or its parent.
                let variant: PrefabVariantDocument = ron::de::from_bytes(&fs::read(&path)?)?;
                if id == "V1" { v1_inherits_v2 = variant.base == truth.asset("V2")?.source()?; }
                let mut keys = Vec::new();
                for patch in variant.patches {
                    require(patch.source_entity_id == truth.graphic.member, format!("{id} patches an unexpected member"))?;
                    for field in patch.fields {
                        if id == "V1" && field.key == truth.graphic.color_key {
                            let PrefabVariantOp::Set(value) = &field.op else { return Err("V1 color is not a Set patch".into()); };
                            variant_color = code(truth, ron::from_str(value.get_ron())?);
                        }
                        if id == "V2" && field.key == "tag" {
                            let PrefabVariantOp::Set(value) = &field.op else { return Err("V2 tag is not a Set patch".into()); };
                            require(ron::from_str::<String>(value.get_ron())? == truth.graphic.tags[id], "V2 tag patch changed")?;
                        }
                        keys.push(field.key);
                    }
                }
                variant_keys[id] = json!(keys);
            }
        }
        let mut colors = Vec::new();
        let mut origins = Vec::new();
        let mut local = Vec::new();
        let mut slots = BTreeMap::new();
        let mut entities = BTreeMap::new();
        let mut sources = json!({});
        let mut members = BTreeSet::new();
        let is_open = editor.state.active_scene_path.as_deref() == Some(root.join(&truth.scene).as_path());
        let graphic_member = truth.graphic.member;
        let destination_member = truth.reference.destination_member;
        require(truth.reference.field == "ui_slider.target_graphic", "unexpected fixture reference field")?;
        if is_open {
            for slot in &truth.instances {
                let root_id = *slot.members.get(&10).ok_or("missing root ID")?;
                let root_entity = editor.entity(root_id)?;
                let expected_source = truth.asset(&slot.source)?.source()?;
                let mut observed = Vec::new();
                for (&member, &id) in &slot.members {
                    require(members.insert(id), format!("scene ID {id} is reused"))?;
                    let row = super::super::walkthrough::record(&scene, id)?;
                    let entity = editor.entity(id)?;
                    entities.insert(id, entity.to_bits());
                    let link = editor.node(entity)?;
                    require(link.source == expected_source && link.source_entity_id == member && link.instance_root_id == root_id
                        && link.instance_root == root_entity, format!("wrong source or root identity for {} member {member}: {link:?}", slot.slot))?;
                    if member != 10 { require(row.parent_id == Some(root_id), format!("member {id} reparented"))?; }
                    if member == 10 {
                        let rect = row.rect_transform.as_ref().ok_or("root RectTransform missing")?;
                        let [x, y, w, h] = slot.rect;
                        require(rect.anchored_position == [x, -y] && rect.size_delta == [w, h],
                            format!("{} root placement changed", slot.slot))?;
                    }
                    let origin = if member == graphic_member {
                        let color = code(truth, row.ui_image.as_ref().ok_or("graphic Image missing")?.color);
                        colors.push(color.clone());
                        let color_origin = origin_label(&editor.app, entity, &truth.graphic.color_key);
                        origins.push(color_origin);
                        if link.overridden_fields.contains(&truth.graphic.color_key) { local.push(&slot.slot); }
                        let tag_origin = origin_label(&editor.app, entity, "tag");
                        let resolved = matches!(link.source_state, PrefabSourceState::Resolved { .. });
                        let expected_tag_origin = if resolved { truth.graphic.tag_origin[&slot.source].as_str() } else { "Stored" };
                        let tag_source = if resolved && slot.source == "V1" && v1_inherits_v2 { "V2" } else { &slot.source };
                        require(row.tag == truth.graphic.tags[tag_source] && tag_origin == expected_tag_origin,
                            format!("{} tag/origin changed: {:?} {tag_origin}", slot.slot, row.tag))?;
                        json!({"color": color, "color_origin": color_origin, "tag": row.tag, "tag_origin": tag_origin})
                    } else { Value::Null };
                    require(link.overridden_fields.is_empty() || (member == graphic_member && link.overridden_fields.len() == 1
                        && link.overridden_fields.contains(&truth.graphic.color_key)), format!("unexpected override keys for {id}: {:?}", link.overridden_fields))?;
                    let target = row.ui_slider.as_ref().map(|slider| slider.target_graphic);
                    let live_target = if member == truth.reference.member {
                        require(target == Some(CanvasEntityBinding::Entity(slot.members[&destination_member])), format!("member {id} binding escaped its instance: {target:?}"))?;
                        let runtime = editor.app.world.get::<me_scene::UiSlider>(entity).ok_or("live slider missing")?;
                        let live_target = runtime.target_graphic.target().and_then(|target| me_scene::scene_record_id(&editor.app.world, target));
                        require(live_target == Some(slot.members[&destination_member]), format!("member {id} live binding escaped its instance"))?;
                        live_target
                    } else { None };
                    observed.push(json!({
                        "scene_id": id, "entity_bits": entity.to_bits(), "root_id": root_id, "member": member, "source_guid": asset_guid(link.source.guid),
                        "source_path": link.source.path, "source_state": format!("{:?}", link.source_state), "override_keys": link.overridden_fields,
                        "resolved_guid": asset_guid(link.source_state.resolved_source().and_then(|source| source.guid)),
                        "target_graphic": target, "live_target_graphic_id": live_target, "fields": origin,
                    }));
                }
                let registry = editor.app.world.resource::<PrefabSourceRegistry>();
                let entry = registry.get(&expected_source).ok_or("registry lost a linked source")?;
                let issue = entry.variant_issue.as_ref().map(ToString::to_string);
                sources[&slot.slot] = json!({"members": observed, "variant_issue": issue});
                slots.insert(slot.slot.clone(), scene.entities.iter().filter(|row| slot.members.values().any(|id| *id == row.stable_id)).cloned().collect());
            }
            require(scene.entities.iter().filter(|row| row.prefab_link.is_some()).count() == members.len(), "unexpected linked scene members")?;
        }
        let state = json!({"colors": colors, "color_origin": origins, "local_color_overrides": local, "variant_keys": variant_keys, "variant_color": variant_color});
        let scene_bytes = ron::to_string(&scene)?;
        let scene_meta = fs::read(AssetMeta::sidecar_path(&root.join(&truth.scene)))?;
        require(ron::de::from_bytes::<AssetMeta>(&scene_meta)?.guid.to_string() == truth.scene_guid, "scene sidecar GUID changed")?;
        let mut files = file_tree(&root.join(super::FIXTURE))?.into_iter()
            .map(|(path, hash)| (format!("{}/{path}", super::FIXTURE), hash)).collect::<BTreeMap<_, _>>();
        files.insert(me_project::PROJECT_FILE.into(), Some(hash_file(&root.join(me_project::PROJECT_FILE))?));
        Ok(Self { scene, assets, state, history: editor.history_receipt(), files, slots, entities, sources,
            scene_blake3: blake3::hash(scene_bytes.as_bytes()).to_hex().to_string() })
    }

    pub fn receipt(&self) -> Value {
        json!({"state": self.state, "slots": self.sources, "files": self.assets, "author_tree": self.files,
            "scene_blake3": self.scene_blake3, "history": self.history})
    }

    pub fn same_content(&self, expected: &Self) -> Result {
        require(self.scene == expected.scene && self.files == expected.files && self.entities == expected.entities && self.sources == expected.sources,
            "scene, file content, identities or field sources differ from the transaction checkpoint")
    }

    pub fn unchanged(&self, expected: &Self) -> Result {
        self.same_content(expected)?;
        require(self.history == expected.history, "blocked action moved history or changed dirty state")
    }

    pub fn check(&self, truth: &Truth, before: &Self, step: &Step, extra: &Value) -> Result {
        let action = string(&step.operation, "action")?;
        let mut actual = self.state.clone();
        let changed_assets = truth.assets.keys().filter(|key| self.assets[*key]["blake3"] != before.assets[*key]["blake3"]).collect::<Vec<_>>();
        let sidecars_unchanged = truth.assets.keys().all(|key| self.assets[key]["sidecar_blake3"] == before.assets[key]["sidecar_blake3"]);
        let affected_slots = truth.instances.iter().filter(|slot| self.slots.get(&slot.slot) != before.slots.get(&slot.slot)).map(|slot| &slot.slot).collect::<Vec<_>>();
        let del = |slot: &Value, stack: &str| slot[stack].as_i64().unwrap_or_default();
        actual["history_delta"] = json!(del(&self.history, "undo") - del(&before.history, "undo"));
        actual["changed_assets"] = json!(changed_assets);
        actual["sidecars_unchanged"] = json!(sidecars_unchanged);
        actual["affected_slots"] = json!(affected_slots);
        actual["check_identities"] = json!(self.entities.len() == 18 && (before.entities.is_empty() || self.entities == before.entities));
        actual["scene_unchanged"] = json!(self.scene == before.scene && self.entities == before.entities);
        actual["preserves_materialization"] = actual["scene_unchanged"].clone();
        if step.expect.get("variant_status").is_some() || step.expect.get("diagnostic").is_some() {
            actual["variant_status"] = json!(super::invalid::diagnostic_in(&self.sources["A1"]["variant_issue"]));
            actual["diagnostic"] = actual["variant_status"].clone();
        } else {
            for (id, asset) in &truth.assets {
                require(self.assets[id]["guid"] == asset.guid, format!("{id} sidecar does not match the fixture GUID"))?;
            }
        }
        for slot in &truth.instances {
            let source = &self.sources[&slot.slot];
            let guid = &truth.asset(&slot.source)?.guid;
            let expected = if step.expect.get("variant_status").is_some() && slot.source != "B"
                || step.id == "two-cycle" && slot.source == "V2"
                || step.expect.get("diagnostic").is_some() && slot.source == "V1" {
                let expected = step.expect.get("variant_status").unwrap_or(&step.expect["diagnostic"]);
                require(json!(super::invalid::diagnostic_in(&source["variant_issue"])) == *expected,
                    format!("{} did not report the expected failure: {}", slot.slot, source["variant_issue"]))?;
                Value::Null
            } else if slot.source == "B" && matches!(step.id.as_str(), "missing" | "edit-while-missing" | "foreign-guid") {
                // The ordinary B0 link retains its authored GUID while the legacy resolver may use its path hint.
                self.assets["B"]["guid"].clone()
            } else { json!(guid) };
            require(source["members"].as_array().is_some_and(|members| members.iter().all(|member| member["resolved_guid"] == expected)),
                format!("{} resolved GUID disagrees with the expected source state", slot.slot))?;
        }
        if step.expect.get("base_identity_conflict").is_some() {
            actual["base_identity_conflict"] = json!(self.assets["B"]["guid"].as_str().is_some_and(|guid| guid != truth.assets["B"].guid)
                && actual["variant_status"] == "GuidConflict");
        }
        if step.expect.get("color_origin").is_some_and(Value::is_null) {
            let stored = actual["color_origin"].as_array().is_some_and(|origins| origins.iter().zip(&truth.instances).all(|(origin, slot)| {
                if actual["local_color_overrides"].as_array().is_some_and(|keys| keys.contains(&json!(slot.slot))) { origin == "Instance" }
                else if slot.source == "B" && step.id == "foreign-guid" { origin == "Base" || origin == "Stored" }
                else { origin == "Stored" }
            }));
            require(stored, format!("invalid sources did not expose stored origins: {}", actual["color_origin"]))?;
            actual["color_origin"] = Value::Null;
        }
        for (key, expected) in step.expect.as_object().ok_or("expected a truth object")? {
            let observed = actual.get(key).or_else(|| extra.get(key)).ok_or_else(|| format!("unobserved expectation {key}"))?;
            require(observed == expected, format!("{key}: observed {observed}, expected {expected}"))?;
        }
        if step.expect["history_delta"] == 1 || action == "edit_instance_color" {
            require(actual["history_delta"] == 1 && self.history["redo"] == 0 && self.history["dirty"] == true,
                "scene edit did not commit exactly one undoable transaction")?;
        } else if !matches!(action, "undo" | "redo") {
            require(self.history["undo_stack"] == before.history["undo_stack"] && self.history["redo_stack"] == before.history["redo_stack"],
                "read, refresh, or rejected action changed the transaction stacks")?;
        }
        if action != "open" {
            require(self.entities == before.entities, "live instance identities changed")?;
        }
        let expected_changed: &[&str] = match action {
            "edit_base_color" | "inject" | "restore_base" => &["B"],
            "apply_instance_field" | "revert_variant_field" => &["V1"],
            "inject_and_cook" => if step.id == "two-cycle" { &["V1", "V2"] } else { &["V1"] },
            _ => &[],
        };
        if !matches!(action, "undo" | "redo") {
            require(changed_assets.iter().map(|key| key.as_str()).eq(expected_changed.iter().copied()), format!("unexpected asset writes: {changed_assets:?}"))?;
        }
        if action != "inject" && action != "restore_base" {
            require(sidecars_unchanged, "a Prefab sidecar changed")?;
        }
        let mut allowed_files = changed_assets.iter().map(|id| truth.assets[*id].path.clone()).collect::<Vec<_>>();
        if matches!(action, "inject" | "restore_base") {
            allowed_files.push(format!("{}.meta", truth.assets["B"].path));
            let base_guid = &self.assets["B"]["guid"];
            match step.id.as_str() {
                "missing" => require(base_guid.is_null(), "missing B still has a sidecar")?,
                "foreign-guid" => require(base_guid.as_str().is_some_and(|guid| guid != truth.assets["B"].guid), "foreign B used the original GUID")?,
                "same-guid" => require(base_guid == &truth.assets["B"].guid, "recovered B did not restore its original GUID")?,
                _ => return Err("unexpected base injection step".into()),
            }
        }
        require(self.files.keys().chain(before.files.keys()).all(|path| self.files.get(path) == before.files.get(path) || allowed_files.contains(path)),
            "a scene, sidecar, or unrelated author file changed outside the fixture operation")?;
        if action == "edit_base_color" || action == "restore_base" {
            let observed: [f32; 4] = serde_json::from_value(extra["base_color"].clone())?;
            require(observed == truth.color(string(&step.operation, "color")?)?, "base file color disagrees with the operation")?;
        }
        Ok(())
    }
}

fn asset_guid(guid: Option<me_base::AssetGuid>) -> Option<String> { guid.map(|guid| guid.to_string()) }

pub(super) fn capture(truth: &Truth, editor: &mut Editor, colors: &Value, save: Option<&Path>) -> Result<(Value, bool)> {
    let colors = colors.as_array().filter(|colors| colors.len() == truth.instances.len()).ok_or("missing six expected colors")?;
    let mut matched = true;
    let mut evidence = Vec::new();
    for [width, height] in truth.sizes {
        let frame = editor.capture([width, height])?;
        require(frame.dimensions() == (width, height), "unexpected Game frame dimensions")?;
        let mut probes = Vec::new();
        for (slot, color) in truth.instances.iter().zip(colors) {
            let [x, y] = slot.sample;
            let pixel = frame.get_pixel_checked(x, y).ok_or("Game sample outside frame")?.0;
            let expected = truth.palette_rgba.get(color.as_str().ok_or("invalid probe color code")?).ok_or("probe color missing from palette")?;
            matched &= pixel == *expected;
            probes.push(json!({"slot": slot.slot, "xy": slot.sample, "rgba": pixel, "expected": expected}));
        }
        let mut receipt = json!({"size": [width, height], "rgba_blake3": blake3::hash(frame.as_raw()).to_hex().to_string(), "samples": probes});
        if let Some(dir) = save {
            let filename = format!("editor-game-{width}x{height}.png");
            frame.save(dir.join(&filename))?;
            receipt["png_blake3"] = json!(hash_file(&dir.join(&filename))?);
            receipt["png"] = json!(filename);
        }
        evidence.push(receipt);
    }
    Ok((json!(evidence), matched))
}
