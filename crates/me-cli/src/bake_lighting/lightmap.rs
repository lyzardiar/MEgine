//! CPU-only bake from a validated scene probe pair. No GPU capture or scene format change.
//! --bind explicitly publishes the existing MeshTextureRefs emission reference last.

use me_app::{App, CorePlugin};
use me_asset::{AssetMeta, ImporterKind};
use me_project::{Project, Role, SceneWriter};
use me_render::{ExtractedScene, RenderPlugin, reflection_probe::reflection_probe_paths};
use me_scene::{MeshTextureRef, SceneAsset, format};
use std::{io::Cursor, path::Path};

mod irradiance;
mod publish;
#[cfg(test)]
mod tests;

use irradiance::Receiver;
use publish::Revision;

fn receiver(scene: &SceneAsset, id: u64) -> Result<Receiver, String> {
    let row = scene.entities.iter().find(|row| row.stable_id == id).ok_or_else(|| format!("missing lightmap receiver {id}"))?;
    let mesh = row.mesh.as_ref().ok_or("lightmap receiver has no mesh")?;
    if !row.is_static || row.skinned_mesh_3d.is_some() || row.static_mesh_3d.is_some() || !mesh.enabled {
        return Err("expected an enabled static built-in lightmap receiver".into());
    }
    if row.mesh_surface_shader.is_some() || mesh.shading_model != 0 || mesh.transparent || mesh.double_sided || mesh.alpha_cutoff != 0.0 || mesh.emissive != [0.0; 3] || mesh.emissive_tex != 0 {
        return Err("lightmap requires single-sided opaque PBR with zero emission".into());
    }
    if mesh.uv_tiling != [1.0; 2] || mesh.uv_offset != [0.0; 2] {
        return Err("lightmap requires unmodified UVs".into());
    }

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let entities = format::try_restore_scene_snapshot(&mut app.world, scene).map_err(|e| e.to_string())?;
    app.tick_edit_only();
    let draws = &app.world.resource::<ExtractedScene>().draws;
    let draw = draws.iter().find(|draw| Some(&draw.entity) == entities.get(&id)).ok_or("lightmap receiver is inactive")?;
    Receiver::new(draw.mesh_id, draw.model)
}

fn metadata(path: &str, image: &Revision, sidecar: &Revision) -> Result<(AssetMeta, Vec<u8>), String> {
    match (&image.bytes, &sidecar.bytes) {
        (None, None) => {
            let mut meta = AssetMeta::for_path(path, ImporterKind::TextureColor);
            meta.guid = me_base::AssetGuid::from_hash(me_project::unique_id().map_err(|e| e.to_string())?.as_bytes());
            let bytes = ron::ser::to_string_pretty(&meta, Default::default()).map_err(|e| e.to_string())?;
            Ok((meta, bytes.into_bytes()))
        }
        (Some(png), Some(bytes)) if irradiance::is_lightmap(png) => {
            let meta = AssetMeta::parse_bytes(bytes).map_err(|e| e.to_string())?;
            if meta.importer != ImporterKind::TextureColor || !meta.texture.srgb || meta.texture.normal_map || meta.guid.is_zero() {
                return Err(format!("invalid lightmap metadata for {path}"));
            }
            Ok((meta, bytes.clone()))
        }
        _ => Err(format!("refusing to overwrite an unrecognized or incomplete lightmap pair at {path}")),
    }
}

pub(super) fn bake(root: &Path, scene: &Path, id: u64, bind: bool) -> Result<(), String> {
    let project = Project::open(root).map_err(|e| e.to_string())?;
    let location = project.scene(Some(scene), Role::Editor, true).map_err(|e| e.to_string())?;
    if !location.relative.starts_with("assets") || location.relative.extension().is_none_or(|ext| ext != "ron") {
        return Err("lightmaps require a source .mscene.ron under assets/".into());
    }
    let root = &project.root;
    let path = root.join(&location.relative);
    let _pins = path.parent().unwrap().ancestors().take_while(|p| p.starts_with(root))
        .map(me_project::pin_plain_directory).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let [descriptor, radiance] = reflection_probe_paths(&location.absolute);
    let _probes = SceneWriter::try_lock(root, &descriptor).map_err(|e| format!("cannot lock probes: {e}"))?;
    let _scene = SceneWriter::try_lock(root, &location.absolute).map_err(|e| format!("cannot lock scene: {e}"))?;
    let scene = Revision::read(path)?;
    let (mut snapshot, diagnostics) = format::load_scene_ron_bytes_with_diagnostics(&scene.path, scene.required()?).map_err(|e| e.to_string())?;
    if bind && (diagnostics.upgraded_from_legacy() || !diagnostics.relative_joint_normalization.is_empty()) {
        return Err("save the current scene version before binding a lightmap".into());
    }
    let surface = if snapshot.entities.iter().any(|row| row.prefab_link.is_some()) {
        let mut resolved = snapshot.clone();
        me_scene::scene_switch::prepare_scene_prefabs(root, &mut resolved)?;
        receiver(&resolved, id)?
    } else { receiver(&snapshot, id)? };
    let relative = location.relative.with_extension(format!("{id}.lightmap.png"));
    let key = relative.to_string_lossy().replace('\\', "/");
    let image = Revision::read(root.join(relative))?;
    let sidecar = Revision::read(AssetMeta::sidecar_path(&image.path))?;
    let (meta, meta_bytes) = metadata(&key, &image, &sidecar)?;
    let reference = MeshTextureRef { path: key, guid: Some(meta.guid) };
    let row = snapshot.entities.iter_mut().find(|row| row.stable_id == id).ok_or("expected a scene-owned lightmap receiver")?;
    if row.prefab_link.is_some() { return Err("lightmap receiver must be a scene-owned mesh".into()); }
    let channel = &mut row.mesh_textures.get_or_insert_default().emission;
    let scene_bytes = match channel {
        Some(current) if current.path == reference.path && current.guid.is_none_or(|guid| guid == meta.guid) => None,
        Some(_) => return Err("lightmap receiver already has a different emission map".into()),
        None if bind => {
            *channel = Some(reference.clone());
            Some(format::prepare_scene_ron_canonical(&scene.path, &snapshot).map_err(|e| e.to_string())?.into_bytes())
        }
        None => None,
    };

    let descriptor = Revision::read(descriptor)?;
    let radiance = Revision::read(radiance)?;
    let pixels = irradiance::rasterize(surface, descriptor.required()?, radiance.required()?)?;
    let mut png = Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let mut outputs = vec![(&sidecar, meta_bytes), (&image, png.into_inner())];
    if let Some(bytes) = scene_bytes { outputs.push((&scene, bytes)); }
    publish::write(&[&scene, &descriptor, &radiance], &outputs)?;
    println!("{}", image.path.display());
    println!("mesh_textures.emission = Some({})", ron::to_string(&reference).map_err(|e| e.to_string())?);
    Ok(())
}
