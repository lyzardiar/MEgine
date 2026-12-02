//! Isolated asset mutations and observations of the Editor-published sample.

use super::{GameHost, TARGET, VerifyResult, digest, observe, require};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, bake_sprite_atlases};
use me_render::sprite_assets::{AtlasSample, InlineSpriteState, SpriteReference, SpriteSampling};
use me_ui_bridge::CanvasRuntime;
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, sync::{Arc, Mutex}};
use tracing::{Event, Metadata, Subscriber, field::{Field, Visit}, span::{Attributes, Id, Record}};

const SOURCE: &str = "assets/Sprites/Geometry.png";
const ATLAS: &str = "assets/Sprites/Inline.spriteatlas.ron";
const SLICE: u32 = 1;

pub(super) struct Assets {
    original_meta: Vec<u8>,
    page: PathBuf,
    commands: Vec<String>,
    last_epoch: Option<(u64, u64)>,
    identity: Option<SpriteReference>,
    loaded_page: Option<PathBuf>,
}

pub(super) struct Observation {
    pub state: &'static str,
    pub statuses: Vec<Value>,
    pub evidence: Value,
}

impl Assets {
    pub fn new(root: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let original_meta = fs::read(AssetMeta::sidecar_path(&root.join(SOURCE)))?;
        let mut assets = Self { original_meta, page: PathBuf::new(), commands: Vec::new(), last_epoch: None, identity: None, loaded_page: None };
        assets.bake(root)?;
        Ok(assets)
    }

    pub fn begin_step(&mut self) { self.commands.clear(); }

    pub fn changed(&self) -> bool { !self.commands.is_empty() }

    pub fn bake(&mut self, root: &Path) -> VerifyResult {
        let manifests = bake_sprite_atlases(root, false)?;
        let [manifest] = manifests.as_slice() else { return Err("fixture must publish exactly one atlas".into()); };
        let [entry] = manifest.entries.as_slice() else { return Err("fixture atlas must publish exactly one slice".into()); };
        require(entry.key.slice_id == SLICE, "wrong slice published")?;
        let catalog = SpriteAtlasCatalog::open(root, &SpriteAssetIndex::scan(root)?)?;
        let page = catalog.page_path(manifest, entry.page_index).ok_or("published page missing from catalog")?;
        require(page.is_file(), "published page missing on disk")?;
        self.page = page;
        self.commands.push("bake_sprite_atlases(clean=false)".into());
        Ok(())
    }

    pub fn mutate(&mut self, root: &Path, operation: &str, evidence: &Path) -> VerifyResult {
        let source = root.join(SOURCE);
        let sidecar = AssetMeta::sidecar_path(&source);
        let atlas_path = root.join(ATLAS);
        let held = self.page.with_extension("mcook.disabled");
        match operation {
            "repack" => {
                let mut atlas = SpriteAtlas::load(&atlas_path)?;
                require(atlas.padding_px == 0, "fixture page was repacked already")?;
                atlas.padding_px = 2;
                atlas.write(&atlas_path)?;
                fs::copy(&atlas_path, evidence.join("mutated-atlas.ron"))?;
            }
            "atlas-page" => {
                require(self.loaded_page.as_ref() == Some(&self.page), "cannot quarantine a page the Game did not use")?;
                fs::rename(&self.page, &held)?;
                fs::copy(&held, evidence.join("quarantined-page.mcook"))?;
            }
            "source-slice" => {
                let mut meta = AssetMeta::read(&source, SOURCE, ImporterKind::Sprite)?;
                let count = meta.sprite.slices.len();
                meta.sprite.slices.retain(|slice| slice.id != SLICE);
                require(meta.sprite.slices.len() + 1 == count && !meta.sprite.slices.is_empty(), "expected one removed coin slice and a retained neighbor")?;
                meta.write(&source)?;
            }
            "restore" => {
                require(!self.page.exists() && held.is_file(), "restore requires the exact quarantined page")?;
                fs::rename(held, &self.page)?;
                fs::write(sidecar, &self.original_meta)?;
            }
            "wrong-guid" => {
                let mut meta = AssetMeta::read(&source, SOURCE, ImporterKind::Sprite)?;
                require(meta.sprite.slices.iter().any(|slice| slice.id == SLICE), "wrong GUID replacement must offer the original slice")?;
                meta.guid = AssetMeta::for_path("assets/Sprites/WrongGuidWitness.png", ImporterKind::Sprite).guid;
                meta.write(&source)?;
            }
            _ => return Err(format!("unknown inline Sprite mutation {operation}").into()),
        }
        self.commands.push(format!("mutate {operation}"));
        Ok(())
    }

    pub fn observe(&mut self, editor: &GameHost, root: &Path, relative: &Path, output: &Path, logged: &[Value], chain: bool)
        -> Result<Option<Observation>, Box<dyn std::error::Error>>
    {
        let Some(target) = observe::entity(editor, TARGET) else { return Ok(None); };
        let world = &editor.app.world;
        let frame = world.resource::<CanvasRuntime>().frame();
        let Some(probe) = frame.inline_sprite_probes(world, target).next() else { return Ok(None); };
        let sample = probe.sample.ok_or("no Game inline Sprite publication")?;
        let (state, path, reason, atlas) = match &sample.state {
            InlineSpriteState::Ready { sampling: SpriteSampling::Atlas(atlas), .. } => {
                ("Atlas", atlas_page(root, atlas)?, None, Some(atlas))
            }
            InlineSpriteState::Ready { sampling: SpriteSampling::SourceFallback { path, atlas, reason }, .. } => {
                ("SourceFallback", root.join(path), Some(reason), Some(atlas))
            }
            InlineSpriteState::Ready { sampling: SpriteSampling::Source { path }, .. } => ("Source", root.join(path), None, None),
            InlineSpriteState::Missing { reason } => ("Missing", AssetMeta::sidecar_path(&root.join(SOURCE)), Some(reason), None),
        };
        let epoch = probe.resource_epoch;
        let prior = self.last_epoch.replace((epoch, sample.generation));
        if chain {
            if let Some(identity) = &self.identity {
                require(identity == probe.reference, "resource replay changed the authored Sprite reference")?;
            }
            self.identity = Some(probe.reference.clone());
            if let Some((old_epoch, old_generation)) = prior {
                if self.changed() {
                    require(epoch > old_epoch && sample.generation > old_generation, format!("resource publication did not advance: {old_epoch}/{old_generation} -> {epoch}/{}", sample.generation))?;
                } else { require((epoch, sample.generation) == (old_epoch, old_generation), "unchanged resource publication advanced")?; }
            }
        }
        if state == "Atlas" {
            if self.commands.iter().any(|command| command == "mutate repack") {
                require(self.loaded_page.as_ref().is_some_and(|prior| prior != &path), "repack did not switch the actual Game atlas page")?;
            }
            self.loaded_page = Some(path.clone());
        }
        let meta = AssetMeta::read(&root.join(SOURCE), SOURCE, ImporterKind::Sprite)?;
        if self.commands.iter().any(|command| command == "mutate wrong-guid") {
            require(state == "Missing" && Some(meta.guid) != probe.reference.guid && root.join(SOURCE).is_file()
                && meta.sprite.slices.iter().any(|slice| slice.id == probe.reference.slice_id), "wrong GUID did not occupy the same valid source path and slice")?;
        }
        let warnings: Vec<_> = logged.iter().filter(|event| event["key"] == probe.placement.key).collect();
        let expected_warnings = usize::from(reason.is_some() && prior != Some((epoch, sample.generation)));
        require(warnings.len() == expected_warnings, format!("expected {expected_warnings} inline Sprite warning(s), saw {warnings:?}"))?;
        for warning in &warnings {
            require(warning["status"] == state && warning["epoch"] == epoch && warning["generation"] == sample.generation && warning["reason"].as_str() == reason.map(String::as_str),
                format!("inline Sprite warning disagrees with the published sample: {warning}"))?;
        }
        let statuses = warnings.iter().map(|warning| warning["status"].clone()).collect();
        let path_in_project = path.strip_prefix(root)?;
        require(path.is_file() && path.canonicalize()?.starts_with(root), "resource witness escaped or was missing from the isolated project")?;
        let artifact = relative.join(path.file_name().ok_or("resource has no filename")?);
        fs::copy(&path, output.join(&artifact))?;
        let sidecar = relative.join("source-sidecar.ron");
        fs::copy(AssetMeta::sidecar_path(&root.join(SOURCE)), output.join(&sidecar))?;
        let command = if self.commands.is_empty() { vec!["Editor Game capture".to_owned()] }
            else { self.commands.iter().cloned().chain(["Editor asset refresh / Game capture".to_owned()]).collect() };
        let evidence = json!({"epoch": epoch, "generation": sample.generation, "path": path_in_project, "artifact": artifact, "source_sidecar": sidecar,
            "blake3": digest(&output.join(&artifact))?, "source_sidecar_blake3": digest(&output.join(&sidecar))?,
            "command": command, "exit_code": 0, "atlas": atlas, "reason": reason, "trace": warnings, "binding_guid": probe.reference.guid,
            "binding_path": probe.reference.path, "slice": probe.reference.slice_id, "source_guid": meta.guid,
            "source_blake3": digest(&root.join(SOURCE))?, "source_slice_present": meta.sprite.slices.iter().any(|slice| slice.id == SLICE)});
        Ok(Some(Observation { state, statuses, evidence }))
    }
}

fn atlas_page(root: &Path, sample: &AtlasSample) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let catalog = SpriteAtlasCatalog::open(root, &SpriteAssetIndex::scan(root)?)?;
    let manifest = catalog.manifest(sample.guid).ok_or("Game reported an unknown atlas")?;
    require(manifest.content_key == sample.content_key && catalog.generation(sample.guid) == Some(sample.generation.as_str()), "Game sampled a stale atlas publication")?;
    catalog.page_path(manifest, sample.page).ok_or_else(|| "Game sample page unavailable".into())
}

#[derive(Clone, Default)]
pub(super) struct Diagnostics(Arc<Mutex<Vec<Value>>>);

impl Diagnostics {
    pub fn len(&self) -> usize { self.0.lock().unwrap().len() }
    pub fn since(&self, start: usize) -> Vec<Value> { self.0.lock().unwrap()[start..].to_vec() }
}

impl Subscriber for Diagnostics {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.is_event() && metadata.target().ends_with("::canvas_inline_sprites")
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id { Id::from_u64(1) }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
    fn event(&self, event: &Event<'_>) {
        if !self.enabled(event.metadata()) { return; }
        let mut fields = Fields::default();
        event.record(&mut fields);
        if fields.0.get("message").is_some_and(|message| message == "Canvas inline Sprite") {
            self.0.lock().unwrap().push(Value::Object(fields.0));
        }
    }
}

#[derive(Default)]
struct Fields(serde_json::Map<String, Value>);

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) { self.0.insert(field.name().into(), json!(format!("{value:?}"))); }
    fn record_str(&mut self, field: &Field, value: &str) { self.0.insert(field.name().into(), json!(value)); }
    fn record_u64(&mut self, field: &Field, value: u64) { self.0.insert(field.name().into(), json!(value)); }
}
