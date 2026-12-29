//! Shared Inspector edits for optional 3D particle modules.

use super::{Issue, open_picker, writable};
use crate::{menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, FocusPanel}};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneOp, TransactionBatch};
use me_vfx::{FlipbookStartPhase2D as Phase, FlipbookWrap2D as Wrap, ParticleFlipbookFrame2D, ParticleFlipbookMode2D as Mode, ParticleSystem3D, SerializedParticleModules3D as Modules};
use std::path::{Path, PathBuf};

pub(crate) const MESH: &str = "Particle3DMesh";
pub(super) const DRAW_MESH: &str = "Particle3DRenderMesh";
pub(super) const COLLISION: &str = "Particle3DCollisionEnabled";
pub(super) const FLIPBOOK: &str = "Particle3DFlipbookEnabled";
pub(super) const WRAP: &str = "Particle3DFlipbookWrap";
pub(super) const MODE: &str = "Particle3DFlipbookMode";
pub(super) const PHASE: &str = "Particle3DFlipbookPhase";
pub(super) const ADD_FRAME: &str = "Particle3DFlipbookAdd";
pub(super) const FRAME: &str = "Particle3DFlipbookFrame";
pub(super) const DELETE_FRAME: &str = "Particle3DFlipbookDelete";
pub(super) const STRETCH: &str = "stretch";
pub(super) const BOUNCE: &str = "collision.restitution";
pub(super) const RADIUS: &str = "collision.radius_scale";
pub(super) const LAYERS: &str = "collision.layer_mask";
pub(super) const CYCLES: &str = "flipbook.mode.cycles";
pub(super) const FPS: &str = "flipbook.mode.fps";
pub(super) const START: &str = "flipbook.start_phase";
pub(super) const MODE_NAMES: [&str; 3] = ["Over Lifetime", "Fixed FPS", "Static"];
pub(super) const PHASE_NAMES: [&str; 2] = ["Fixed Frame", "Random Frame"];
pub(super) const GROUP: [(&str, &str); 4] = [("Mesh", "Mesh"), ("Stretch", "Stretch"), ("Flipbook", "Flipbook"), ("Collision", "Collision")];

pub(super) struct EditStamp { targets: Vec<Entity>, project: PathBuf, revision: u64 }

impl EditStamp {
    pub(super) fn new(state: &EditorState) -> Self {
        Self { targets: state.inspected_entities().to_vec(), project: state.project_root.clone(), revision: state.asset_index_revision }
    }

    pub(super) fn matches(&self, state: &EditorState, asset: bool) -> bool {
        self.targets == state.inspected_entities() && self.project == state.project_root && (!asset || self.revision == state.asset_index_revision)
    }
}

pub(super) fn values(state: &EditorState, app: &App) -> Option<Vec<Modules>> {
    let targets = state.inspected_entities();
    if targets.is_empty() { return None; }
    targets.iter().map(|&entity| {
        app.world.get::<ParticleSystem3D>(entity)?;
        Some(app.world.get::<Modules>(entity).cloned().unwrap_or_default())
    }).collect()
}

pub(super) fn editable(state: &EditorState, app: &App) -> bool {
    let targets = state.inspected_entities();
    !targets.is_empty() && targets.iter().all(|&entity| writable(state, entity) && app.world.get::<ParticleSystem3D>(entity).is_some())
}

pub(super) fn agreed<T: PartialEq>(values: &[Modules], read: impl Fn(&Modules) -> T) -> Option<T> {
    let first = read(values.first()?);
    values.iter().skip(1).all(|value| read(value) == first).then_some(first)
}

pub(super) fn mode(value: &Modules) -> usize {
    match value.flipbook.mode { Mode::OverLifetime { .. } => 0, Mode::FixedFps { .. } => 1, Mode::Static => 2 }
}

pub(super) fn phase(value: &Modules) -> usize { usize::from(value.flipbook.start_phase == Phase::RandomFrame) }

pub(super) fn change(state: &mut EditorState, app: &mut App, label: &str, mut update: impl FnMut(&mut Modules) -> Result<(), Issue>) -> Result<(), Issue> {
    if !editable(state, app) { return Err(Issue::new("modules", "Every target needs an editable Particle System 3D")); }
    let mut ops = Vec::new();
    for &entity in state.inspected_entities() {
        let before = app.world.get::<Modules>(entity);
        let mut after = before.cloned().unwrap_or_default();
        update(&mut after)?;
        if before.map_or_else(|| after == Modules::default(), |before| *before == after) { continue; }
        after.validate().map_err(Issue::from)?;
        ops.push(SceneOp::SetParticleModules3D { entity_bits: entity.to_bits(), settings: Some(Box::new(after)) });
    }
    if ops.is_empty() { return Ok(()); }
    state.commit_tx(app, TransactionBatch { label: label.into(), ops })
        .map(|_| ()).ok_or_else(|| Issue::new("modules", "Could not apply particle module transaction"))
}

pub(super) fn numeric(field: &str) -> bool { matches!(field, STRETCH | BOUNCE | RADIUS | LAYERS | CYCLES | FPS | START) }

pub(super) fn read(value: &Modules, field: &str) -> Option<String> {
    Some(match field {
        STRETCH => value.stretch.to_string(),
        BOUNCE => value.collision.restitution.to_string(),
        RADIUS => value.collision.radius_scale.to_string(),
        LAYERS => value.collision.layer_mask.to_string(),
        CYCLES => if let Mode::OverLifetime { cycles } = value.flipbook.mode { cycles.to_string() } else { return None; },
        FPS => if let Mode::FixedFps { fps } = value.flipbook.mode { fps.to_string() } else { return None; },
        START => if let Phase::FixedFrame(index) = value.flipbook.start_phase { index.to_string() } else { return None; },
        _ => return None,
    })
}

pub(super) fn assign(value: &mut Modules, field: &str, raw: &str) -> Result<(), Issue> {
    let float = || raw.trim().parse::<f32>().map_err(|_| Issue::new(field, "Enter a number"));
    let integer = || raw.trim().parse::<u32>().map_err(|_| Issue::new(field, "Enter an unsigned integer"));
    match field {
        STRETCH => value.stretch = float()?,
        BOUNCE => value.collision.restitution = float()?,
        RADIUS => value.collision.radius_scale = float()?,
        LAYERS => value.collision.layer_mask = integer()?,
        CYCLES if mode(value) == 0 => value.flipbook.mode = Mode::OverLifetime { cycles: integer()? },
        FPS if mode(value) == 1 => value.flipbook.mode = Mode::FixedFps { fps: float()? },
        START if phase(value) == 0 => value.flipbook.start_phase = Phase::FixedFrame(integer()?),
        _ => return Err(Issue::new(field, "Field is no longer available")),
    }
    Ok(())
}

fn frame_index(id: &str, prefix: &str) -> Option<usize> { id.strip_prefix(prefix)?.parse().ok() }

fn is_picker(id: &str) -> bool { matches!(id, MESH | MODE | PHASE | ADD_FRAME) || frame_index(id, FRAME).is_some() }

fn options(picker: &str, labels: &[&str], current: Option<usize>) -> Vec<MenuEntry> {
    labels.iter().enumerate().map(|(index, &label)| item_ex(format!("CanvasPick_{picker}_{index}"), None, label, "", true, current == Some(index))).collect()
}

pub(super) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    if !is_picker(picker) { return None; }
    let stamp = state.particle_3d_inspector.module_picker.as_ref()?;
    if !stamp.matches(state, true) || !editable(state, app) { return None; }
    let values = values(state, app)?;
    Some(match picker {
        MODE => options(picker, &MODE_NAMES, agreed(&values, mode)),
        PHASE => options(picker, &PHASE_NAMES, agreed(&values, phase)),
        MESH => {
            let models: Vec<_> = state.asset_index.iter().enumerate().filter(|(_, asset)| !asset.is_dir && crate::inspector_skinned_3d::is_model(&asset.path)).collect();
            let mut entries = vec![item(format!("CanvasPick_{MESH}_none"), None, "None (Emitter Shape)", "")];
            const PAGE: usize = 16;
            let page = state.canvas_picker_page.min(models.len().saturating_sub(1) / PAGE);
            for (index, asset) in models.iter().skip(page * PAGE).take(PAGE) {
                entries.push(item(format!("CanvasPick_{MESH}_{index}"), None, &state.rel_path(&asset.path), ""));
            }
            if (page + 1) * PAGE < models.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
            if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
            entries
        }
        _ => {
            let mut entries = crate::inspector_2d_actions::sprite_picker_entries(state, picker);
            entries.remove(0);
            entries
        }
    })
}

fn bind_mesh(state: &mut EditorState, app: &mut App, path: &Path) -> Result<(), Issue> {
    let fail = |reason| Issue::new("mesh_path", reason);
    if !path.starts_with(&state.assets_root) || !state.asset_index.iter().any(|asset| !asset.is_dir && asset.path == path) {
        return Err(fail("Select a model from this project's Assets".into()));
    }
    let model = me_asset::ModelSource::from_file(&state.project_root, path).map_err(fail)?;
    let guid = model.guid.filter(|guid| !guid.is_zero()).ok_or_else(|| fail("Model requires a stable asset GUID".into()))?;
    let index = me_asset::ModelAssetIndex::scan(&state.project_root).map_err(|error| fail(error.to_string()))?;
    let resolved = index.resolve(Some(guid), "").map_err(fail)?;
    if resolved.relative != model.relative { return Err(fail("Model GUID matches another asset".into())); }
    change(state, app, "Bind Particle Mesh", |modules| {
        modules.mesh_guid = Some(guid);
        modules.mesh_path.clone_from(&model.relative);
        Ok(())
    })
}

pub(crate) fn drop_mesh(state: &mut EditorState, app: &mut App, hit: &str, path: &Path, owners: Option<&(Vec<Entity>, u64)>, source: Option<&crate::asset_db::relocation::MoveSource>) -> bool {
    if hit != MESH { return false; }
    let result = if owners.is_some_and(|(targets, revision)| targets == state.inspected_entities() && *revision == state.asset_index_revision)
        && source.is_some_and(|source| source.current(state, path)) {
        bind_mesh(state, app, path)
    } else { Err(Issue::new("mesh_path", "Selection or project asset changed during drag")) };
    state.particle_3d_inspector.issue = result.err();
    true
}

fn choose_frame(state: &mut EditorState, app: &mut App, picker: &str, option: &str) -> Result<(), Issue> {
    let invalid = || Issue::new("flipbook.frames", "Sprite or slice is unavailable");
    let (index, slice) = option.split_once('-').unwrap_or((option, "0"));
    let asset = index.parse::<usize>().ok().and_then(|index| state.asset_index.get(index)).ok_or_else(invalid)?;
    let slice = slice.parse::<u32>().map_err(|_| invalid())?;
    let meta = crate::canvas_preview::asset_meta(&asset.path).filter(|meta| asset.path.is_file() && meta.importer == me_asset::ImporterKind::Sprite
        && !meta.guid.is_zero() && (slice == 0 || meta.sprite.slices.iter().filter(|frame| frame.id == slice).count() == 1)).ok_or_else(invalid)?;
    let frame = ParticleFlipbookFrame2D { sprite_guid: Some(meta.guid), sprite_path: state.rel_path(&asset.path), sprite_slice_id: slice };
    let replace = frame_index(picker, FRAME);
    change(state, app, "Set Particle Flipbook Frame", |value| {
        if let Some(index) = replace {
            *value.flipbook.frames.get_mut(index).ok_or_else(invalid)? = frame.clone();
        } else {
            value.flipbook.frames.push(frame.clone());
        }
        Ok(())
    })
}

fn choose(state: &mut EditorState, app: &mut App, picker: &str, option: &str) -> Result<(), Issue> {
    if !state.particle_3d_inspector.module_picker.take().is_some_and(|stamp| stamp.matches(state, true)) {
        return Err(Issue::new("modules", "Selection or project asset changed while choosing"));
    }
    match picker {
        MESH if option == "none" => change(state, app, "Clear Particle Mesh", |value| {
            value.mesh_guid = None;
            value.mesh_path.clear();
            value.render_mesh = false;
            Ok(())
        }),
        MESH => {
            let path = option.parse::<usize>().ok().and_then(|i| state.asset_index.get(i)).map(|entry| entry.path.clone())
                .ok_or_else(|| Issue::new("mesh_path", "Model is unavailable"))?;
            bind_mesh(state, app, &path)
        }
        MODE | PHASE => change(state, app, "Set Particle Flipbook Playback", |value| {
            match (picker, option) {
                (MODE, "0") if mode(value) != 0 => value.flipbook.mode = Mode::OverLifetime { cycles: 1 },
                (MODE, "1") if mode(value) != 1 => value.flipbook.mode = Mode::FixedFps { fps: 12.0 },
                (MODE, "2") => value.flipbook.mode = Mode::Static,
                (PHASE, "0") if phase(value) != 0 => value.flipbook.start_phase = Phase::FixedFrame(0),
                (PHASE, "1") => value.flipbook.start_phase = Phase::RandomFrame,
                _ => {}
            }
            Ok(())
        }),
        _ => choose_frame(state, app, picker, option),
    }
}

pub(super) fn handle(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some((picker, value)) = name.strip_prefix("CanvasPick_").and_then(|name| name.rsplit_once('_')) && is_picker(picker) {
        state.particle_3d_inspector.issue = choose(state, app, picker, value).err();
        return true;
    }
    if let Some(group) = name.strip_prefix("Particle3DFold").and_then(|id| GROUP.iter().position(|(group, _)| *group == id)) {
        state.particle_3d_inspector.module_folds[group] ^= true;
        state.focus_panel = FocusPanel::Inspector;
        state.particle_3d_inspector.focus = Some(name.into());
        return true;
    }
    let field = name.strip_prefix(super::fields::PREFIX).filter(|field| numeric(field));
    let delete = frame_index(name, DELETE_FRAME);
    if !is_picker(name) && field.is_none() && delete.is_none() && !matches!(name, DRAW_MESH | COLLISION | FLIPBOOK | WRAP) { return false; }
    if !editable(state, app) { return true; }
    state.focus_panel = FocusPanel::Inspector;
    state.particle_3d_inspector.focus = Some(name.into());
    if let Some(field) = field { super::fields::begin(state, app, field); return true; }
    if is_picker(name) {
        state.particle_3d_inspector.module_picker = Some(EditStamp::new(state));
        open_picker(state, name);
        return true;
    }
    let values = values(state, app).unwrap_or_default();
    let choice = |read: fn(&Modules) -> bool| !agreed(&values, read).unwrap_or(false);
    let checked = match name {
        DRAW_MESH => choice(|value| value.render_mesh),
        COLLISION => choice(|value| value.collision.enabled),
        FLIPBOOK => choice(|value| value.flipbook.enabled),
        WRAP => choice(|value| value.flipbook.wrap == Wrap::Clamp),
        _ => false,
    };
    state.particle_3d_inspector.issue = change(state, app, "Edit Particle Modules", |value| {
        match name {
            DRAW_MESH => value.render_mesh = checked,
            COLLISION => value.collision.enabled = checked,
            FLIPBOOK => value.flipbook.enabled = checked,
            WRAP => value.flipbook.wrap = if checked { Wrap::Clamp } else { Wrap::Loop },
            _ => if let Some(index) = delete {
                if index >= value.flipbook.frames.len() { return Err(Issue::new("flipbook.frames", "Frame is unavailable")); }
                value.flipbook.frames.remove(index);
                if let Phase::FixedFrame(start) = &mut value.flipbook.start_phase {
                    if *start as usize > index { *start -= 1; }
                    *start = (*start).min(value.flipbook.frames.len().saturating_sub(1) as u32);
                }
            }
        }
        Ok(())
    }).err();
    true
}
