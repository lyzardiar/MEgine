//! Explicit, authored MEngine behaviours. Importing a Creator project on its
//! own never loads source code, installs an extension or executes game scripts.
use super::{catalog::Catalog, convert::entity_id, error};
use crate::external_projects::{cocos::Scene, source::check_chain};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_script::ScriptSlot;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    document: String,
    source_sha256: String,
    #[serde(default)]
    bindings: Vec<Binding>,
    #[serde(default)]
    behaviours: Vec<super::behaviours::Behaviour>,
    #[serde(default)]
    node_defaults: Vec<super::defaults::InitialValue>,
    #[serde(default)]
    text_waves: Vec<super::motion::TextWave>,
    #[serde(default)]
    image_sequences: Vec<super::sequence::ImageSequence>,
    #[serde(default)]
    generated_ui: Vec<super::generated_ui::GeneratedUi>,
    #[serde(default)]
    skeleton_clips: Vec<super::skeletons::SkeletonClip>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Binding {
    owner_component: usize,
    reference: String,
    source_component: usize,
    source_node: usize,
    native_component: String,
    script: String,
    guid_bytes: [u8; 16],
}

#[derive(Default)]
pub(super) struct Ports {
    output_names: HashMap<String, String>,
    documents: HashMap<String, (PathBuf, Manifest)>,
    // Disallow aliases even on case-insensitive filesystems and re-check content
    // on reuse, so two port bundles cannot silently substitute one another.
    assets: HashMap<String, (String, AssetGuid, [u8; 32])>,
    guids: HashSet<AssetGuid>,
    total: usize,
    pub(super) audio: super::audio::Clips,
    sequence_bytes: u64,
    sheet_bytes: u64,
}

fn check(path: &Path) -> Result<(), String> {
    check_chain(path)
        .map_err(|err| format!("Invalid native port file {}: {err:?}", path.display()))?;
    if !path.is_file() {
        return Err(format!("Expected a port file: {}", path.display()));
    }
    Ok(())
}
pub(super) fn read_bytes(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    check(path)?;
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(error)?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.is_empty() || bytes.len() > limit {
        return Err(format!("Invalid port file size: {}", path.display()));
    }
    Ok(bytes)
}
fn read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let bytes = read_bytes(path, limit)?;
    std::str::from_utf8(&bytes).map_err(error)?;
    Ok(bytes)
}
impl Ports {
    pub(super) fn output_name(&self, document: &str) -> Result<&str, String> {
        self.output_names
            .get(document)
            .map(String::as_str)
            .ok_or_else(|| format!("Scene target is outside this import: {document}"))
    }

    pub(super) fn scene_path(&self, document: &str) -> Result<String, String> {
        Ok(format!(
            "assets/scenes/{}.mscene.ron",
            self.output_name(document)?
        ))
    }

    pub(super) fn load(
        paths: &[PathBuf],
        catalog: &Catalog,
        selected: &[String],
    ) -> Result<Self, String> {
        let mut ports = Self::default();
        // Resolve scene destinations up front. Script fields can point forward,
        // including to Prefabs with the same filename in different folders.
        let mut names = HashSet::new();
        for path in selected {
            let mut name = super::stem(path);
            if !names.insert(name.to_lowercase()) {
                let hash = blake3::hash(path.as_bytes()).to_hex();
                name = format!("{name}_{}", &hash[..12]);
                if !names.insert(name.to_lowercase()) {
                    return Err(format!("Duplicate output name for {path}"));
                }
            }
            ports.output_names.insert(path.clone(), name);
        }
        for path in paths {
            let path = std::path::absolute(path).map_err(error)?;
            check(&path)?;
            let path = path.canonicalize().map_err(error)?;
            if path.starts_with(catalog.source.root()) {
                return Err("Supply trusted native ports outside the source project".into());
            }
            let m: Manifest = serde_json::from_slice(&read(&path, 1024 * 1024)?).map_err(error)?;
            if (m.bindings.is_empty()
                && m.behaviours.is_empty()
                && m.node_defaults.is_empty()
                && m.text_waves.is_empty()
                && m.image_sequences.is_empty()
                && m.generated_ui.is_empty()
                && m.skeleton_clips.is_empty())
                || m.bindings.len()
                    + m.behaviours.len()
                    + m.node_defaults.len()
                    + m.text_waves.len()
                    + m.image_sequences.len()
                    + m.generated_ui.len()
                    + m.skeleton_clips.len()
                    > 1024
                || !selected.contains(&m.document)
                || ports.documents.contains_key(&m.document)
            {
                return Err(format!(
                    "Missing, duplicate or unselected native port document: {}",
                    m.document
                ));
            }
            let bytes = catalog
                .source
                .file(&m.document)
                .map_err(|err| format!("Cannot verify native port source: {err:?}"))?
                .ok_or("Native port source missing")?;
            if format!("{:x}", Sha256::digest(&bytes)) != m.source_sha256 {
                return Err(format!(
                    "Native port authored for a different revision of {}",
                    m.document
                ));
            }
            ports.documents.insert(
                m.document.clone(),
                (path.parent().ok_or("Missing port folder")?.to_owned(), m),
            );
        }
        Ok(ports)
    }
    pub(super) fn bake_skeletons(
        &mut self,
        project: &Path,
        catalog: &Catalog,
        src: &Scene,
    ) -> Result<(HashMap<usize, super::skeletons::Display>, Vec<Value>), String> {
        let mut clips = HashMap::new();
        let mut report = Vec::new();
        if let Some((_, manifest)) = self.documents.get(&src.path) {
            for view in &manifest.generated_ui {
                let Some(index) = view.replacement_owner()? else { continue };
                if !src.component(index).is_some_and(|c| c.enabled && c.raw_type == "sp.Skeleton") {
                    return Err(format!("replaceSetupPose expects an enabled sp.Skeleton at {index}"));
                }
                if clips.insert(index, super::skeletons::Display::ScriptFrame).is_some() {
                    return Err(format!("Duplicate replaceSetupPose at {index}"));
                }
                report.push(json!({"ownerComponent":index,"replaceSetupPose":true}));
            }
            let limit = 512 * 1024 * 1024;
            let mut left = limit - self.sheet_bytes;
            for request in &manifest.skeleton_clips {
                if clips.contains_key(&request.owner_component) {
                    return Err("Duplicate Spine loop port".into());
                }
                let (playback, item) = request.bake(project, catalog, src, &mut left)?;
                clips.insert(request.owner_component, super::skeletons::Display::Animation(playback));
                report.push(item);
            }
            self.sheet_bytes = limit - left;
        }
        Ok((clips, report))
    }

    pub(super) fn install_script(
        &mut self,
        project: &Path,
        folder: &Path,
        record: &mut me_scene::EntityRecord,
        path: &str,
        guid_bytes: [u8; 16],
    ) -> Result<(String, AssetGuid, u32), String> {
        if !path.starts_with("scripts/")
            || !path.ends_with(".js")
            || path.contains('\\')
            || path.split('/').any(|part| part == ".")
        {
            return Err(format!("Expected a native scripts/*.js path: {path}"));
        }
        let relative = me_project::relative_path(Path::new(path)).map_err(error)?;
        let input = folder.join(&relative);
        let code = read(&input, 4 * 1024 * 1024)?;
        let sidecar = read(&AssetMeta::sidecar_path(&input), 64 * 1024)?;
        let meta: AssetMeta = ron::de::from_bytes(&sidecar).map_err(error)?;
        let guid = AssetGuid(guid_bytes);
        if meta.guid != guid
            || guid_bytes == [0; 16]
            || meta.importer != ImporterKind::Script
            || record.scripts.iter().any(|s| s.script_guid == Some(guid))
        {
            return Err(format!(
                "Invalid or duplicate native script binding: {path}"
            ));
        }
        // GUID lookups in Play and cooked builds use the asset mount.
        // scripts/ at the project root is for conventional entry points.
        let path = format!("assets/{path}");
        let key = path.to_lowercase();
        let id = (path.clone(), guid, <[u8; 32]>::from(Sha256::digest(&code)));
        if let Some(previous) = self.assets.get(&key) {
            if *previous != id {
                return Err(format!("Conflicting native script {path}"));
            }
        } else {
            if !self.guids.insert(guid) {
                return Err(format!("Duplicate native script GUID {guid}"));
            }
            self.total += code.len();
            if self.total > 64 * 1024 * 1024 {
                return Err("Native port code exceeds 64 MiB".into());
            }
            let target = project.join(&path);
            fs::create_dir_all(target.parent().ok_or("Invalid script path")?).map_err(error)?;
            fs::File::create_new(&target)
                .and_then(|mut f| f.write_all(&code))
                .map_err(error)?;
            meta.write(&target).map_err(error)?;
            self.assets.insert(key, id);
        }
        let slot_id = record.scripts_next_slot_id.unwrap_or_default().max(
            me_script::ScriptComponents::inferred_next_slot_id(&record.scripts),
        );
        if slot_id == u32::MAX {
            return Err("Script slots exhausted".into());
        }
        record.scripts.push(ScriptSlot {
            slot_id,
            script_guid: Some(guid),
            script_path: path.clone(),
            ..Default::default()
        });
        // A contiguous sequence is implicit in the native scene format.
        record.scripts_next_slot_id = None;
        Ok((path, guid, slot_id))
    }
    pub(super) fn validate_index(&self, project: &Path) -> Result<(), String> {
        self.audio.validate_index(project)?;
        if self.assets.is_empty() {
            return Ok(());
        }
        let index = me_asset::ScriptAssetIndex::scan(project).map_err(error)?;
        for (path, guid, _) in self.assets.values() {
            if index.path_of(*guid) != Some(path.as_str()) {
                return Err(format!(
                    "Native script does not resolve in the project asset index: {path}"
                ));
            }
        }
        Ok(())
    }
    pub(super) fn attach(
        &mut self,
        converter: &mut super::convert::Converter<'_>,
        src: &Scene,
        scene: &mut me_scene::SceneAsset,
        details: &mut super::convert::Details,
    ) -> Result<Vec<Value>, String> {
        let Some((folder, manifest)) = self.documents.remove(&src.path) else {
            return Ok(Vec::new());
        };
        let mut report = Vec::new();
        if !manifest.node_defaults.is_empty() {
            report.push(super::defaults::apply(
                &manifest.node_defaults,
                converter,
                src,
                scene,
                details,
            )?);
        }
        let project = converter.project;
        let mut fields = HashSet::new();
        for b in manifest.bindings {
            let field = || {
                format!(
                    "Invalid native binding {}.{} in {}",
                    b.owner_component, b.reference, src.path
                )
            };
            let owner = src.component(b.owner_component).ok_or_else(field)?;
            let component = src.component(b.source_component).ok_or_else(field)?;
            if b.reference.is_empty()
                || !fields.insert((b.owner_component, b.reference.clone()))
                || !owner.enabled
                || !component.enabled
                || component.node_index != b.source_node
                || src.objects[b.owner_component]
                    .get(&b.reference)
                    .and_then(|v| v["__id__"].as_u64())
                    != Some(b.source_component as u64)
            {
                return Err(field());
            }
            let record = scene
                .entities
                .iter_mut()
                .find(|e| e.stable_id == entity_id(b.source_node))
                .ok_or_else(field)?;
            match (b.native_component.as_str(), component.raw_type.as_str()) {
                ("UiText", "cc.Label" | "cc.RichText") if record.ui_text.is_some() => {}
                ("UiImage", "cc.Sprite") if record.ui_image.is_some() => {}
                ("UiButton", "cc.Button") if record.ui_button.is_some() => {}
                ("RectTransform", "cc.UITransform") if record.rect_transform.is_some() => {}
                _ => return Err(field()),
            }
            let (path, guid, slot_id) =
                self.install_script(project, &folder, record, &b.script, b.guid_bytes)?;
            report.push(json!({"ownerComponent":b.owner_component,"reference":b.reference,"sourceComponent":b.source_component,"nativeComponent":b.native_component,"entity":record.stable_id,"slot":slot_id,"script":path,"guid":guid.to_string()}));
        }
        for wave in &manifest.text_waves {
            report.push(super::motion::attach(project, src, scene, wave)?);
        }
        for sequence in &manifest.image_sequences {
            report.push(super::sequence::attach(
                project,
                &folder,
                src,
                scene,
                sequence,
                &mut self.sequence_bytes,
            )?);
        }
        let mut owners = HashSet::new();
        for view in &manifest.generated_ui {
            if !owners.insert(view.owner_component) {
                return Err("Duplicate generated UI owner".to_owned());
            }
            report.extend(view.attach(self, converter, &folder, src, scene)?);
        }
        // Resolve behaviour fields only once the entire native hierarchy
        // exists, including controls created by the ported onLoad.
        let mut buttons = HashSet::new();
        for behaviour in &manifest.behaviours {
            report.push(behaviour.attach(
                self,
                project,
                &folder,
                src,
                scene,
                details,
                &mut buttons,
            )?);
        }
        Ok(report)
    }
}
