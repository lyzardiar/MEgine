use super::{Host, ReplayResult};
use crate::{CanvasRuntime, canvas_replay::CanvasEvent};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlasCatalog};
use me_ecs::{Entity, SiblingIndex, World};
use me_platform::MouseButton;
use me_scene::{RectTransform, UiImage, scene_record_id};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::{BTreeMap, HashSet}, fs, path::{Component, Path, PathBuf}};

const REQUIRED: [&str; 10] = ["AH-01", "AH-02", "AH-03", "AH-04", "AH-05", "AH-06", "AH-07", "AH-08", "AH-09", "AH-10"];

#[derive(Deserialize)]
pub struct Fixture {
    schema_version: u32,
    alpha_tolerance: f32,
    pub cases: Vec<Case>,
}

#[derive(Deserialize)]
pub struct Case {
    pub id: String,
    events: PathBuf,
    truth: PathBuf,
    pub scenarios: Vec<Scenario>,
}

#[derive(Deserialize)]
pub struct Scenario {
    pub id: String,
    pub scene: PathBuf,
    pub target_size: [u32; 2],
    pub entities: BTreeMap<String, u64>,
    pub setup: Vec<Edit>,
    pub player_start_after: Option<String>,
}

#[derive(Deserialize)]
pub struct Event {
    pub step: usize,
    pub window_xy: Option<[f32; 2]>,
    pub host: Option<String>,
    #[serde(flatten)]
    pub operation: Edit,
}

#[derive(Debug, Deserialize, PartialEq, serde::Serialize)]
pub struct Signal {
    pub kind: String,
    pub receiver: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Deserialize)]
pub struct Truth {
    pub step: usize,
    pub window_xy: Option<[f32; 2]>,
    pub local_xy: Option<[f32; 2]>,
    pub hit: Option<String>,
    pub capture: Option<String>,
    pub pressed: bool,
    pub alpha: Option<f32>,
    pub threshold: Option<f32>,
    pub source_route: Option<String>,
    pub source_filter: Option<String>,
    pub clicks: BTreeMap<String, u32>,
    pub cancels: usize,
    pub signals: Vec<Signal>,
    pub diagnostics_since_setup: Option<BTreeMap<String, u32>>,
    pub control_result: Option<Value>,
    pub scroll_result: Option<Value>,
    pub authoring: Option<Value>,
}

#[derive(Deserialize)]
pub struct Binding { source: Option<String>, slice_id: u32 }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Move, Press, Release, SetThreshold, SetRaycast, SetDrawMode, SetFill, SetBinding, SwapSiblings, HideAtlasPage, SetAtlasDrawFilter,
    HideSource, RestoreSource, InvalidateMask, MoveEntityLocal, LoadArchiveImage, SetInspectorWidth, KeyboardHitShape,
    KeyboardCommitThreshold, KeyboardEscapeThreshold, Undo, Redo, PrefabApplyOverride, PrefabRestoreOverride, SaveReopenScene, CookReopenedScene,
}

#[derive(Deserialize)]
pub struct Edit {
    pub op: Operation,
    entity: Option<String>,
    value: Option<Value>,
    path: Option<PathBuf>,
    atlas: Option<String>,
    position: Option<[f32; 2]>,
    source: Option<String>,
    slice_id: Option<u32>,
    witness: Option<String>,
    stable_id: Option<u64>,
    bind: Option<Binding>,
}

impl Fixture {
    pub fn load(root: &Path) -> ReplayResult<(Self, Value)> {
        let bytes = fs::read(root.join("manifest.json")).map_err(|error| format!("read Alpha fixture manifest in {}: {error}", root.display()))?;
        let fixture: Self = serde_json::from_slice(&bytes)?;
        if fixture.schema_version != 1 || fixture.alpha_tolerance != super::TOLERANCE { return Err("unsupported Alpha fixture schema or tolerance".into()); }
        let mut ids = HashSet::new();
        for case in &fixture.cases {
            if !REQUIRED.contains(&case.id.as_str())
                || !ids.insert(case.id.as_str()) || case.scenarios.is_empty() {
                return Err(format!("invalid or duplicate Alpha fixture case {}", case.id).into());
            }
        }
        for id in REQUIRED {
            if !ids.contains(id) { return Err(format!("missing required fixture case {id}").into()); }
        }
        Ok((fixture, json!({"project": root, "manifest_blake3": blake3::hash(&bytes).to_hex().to_string()})))
    }
}

impl Case {
    pub fn load(&self, root: &Path) -> ReplayResult<(BTreeMap<String, Vec<Event>>, BTreeMap<String, Vec<Truth>>, Value)> {
        let events = fs::read(root.join(relative(&self.events)?))?;
        let truth = fs::read(root.join(relative(&self.truth)?))?;
        let fingerprint = json!({"events_blake3": blake3::hash(&events).to_hex().to_string(), "truth_blake3": blake3::hash(&truth).to_hex().to_string()});
        let events: BTreeMap<String, Vec<Event>> = serde_json::from_slice(&events)?;
        let truth: BTreeMap<String, Vec<Truth>> = serde_json::from_slice(&truth)?;
        let mut ids = HashSet::new();
        for scenario in &self.scenarios {
            relative(&scenario.scene)?;
            let valid_id = !scenario.id.is_empty() && scenario.id.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte));
            if !valid_id || !ids.insert(&scenario.id) || scenario.target_size.contains(&0)
                || !scenario.entities.contains_key("Top") || !scenario.entities.contains_key("Under") {
                return Err(format!("invalid fixture scenario {}/{}", self.id, scenario.id).into());
            }
            let steps = events.get(&scenario.id).ok_or("missing event sequence")?;
            let expected = truth.get(&scenario.id).ok_or("missing truth sequence")?;
            if steps.is_empty() || steps.len() != expected.len() || steps.iter().zip(expected).enumerate().any(|(index, (event, truth))| {
                event.step != index + 1 || event.step != truth.step || event.window_xy != truth.window_xy
                    || event.host.as_deref().is_some_and(|host| host != "editor" || self.id != "AH-07" || truth.authoring.is_none())
                    || event.pointer().is_some() && (event.host.is_some() || event.window_xy.is_none())
                    || truth.window_xy.is_some_and(|point| !point.into_iter().all(f32::is_finite) || truth.local_xy.is_none() || truth.clicks.is_empty())
                    || matches!(truth.source_route.as_deref(), Some("loose_source" | "atlas_page" | "source_fallback"))
                        && (!matches!(truth.source_filter.as_deref(), Some("Point" | "Bilinear")) || truth.alpha.is_none())
            }) { return Err(format!("incomplete events/truth for {}/{}", self.id, scenario.id).into()); }
            if !steps.iter().any(|event| matches!(event.operation.op, Operation::Press))
                || !steps.iter().any(|event| matches!(event.operation.op, Operation::Release)) {
                return Err(format!("{}/{} requires production Press and Release evidence", self.id, scenario.id).into());
            }
        }
        if ids.len() != events.len() || ids.len() != truth.len() { return Err("event and truth keys must match the manifest".into()); }
        Ok((events, truth, fingerprint))
    }
}

impl Scenario {
    pub fn entity(&self, world: &mut World, role: &str) -> ReplayResult<Entity> {
        let id = *self.entities.get(role).ok_or_else(|| format!("undeclared fixture role {role}"))?;
        let mut query = world.query::<Entity>();
        let mut found = query.iter(world).filter(|&entity| scene_record_id(world, entity) == Some(id));
        match (found.next(), found.next()) {
            (Some(entity), None) => Ok(entity),
            _ => Err(format!("expected one live entity for {role} stable ID {id}").into()),
        }
    }
}

impl Event {
    pub fn pointer(&self) -> Option<CanvasEvent> {
        let action = match self.operation.op {
            Operation::Move => crate::PointerAction::Move,
            Operation::Press => crate::PointerAction::Press(MouseButton::Left),
            Operation::Release => crate::PointerAction::Release(MouseButton::Left),
            _ => return None,
        };
        Some(CanvasEvent::Pointer(action, self.window_xy))
    }
}

impl Edit {
    pub fn apply(&self, sandbox: &mut Sandbox, host: &mut impl Host, scenario: &Scenario) -> ReplayResult<Value> {
        use Operation::*;
        let root = sandbox.root();
        let mut files_changed = false;
        let world = host.world();
        let entity = self.entity.as_deref().map(|role| scenario.entity(world, role)).transpose()?;
        let mut evidence = Value::Null;
        match self.op {
            SetThreshold | SetRaycast | SetDrawMode | SetFill | SetBinding => {
                let mut image = world.get_mut::<UiImage>(entity.ok_or("missing edit role")?).ok_or("edit target has no UiImage")?;
                match self.op {
                    SetThreshold => image.alpha_hit_threshold = serde_json::from_value(self.value.clone().unwrap_or(Value::Null))?,
                    SetRaycast => image.raycast_target = serde_json::from_value(self.value.clone().ok_or("missing raycast value")?)?,
                    SetDrawMode => image.draw_mode = serde_json::from_value(self.value.clone().ok_or("missing draw mode value")?)?,
                    SetFill => {
                        image.fill = serde_json::from_value(self.value.clone().ok_or("missing fill config")?)?;
                        evidence = json!({"fill": image.fill});
                    }
                    SetBinding => bind(root, &mut image, self.source.as_deref(), self.slice_id.ok_or("missing binding slice")?)?,
                    _ => unreachable!(),
                }
            }
            SwapSiblings => {
                let top = scenario.entity(world, "Top")?;
                let under = scenario.entity(world, "Under")?;
                let top_index = *world.get::<SiblingIndex>(top).ok_or("Top has no sibling index")?;
                let under_index = *world.get::<SiblingIndex>(under).ok_or("Under has no sibling index")?;
                *world.get_mut::<SiblingIndex>(top).unwrap() = under_index;
                *world.get_mut::<SiblingIndex>(under).unwrap() = top_index;
                evidence = json!({"Top": under_index.0, "Under": top_index.0});
            }
            HideAtlasPage => {
                let atlas = self.atlas.as_deref().ok_or("missing atlas name")?;
                let filter = match atlas {
                    "Point" => me_asset::SpriteFilterMode::Nearest,
                    "Bilinear" => me_asset::SpriteFilterMode::Linear,
                    _ => return Err("unknown fixture atlas".into()),
                };
                let image = scenario.entity(world, "Top")?;
                let sample = world.resource::<CanvasRuntime>().frame().image_alpha_source(image)
                    .ok_or("fixture did not publish source Alpha before hiding its page")?.map_err(|error| format!("invalid Alpha source: {error:?}"))?;
                let me_render::sprite_assets::SpriteSampling::Atlas(page) = &sample.sampling else {
                    return Err("fixture did not use a Cook page before hiding it".into());
                };
                if sample.source.filter_mode != filter { return Err("sampled atlas has the wrong source import filter".into()); }
                let catalog = SpriteAtlasCatalog::open(root, &SpriteAssetIndex::scan(root)?)?;
                let manifest = catalog.manifest(page.guid).ok_or("sampled atlas is absent from the Cook catalog")?;
                let path = catalog.page_path(manifest, page.page).ok_or("sampled Cook page was not published")?;
                let relative = path.strip_prefix(root)?.to_path_buf();
                sandbox.hold(&relative)?;
                files_changed = true;
                evidence = json!({"held_page": relative, "sampling_before": page});
            }
            HideSource => { sandbox.hold(self.path.as_deref().ok_or("missing source path")?)?; files_changed = true; }
            RestoreSource => { sandbox.restore(self.path.as_deref().ok_or("missing source path")?)?; files_changed = true; }
            InvalidateMask => {
                let mut image = world.get_mut::<UiImage>(entity.ok_or("missing mask role")?).ok_or("mask has no UiImage")?;
                image.sprite_slice_id = u32::MAX;
            }
            MoveEntityLocal => {
                let [x, y] = self.position.ok_or("missing local position")?;
                world.get_mut::<RectTransform>(entity.ok_or("missing rect role")?).ok_or("target has no RectTransform")?.anchored_position = [x, -y];
            }
            LoadArchiveImage => {
                let witness = self.witness.as_deref().ok_or("missing archive witness")?;
                let (bytes, load): (&[u8], fn(&Path) -> Result<_, _>) = match witness {
                    "bin" => (include_bytes!("../../../me-scene/src/format/fixtures/image_alpha_hit_v44.bin"), me_scene::load_scene_bin),
                    "ron" => (include_bytes!("../../../me-scene/src/format/fixtures/image_alpha_hit_v44.ron"), me_scene::load_scene_ron),
                    _ => return Err("unknown frozen archive witness".into()),
                };
                let archive = root.join(format!("frozen-v44.{witness}"));
                fs::write(&archive, bytes)?;
                let record = load(&archive)?.entities.into_iter().find(|row| Some(row.stable_id) == self.stable_id).ok_or("missing frozen record")?;
                let mut image = record.ui_image.ok_or("frozen record has no UiImage")?;
                if image.alpha_hit_threshold.is_some() { return Err("frozen UiImage did not migrate to Rectangle".into()); }
                let binding = self.bind.as_ref().ok_or("missing frozen archive binding")?;
                bind(root, &mut image, binding.source.as_deref(), binding.slice_id)?;
                let entity = scenario.entity(world, "Top")?;
                world.entity_mut(entity).insert(image);
                evidence = json!({"loaded": witness, "stable_id": self.stable_id, "threshold": null, "blake3": blake3::hash(bytes).to_hex().to_string()});
            }
            SetAtlasDrawFilter => return super::verify_atlas_draw_filter(host, scenario, self.value.as_ref().and_then(Value::as_str).ok_or("missing atlas draw filter")?),
            _ => return Err(format!("unsupported runtime fixture operation {:?}", self.op).into()),
        }
        host.refresh(files_changed)?;
        Ok(evidence)
    }
}

fn bind(root: &Path, image: &mut UiImage, path: Option<&str>, slice: u32) -> ReplayResult {
    image.sprite_guid = path.map(|path| {
        let asset = root.join(relative(Path::new(path))?);
        Ok::<_, Box<dyn std::error::Error>>(AssetMeta::read(&asset, path, ImporterKind::Sprite)?.guid)
    }).transpose()?;
    image.sprite_path = path.unwrap_or_default().into();
    image.sprite_slice_id = slice;
    Ok(())
}

pub fn fingerprint(path: &Path) -> ReplayResult<String> { Ok(blake3::hash(&fs::read(path)?).to_hex().to_string()) }

fn relative(path: &Path) -> ReplayResult<&Path> {
    if path.as_os_str().is_empty() || !path.components().all(|component| matches!(component, Component::Normal(_))) {
        return Err(format!("invalid fixture-relative path {}", path.display()).into());
    }
    Ok(path)
}

pub struct Sandbox {
    stage: me_project::StagingDir,
    held: BTreeMap<PathBuf, PathBuf>,
}

impl Sandbox {
    pub fn new(root: &Path, output: &Path) -> ReplayResult<Self> {
        let stage = me_project::StagingDir::new(output)?;
        for item in ["meproject.ron", "assets", "ProjectSettings", "Library/Cache/sprite-atlas"] {
            if root.join(item).exists() { copy(&root.join(item), &stage.path().join(item))?; }
        }
        Ok(Self { stage, held: BTreeMap::new() })
    }

    pub fn root(&self) -> &Path { self.stage.path() }

    fn hold(&mut self, path: &Path) -> ReplayResult {
        let file = self.root().join(relative(path)?);
        let held = file.with_file_name(format!(".alpha-held-{}", file.file_name().ok_or("missing filename")?.to_string_lossy()));
        if !file.is_file() || held.exists() || !file.canonicalize()?.starts_with(self.root()) {
            return Err(format!("cannot hold fixture file {}", path.display()).into());
        }
        fs::rename(&file, &held)?;
        self.held.insert(path.to_owned(), held);
        Ok(())
    }

    fn restore(&mut self, path: &Path) -> ReplayResult {
        let held = self.held.remove(path).ok_or("source was not held")?;
        fs::rename(held, self.root().join(relative(path)?))?;
        Ok(())
    }
}

fn copy(from: &Path, to: &Path) -> ReplayResult {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_symlink() || from.canonicalize()? != from { return Err(format!("linked fixture input {}", from.display()).into()); }
    if kind.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        fs::create_dir_all(to.parent().ok_or("fixture output has no parent")?)?;
        fs::copy(from, to)?;
    } else { return Err(format!("unsupported fixture input {}", from.display()).into()); }
    Ok(())
}
