//! Run fixture replays through the native Player offscreen session.

use super::begin_offscreen_session_with;
use crate::{args::Options, end_player_session, load_app};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_platform::vfs::{OsDirectoryMount, Vfs};
use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D, blend_tree_evidence::Replay};
use std::{collections::{BTreeMap, btree_map::Entry}, path::Path, sync::Arc};

fn package_vfs(project: &Path) -> Vfs {
    let mut vfs = Vfs::new();
    vfs.mount(0, Arc::new(OsDirectoryMount::new(project)));
    vfs
}

pub(crate) fn load_cooked_animator_scene(project: &Path, scene: Option<&Path>) -> Result<App, String> {
    let scene = scene.ok_or("Cooked Animator trace requires a startup scene")?;
    let relative = scene.strip_prefix(project).map_err(|error| error.to_string())?.to_string_lossy().replace('\\', "/");
    let document = me_scene::load_scene_from_vfs(&package_vfs(project), &relative).map_err(|error| error.to_string())?;
    let mut app = crate::new_player_app(true);
    crate::restore_player_scene(&mut app, project, scene, &document)?;
    Ok(app)
}

pub(super) fn run_cooked(app: &mut App, project: &Path, scene: &Path, script_entry: Option<String>, options: &Options, output: &Path) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct Manifest { startup_scene: String, animation_assets: Vec<String> }

    let vfs = package_vfs(project);
    let bytes = vfs.read_bytes("build-manifest.ron").map_err(|error| format!("Cooked Animator manifest: {error}"))?;
    let manifest: Manifest = ron::de::from_bytes(&bytes).map_err(|error| format!("Cooked Animator manifest: {error}"))?;
    let relative = scene.strip_prefix(project).map_err(|error| error.to_string())?.to_string_lossy().replace('\\', "/");
    if relative != manifest.startup_scene || !relative.ends_with(".mscene.bin") {
        return Err("Cooked Animator trace requires the binary startup scene in build-manifest.ron".into());
    }
    let source_name = Path::new(&relative).with_extension("ron");
    let [replay] = Replay::for_scene(&source_name)? else { return Err("Cooked Animator trace requires a single replay case".into()); };
    if !matches!(replay, Replay::OverrideLayer(_)) { return Err("Cooked Animator trace requires an override layer fixture".into()); }
    for path in &manifest.animation_assets {
        me_project::contained_file(project, Path::new(path), "AnimationPayloadMissing").map_err(|error| error.to_string())?;
    }
    let assets = AnimationAssets2D::load_from_vfs(&mut app.world, &vfs, &manifest.animation_assets)?;
    assets.validate_packaged_motions()?;
    let sprites = me_asset::SpriteAssetIndex::scan(project).map_err(|error| error.to_string())?;
    let mut sprite_payload = BTreeMap::new();
    for reference in assets.sprite_references() {
        let context = |error| assets.sprite_preflight_error(reference, error);
        let source = sprites.resolve(reference.guid, &reference.path).map_err(|error| context(error.to_string()))?;
        let (settings, size) = match sprite_payload.entry(source.relative.as_str()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let sidecar = format!("{}.meta", source.relative);
                for path in [&source.relative, &sidecar] {
                    me_project::contained_file(project, Path::new(path), "AnimationSpriteMissing").map_err(|error| context(error.to_string()))?;
                }
                let bytes = vfs.read_bytes(&source.relative).map_err(|error| context(error.to_string()))?;
                let meta: me_asset::AssetMeta = ron::de::from_bytes(&vfs.read_bytes(&sidecar).map_err(|error| context(error.to_string()))?)
                    .map_err(|error| context(error.to_string()))?;
                let image = me_asset::decode_source_image(&source.path, &bytes).map_err(|error| context(error.to_string()))?;
                entry.insert((meta.sprite, [image.width(), image.height()]))
            }
        };
        settings.region(*size, reference.slice_id).map_err(|error| context(error.to_string()))?;
    }
    let canvas = crate::canvas::PlayerCanvas::new(app, options.width, options.height, 1.0, options.width.max(options.height))?;
    crate::begin_player_session(app, project, script_entry)?;
    AnimationRuntime2D::begin(&mut app.world, assets);
    let initial = replay.initialize(app)?;
    AnimationRuntime2D::dispatch_initial_events(&mut app.world);
    replay.record(app, initial, output, |app| {
        canvas.tick_fixed(app).then_some(()).ok_or_else(|| "Player Canvas viewport could not advance a fixed step".into())
    })?;
    let evidence = serde_json::json!({"scene": relative, "loader": "package-vfs", "animation_assets": manifest.animation_assets, "sprites": sprite_payload.keys().collect::<Vec<_>>()});
    std::fs::write(output.join("package-vfs.json"), serde_json::to_vec_pretty(&evidence).map_err(|error| error.to_string())?).map_err(|error| error.to_string())
}

pub(super) fn run(app: &mut App, project: &Path, scene: &Path, script_entry: Option<String>, options: &Options, output: &Path) -> Result<(), String> {
    let replays = Replay::for_scene(scene)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| format!("initialize headless GPU: {error}"))?;
    for (index, &replay) in replays.iter().enumerate() {
        if index != 0 {
            let fresh = load_app(project, Some(scene), true)?;
            end_player_session(app);
            *app = fresh;
        }
        let mut initial = None;
        let (canvas, mut presentation) = begin_offscreen_session_with(app, project, None, script_entry.clone(), options, &gpu, (None, |app| {
            initial = Some(replay.initialize(app)?);
            Ok(())
        }))?;
        let initial = initial.ok_or("Player did not initialize the Animator fixture before F0")?;
        replay.record(app, initial, output, |app| {
            let stepped = canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); });
            stepped.then_some(()).ok_or_else(|| "Player Canvas viewport could not advance a fixed step".into())
        })?;
    }
    Ok(())
}
