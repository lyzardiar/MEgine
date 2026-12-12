use crate::{
    inspector_panel::script_assets,
    kit,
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
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_BYTES: u64 = 64 * 1024;
const DROP_PREFIX: &str = "TypedMaterialDrop_";
const APPLY: &str = "ApplyTypedMaterial_";

pub(crate) fn is_asset(path: &Path) -> bool {
    path.extension()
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
    if asset.surface_shader.is_some() {
        return Err(
            "Custom surface shaders are unavailable for Mesh Renderer material assets.".into(),
        );
    }
    if [
        asset.base_color_texture,
        asset.normal_texture,
        asset.metallic_roughness_texture,
        asset.emissive_texture,
    ]
    .iter()
    .any(Option::is_some)
    {
        return Err(
            "GUID texture maps cannot be stored as typed Mesh Renderer material references.".into(),
        );
    }
    if asset.occlusion_strength != 1.0 {
        return Err(
            "The Mesh Renderer requires Occlusion Strength 1 for this material format.".into(),
        );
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
        shading_model: match asset.shading_model {
            ShadingModel::Pbr => 0,
            ShadingModel::Toon => 1,
            ShadingModel::Unlit => 2,
        },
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

fn read(state: &EditorState, path: &Path) -> Result<MaterialAsset, String> {
    if !is_asset(path) {
        return Err("Expected a .mmat.ron material".into());
    }
    let path = script_assets::safe_asset(state, &state.rel_path(path))
        .ok_or("Expected a project material file")?;
    let file =
        me_project::open_plain_file(&path, false, false).map_err(|error| error.to_string())?;
    let mut text = String::new();
    file.take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    if text.len() as u64 > MAX_BYTES {
        return Err("Material RON exceeds 64 KiB.".into());
    }
    parse(&text)
}

#[derive(Default)]
pub(crate) struct Cache(RefCell<Option<Summary>>);

struct Summary {
    path: PathBuf,
    revision: u64,
    checked: Instant,
    asset: Result<MaterialAsset, String>,
}

fn inspect(state: &EditorState, path: &Path) -> Result<MaterialAsset, String> {
    let mut cache = state.typed_material.0.borrow_mut();
    if cache.as_ref().is_none_or(|entry| {
        entry.path != path
            || entry.revision != state.asset_index_revision
            || entry.checked.elapsed() >= Duration::from_secs(1)
    }) {
        *cache = Some(Summary {
            path: path.to_owned(),
            revision: state.asset_index_revision,
            checked: Instant::now(),
            asset: read(state, path),
        });
    }
    cache.as_ref().unwrap().asset.clone()
}

pub(crate) fn open(state: &mut EditorState, path: &Path) {
    if state.inspector_locked {
        state.log("WARN", "Unlock Inspector to inspect the material asset.");
        return;
    }
    crate::control_actions::inspect_asset(state, path.to_owned());
    state.focus_panel = FocusPanel::Project;
    state.open_dock_panel("inspector", "Inspector", &["lighting"]);
}

fn editable(state: &EditorState) -> bool {
    !state.is_playing && !state.is_paused && state.script_debug.paused.is_none()
}

fn apply(state: &mut EditorState, app: &mut App, path: &Path, target: Option<Entity>) {
    let result = (|| {
        if !editable(state) {
            return Err("Stop Play mode or resume the editor before applying a material.".into());
        }
        let entity = target.ok_or("Select a GameObject with a Mesh Renderer.")?;
        let current = app
            .world
            .get::<MeshRenderer>(entity)
            .copied()
            .ok_or("The target has no Mesh Renderer.")?;
        let asset = read(state, path)?;
        Ok::<_, String>((entity, material(&asset, current)))
    })();
    match result {
        Ok((entity, material)) => {
            let op = SceneOp::SetMeshMaterial {
                entity_bits: entity.to_bits(),
                material: Box::new(material),
            };
            let _ = state.commit_tx(
                app,
                TransactionBatch {
                    label: "Apply Typed Material".into(),
                    ops: vec![op],
                },
            );
        }
        Err(error) => state.log(
            "ERR",
            format!("Cannot apply '{}': {error}", state.asset_rel(path)),
        ),
    }
}

fn apply_id(path: &Path, target: Entity) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{APPLY}{}_{:016x}", target.to_bits(), hasher.finish())
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with(APPLY) {
        return false;
    }
    if let Some(path) = state.selected_asset.clone().filter(|path| is_asset(path))
        && let Some(entity) = state.inspected_entity()
        && name == apply_id(&path, entity)
    {
        apply(state, app, &path, Some(entity));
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
        apply(state, app, path, entity);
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
    let asset = inspect(state, path);
    let target = state
        .inspected_entity()
        .filter(|&entity| app.world.get::<MeshRenderer>(entity).is_some());
    let summary = match &asset {
        Ok(asset) => format!(
            "{:?} · {:?} · Local Mesh Renderer factors",
            asset.shading_model, asset.alpha_mode
        ),
        Err(error) => error.clone(),
    };
    let summary_width = (width - 24.0).max(1.0);
    let summary_height =
        kit::wrapped_text_height(&summary, 11.5, FontKind::Sans, summary_width).max(19.0);
    let summary = tree.spawn(
        "TypedMaterialSummary",
        WidgetKind::Label {
            text: summary,
            font_size: 11.5,
        },
        UiStyle {
            width: Some(summary_width),
            height: Some(summary_height),
            text_color: if asset.is_ok() { pk::MUTED } else { pk::WARN },
            text_align: me_ui::TextAlign::Left,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.add_child(panel, summary);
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
    let action = kit::row(tree, "TypedMaterialActions", 26.0, 0.0, [0.0; 2]);
    if let Some(entity) = target.filter(|_| editable(state) && asset.is_ok()) {
        let button = kit::text_btn(
            tree,
            state,
            &apply_id(path, entity),
            None,
            "Apply Factors",
            false,
            26.0,
            true,
            false,
            pk::PINK,
        );
        tree.add_child(action, button);
    }
    tree.add_child(panel, action);
    panel
}

#[cfg(test)]
mod tests;
