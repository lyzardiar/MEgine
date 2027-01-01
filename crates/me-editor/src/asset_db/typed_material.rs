use crate::{
    inspector_panel::script_assets,
    kit,
    project_panel::preview_stamp::FileStamp,
    state::{EditorState, FocusPanel},
    theme_ext::pk,
};
use me_app::App;
use me_asset::{AlphaMode, MaterialAsset, ShadingModel};
use me_ecs::Entity;
use me_render::MeshRenderer;
use me_scene::{SceneName, SceneOp, TransactionBatch};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(crate) mod editor;
mod legacy;

const MAX_BYTES: u64 = 64 * 1024;
const DROP_PREFIX: &str = "TypedMaterialDrop_";
const APPLY: &str = "ApplyTypedMaterial_";
const FACTORS_ONLY: &str = "ApplyLegacyFactorsOnly_";

#[derive(Clone, Copy)]
enum Scope {
    Plain,
    Mapped(FileStamp, blake3::Hash),
    Invalid,
}

pub(crate) struct Inspection {
    project: PathBuf,
    mount: PathBuf,
    path: PathBuf,
    revision: u64,
    checked: Instant,
    scope: Scope,
}

impl Inspection {
    fn matches(&self, state: &EditorState, path: &Path) -> bool {
        self.path == path && self.mount == state.assets_root && self.project == state.project_root
            && self.revision == state.asset_index_revision
    }
}

// One selected material per editor. Never read maps on the UI thread.
// The cached classification drives layout only. A click always rereads the file.
fn inspect(state: &EditorState, path: &Path) -> Scope {
    if let Some(cached) = state.material_asset_inspection.borrow().as_ref()
        && cached.matches(state, path) && cached.checked.elapsed() < Duration::from_millis(500)
    {
        return cached.scope;
    }
    let scope = read_text(state, path).and_then(|(text, stamp)| {
        let factors = legacy::inspect(&text)?;
        factors.merge(MeshRenderer::default())?;
        Ok(if factors.mapped()? {
            Scope::Mapped(stamp, blake3::hash(text.as_bytes()))
        } else { Scope::Plain })
    }).unwrap_or(Scope::Invalid);
    state.material_asset_inspection.replace(Some(Inspection {
        project: state.project_root.clone(), mount: state.assets_root.clone(), path: path.to_owned(),
        revision: state.asset_index_revision, checked: Instant::now(), scope,
    }));
    scope
}

pub(crate) fn is_asset(path: &Path) -> bool {
    legacy::supports(path) || path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ron"))
        && path.file_stem().is_some_and(|stem| {
            Path::new(stem)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("mmat"))
        })
}

pub(crate) fn parse(text: &str) -> Result<MaterialAsset, String> {
    let asset = ron::Options::default()
        .with_recursion_limit(16)
        .from_str::<MaterialAsset>(text)
        .map_err(|error| format!("Invalid Material RON: {error}"))?;
    if asset.schema_version != MaterialAsset::default().schema_version {
        return Err(format!(
            "Unsupported Material schema version {}",
            asset.schema_version
        ));
    }
    if let Some(path) = &asset.surface_shader { me_asset::surface_shader::validate_reference(None, path)?; }
    if !asset.occlusion_strength.is_finite() || !(0.0..=1.0).contains(&asset.occlusion_strength) {
        return Err("Occlusion strength must be finite and within 0..=1.".into());
    }
    if !asset
        .base_color
        .iter()
        .all(|factor| (0.0..=1.0).contains(factor))
        || !asset.emissive_strength.is_finite()
        || asset.emissive_strength < 0.0
        || !asset.emissive.iter().all(|&factor| {
            factor.is_finite() && factor >= 0.0 && factor * asset.emissive_strength <= 65504.0
        })
        || !(0.0..=1.0).contains(&asset.alpha_cutoff)
    {
        return Err("Invalid base color, emission or alpha cutoff.".into());
    }
    if asset.alpha_mode == AlphaMode::Blend && !asset.double_sided {
        return Err("The native blended pass requires Double Sided.".into());
    }
    if asset.alpha_mode == AlphaMode::Mask
        && asset.alpha_cutoff > 0.0
        && asset.alpha_cutoff <= 0.001
    {
        return Err("An Alpha Mask cutoff must be zero or greater than 0.001.".into());
    }
    me_scene::transaction::validate_mesh_material(&material(&asset, MeshRenderer::default()))
        .map_err(|error| error.to_string())?;
    Ok(asset)
}

fn material(asset: &MaterialAsset, current: MeshRenderer) -> MeshRenderer {
    let mut base_color = asset.base_color;
    if asset.alpha_mode == AlphaMode::Opaque {
        base_color[3] = 1.0;
    }
    MeshRenderer {
        base_color,
        metallic: asset.metallic,
        roughness: asset.roughness,
        emissive: asset
            .emissive
            .map(|factor| factor * asset.emissive_strength),
        shading_model: asset.shading_model.id(),
        normal_scale: asset.normal_scale,
        double_sided: asset.double_sided,
        transparent: asset.alpha_mode == AlphaMode::Blend,
        alpha_cutoff: if asset.alpha_mode == AlphaMode::Mask {
            asset.alpha_cutoff
        } else {
            0.0
        },
        albedo_tex: 0,
        normal_tex: 0,
        orm_tex: 0,
        emissive_tex: 0,
        ..current
    }
}

fn read_text(state: &EditorState, path: &Path) -> Result<(String, FileStamp), String> {
    if !is_asset(path) {
        return Err("Expected a .mmat.ron or .mmat material.".into());
    }
    let _parents = if legacy::supports(path) {
        Some(super::trash::pin_asset_parents(state, path).map_err(|error| error.to_string())?)
    } else { None };
    let path = script_assets::safe_asset(state, &state.rel_path(path))
        .ok_or("Expected a project material file")?;
    let file =
        me_project::open_plain_file(&path, false, false).map_err(|error| error.to_string())?;
    let stamp = FileStamp::from_open(&file).ok_or("Cannot identify material file.")?;
    let mut text = String::new();
    (&file).take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    if text.len() as u64 > MAX_BYTES {
        return Err("Material exceeds 64 KiB.".into());
    }
    if stamp.len != text.len() as u64 || FileStamp::from_open(&file) != Some(stamp) {
        return Err("Material changed during inspection.".into());
    }
    Ok((text, stamp))
}

pub(crate) fn open(state: &mut EditorState, path: &Path) {
    if state.inspector_locked {
        state.log("WARN", "Unlock Inspector to inspect the material asset.");
        return;
    }
    crate::control_actions::inspect_asset(state, path.to_owned());
    crate::asset_db::material_inspector::leave(state);
    state.focus_panel = FocusPanel::Project;
    state.open_dock_panel("inspector", "Inspector", &["lighting"]);
    state.material_asset_inspection.take();
    if legacy::supports(path) && let Err(error) = read_text(state, path)
        .and_then(|(text, _)| legacy::parse(&text))
        .and_then(|factors| factors.merge(MeshRenderer::default()))
    {
        state.log("WARN", format!("Cannot apply '{}': {error}", state.asset_rel(path)));
    }
}

fn editable(state: &EditorState) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
}

fn apply(state: &mut EditorState, app: &mut App, path: &Path, target: Option<Entity>, explicit: Option<&str>) {
    let legacy = legacy::supports(path);
    let result = (|| {
        if !editable(state) {
            return Err("Stop Play mode or resume the editor before applying a material.".into());
        }
        let entity = target.ok_or("Select a GameObject with a Mesh Renderer.")?;
        let reason = crate::inspector_actions::components::blocked(state, app, entity);
        if !reason.is_empty() { return Err(reason.into()); }
        if state.prefab_drag.is_some() { return Err("Finish the current Inspector edit first.".into()); }
        let current = app
            .world
            .get::<MeshRenderer>(entity)
            .copied()
            .ok_or("The target has no Mesh Renderer.")?;
        let (text, stamp) = read_text(state, path)?;
        let (next, shader, adv) = if let Some(command) = explicit {
            let digest = blake3::hash(text.as_bytes());
            let confirmed = state.material_asset_inspection.borrow().as_ref().is_some_and(|displayed| {
                displayed.matches(state, path) && matches!(displayed.scope,
                    Scope::Mapped(previous, hash) if previous == stamp && hash == digest)
            });
            if !legacy || !confirmed || command != factors_id(path, entity, digest) {
                return Err("Material or target changed. Review the Inspector and try again.".into());
            }
            let factors = legacy::inspect(&text)?;
            if !factors.mapped()? { return Err("Source texture slots changed.".into()); }
            (factors.merge(current)?, None, None)
        } else if legacy {
            (legacy::parse(&text)?.merge(current)?, None, None)
        } else {
            let asset = parse(&text)?;
            let shader = asset.surface_shader.as_deref().map(|path| crate::inspector_actions::material::resolve_surface_shader(state, path)).transpose()?;
            let adv = me_render::AdvancedPbr3D {
                clearcoat: asset.clearcoat,
                clearcoat_roughness: asset.clearcoat_roughness,
                clearcoat_normal_tex: 0,
                subsurface_color: asset.subsurface_color,
                subsurface_strength: asset.subsurface_strength,
                subsurface_wrap: asset.subsurface_wrap,
                subsurface_thickness: asset.subsurface_thickness,
                anisotropy: asset.anisotropy,
                anisotropy_rotation: asset.anisotropy_rotation,
            }.sanitized();
            let adv = (adv != me_render::AdvancedPbr3D::default()).then_some(adv);
            (material(&asset, current), shader, adv)
        };
        Ok::<_, String>((entity, next, shader, adv))
    })();
    if explicit.is_some() && result.is_err() { state.material_asset_inspection.take(); }
    match result {
        Ok((entity, material, shader, adv)) => {
            let op = SceneOp::SetMeshMaterial {
                entity_bits: entity.to_bits(),
                material: Box::new(material),
                textures: app.world.get::<me_scene::MeshTextureRefs>(entity).cloned(),
            };
            let mut ops = vec![op];
            if !legacy {
                ops.push(crate::canvas_ops::edit_op(entity, me_scene::CanvasComponentEdit::MeshSurfaceShader(shader)));
                if let Some(pbr) = adv {
                    ops.push(SceneOp::SetAdvancedPbr3D { entity_bits: entity.to_bits(), pbr: Some(Box::new(pbr)) });
                } else if app.world.get::<me_render::AdvancedPbr3D>(entity).is_some() {
                    ops.push(SceneOp::SetAdvancedPbr3D { entity_bits: entity.to_bits(), pbr: None });
                }
            }
            let _ = state.commit_tx(
                app,
                TransactionBatch {
                    label: if explicit.is_some() { "Apply Factors Only" }
                        else if legacy { "Apply Legacy Material Factors" } else { "Apply Typed Material" }.into(),
                    ops,
                },
            );
        }
        Err(error) => state.log(
            if legacy { "WARN" } else { "ERR" },
            format!("Cannot apply '{}': {error}", state.asset_rel(path)),
        ),
    }
}

fn apply_id(path: &Path, target: Entity) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{APPLY}{}_{:016x}", target.to_bits(), hasher.finish())
}

fn factors_id(path: &Path, target: Entity, digest: blake3::Hash) -> String {
    format!("{FACTORS_ONLY}{}_{digest}", apply_id(path, target))
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if editor::command(name, state, app) {
        return true;
    }
    let explicit = name.starts_with(FACTORS_ONLY);
    if !explicit && !name.starts_with(APPLY) {
        return false;
    }
    if let Some(path) = state.selected_asset.clone().filter(|path| is_asset(path))
        && let Some(entity) = state.inspected_entity()
        && (if explicit {
            legacy::supports(&path) && !state.inspector_locked && state.selected == Some(entity)
                && !state.multi_selected()
        } else { name == apply_id(&path, entity) })
    {
        apply(state, app, &path, Some(entity), explicit.then_some(name));
    } else {
        state.log("WARN", "The displayed material or target changed.");
    }
    true
}

pub(crate) fn drop_name(entity: Entity) -> String {
    format!("{DROP_PREFIX}{}", entity.to_bits())
}

pub(crate) fn has_drop_slot(tree: &UiTree) -> bool {
    tree.iter()
        .any(|(_, node)| node.name.starts_with(DROP_PREFIX))
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, hit: &str, path: &Path) -> bool {
    if !is_asset(path) {
        return false;
    }
    let on_slot = hit.starts_with(DROP_PREFIX);
    let Some(target) = hit
        .strip_prefix(DROP_PREFIX)
        .or_else(|| hit.strip_prefix("EntityRow_"))
    else {
        return false;
    };
    let entity = target.parse::<u64>().ok().and_then(Entity::try_from_bits);
    if on_slot && entity != state.inspected_entity() {
        state.log(
            "WARN",
            "The Inspector target changed before dropping the material.",
        );
    } else {
        apply(state, app, path, entity, None);
    }
    true
}

pub(crate) fn build(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    path: &Path,
    width: f32,
    height: f32,
) -> UiNodeId {
    if !legacy::supports(path) {
        return editor::build_mmat_ron(tree, app, state, path, width, height);
    }
    let panel = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle {
            width: Some(width),
            height: Some(height),
            gap: 6.0,
            pad: Some([12.0, 8.0, 12.0, 8.0]),
            clip_children: true,
            fill_color: pk::SIDE,
            ..Default::default()
        },
    );
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let widest = Some((width - 24.0).max(1.0));
    let title = kit::text(
        tree,
        "TypedMaterialTitle",
        &name,
        14.0,
        pk::TEXT,
        FontKind::SansSemibold,
        widest,
    );
    tree.add_child(panel, title);
    let target = state
        .inspected_entity()
        .filter(|&entity| app.world.get::<MeshRenderer>(entity).is_some());
    let description = target.map_or_else(
        || "Select a GameObject with a Mesh Renderer.".into(),
        |entity| {
            let name = app
                .world
                .get::<SceneName>(entity)
                .map_or("Mesh Renderer", |name| name.0.as_str());
            format!("Apply to {name}")
        },
    );
    let hint = kit::text(
        tree,
        "TypedMaterialTarget",
        &description,
        12.0,
        pk::TEXT,
        FontKind::Sans,
        widest,
    );
    tree.add_child(panel, hint);
    let legacy = legacy::supports(path);
    let scope = if legacy { inspect(state, path) } else { Scope::Plain };
    let room = (width - 24.0).max(1.0);
    let notes: &[&str] = match scope {
        Scope::Mapped(..) if room >= kit::measure("Keep target maps and UVs.", 11.0, FontKind::Sans) + 2.0 =>
            &["Skip all source maps.", "Keep target maps and UVs."],
        Scope::Mapped(..) => &["Skip source maps.", "Keep maps & UVs."],
        Scope::Invalid => &["Cannot apply.", "Check material file."],
        Scope::Plain if legacy => &["Keep maps & UVs."],
        Scope::Plain => &[],
    };
    let mut fits = true;
    for (index, &message) in notes.iter().enumerate() {
        let id = if index == 0 { "LegacyMaterialScope" } else { "LegacyMaterialTargetMaps" };
        let note = kit::text(tree, id, message, 11.0, pk::MUTED, FontKind::Sans, widest);
        fits &= kit::measure(message, 11.0, FontKind::Sans) + 2.0 <= room;
        tree.add_child(panel, note);
    }
    let action = kit::row(tree, "TypedMaterialActions", 26.0, 0.0, [0.0; 2]);
    let controls_height = 114.0 + 23.0 * notes.len() as f32;
    let label = if matches!(scope, Scope::Mapped(..)) {
        if kit::text_btn_width("Apply Factors Only", false, false) <= room { "Apply Factors Only" }
        else { "Factors Only" }
    } else { "Apply Factors" };
    if let Some(entity) = target.filter(|&entity| editable(state)
        && (!legacy || state.prefab_drag.is_none() && !state.inspector_locked
            && crate::inspector_actions::components::blocked(state, app, entity).is_empty()))
        && !matches!(scope, Scope::Invalid)
        && fits && kit::text_btn_width(label, false, false) <= room
        && (!matches!(scope, Scope::Mapped(..)) || height >= controls_height - 20.0)
    {
        let id = if let Scope::Mapped(_, digest) = scope {
            factors_id(path, entity, digest)
        } else { apply_id(path, entity) };
        let button = kit::text_btn(
            tree,
            state,
            &id,
            None,
            label,
            false,
            26.0,
            true,
            false,
            pk::PINK,
        );
        if matches!(scope, Scope::Mapped(..)) {
            tree.get_mut(button).unwrap().accessible_label =
                Some("Apply Factors Only. Skip source textures and keep target maps and UVs.".into());
        }
        tree.add_child(action, button);
    }
    tree.add_child(panel, action);
    crate::inspector_components::static_preview::attach(tree, panel, state, path, width - 24.0, height - controls_height);
    panel
}

#[cfg(test)]
mod tests;
