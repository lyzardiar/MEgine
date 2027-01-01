//! Material maps follow the selected, materialized scene records. A preflight
//! keeps fingerprints only; staging reopens the sources one at a time.
use crate::{font_pack::regular_source, package_output::hash_payload_file};
use me_asset::mesh_texture::{Index, Source};
use me_base::AssetGuid;
use me_project::ProjectError;
use me_scene::{MaterialMap, SceneAsset};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    io::Write,
    path::Path,
};

#[derive(PartialEq)]
struct Fingerprint {
    guid: Option<AssetGuid>,
    image: [u8; 32],
    sidecar: Option<blake3::Hash>,
}

impl Fingerprint {
    fn of(source: &Source) -> Self {
        Self {
            guid: source.guid,
            image: source.digest,
            sidecar: source.meta.as_deref().map(blake3::hash),
        }
    }
}

#[derive(Default)]
pub(crate) struct MeshTexturePack(BTreeMap<String, Fingerprint>);

impl MeshTexturePack {
    pub(crate) fn collect<'a>(
        root: &Path,
        scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>,
    ) -> Result<Self, ProjectError> {
        let mut pack = Self::default();
        let mut index = None;
        let mut seen = HashSet::new();
        let mut decals = BTreeSet::new();
        for (scene_path, scene) in scenes {
            for row in &scene.entities {
                if let Some(decal) = &row.decal_projector {
                    for (map, raw) in [
                        (MaterialMap::Base, decal.albedo_path.as_str()),
                        (MaterialMap::Normal, decal.normal_path.as_str()),
                        (MaterialMap::Orm, decal.orm_path.as_str()),
                    ] {
                        let path = raw.trim();
                        if !path.is_empty() {
                            decals.insert((map, path));
                        }
                    }
                }
                let Some(refs) = &row.mesh_textures else { continue };
                for (channel, reference) in [
                    ("Base Map", &refs.base),
                    ("Normal Map", &refs.normal),
                    ("ORM Map", &refs.orm),
                    ("Emission Map", &refs.emission),
                ] {
                    let Some(reference) = reference else { continue };
                    if !seen.insert(reference) {
                        continue;
                    }
                    let context = |detail: String| {
                        ProjectError::at(
                            "MeshTexturePreflightFailed",
                            scene_path,
                            format!(
                                "entity {} ({}) {channel} {:?}: {detail}",
                                row.stable_id, row.name, reference.path
                            ),
                        )
                    };
                    let db = index
                        .get_or_insert_with(|| Index::scan(root))
                        .as_ref()
                        .map_err(|e| context(e.clone()))?;
                    let source = db.resolve(reference.guid, &reference.path).map_err(&context)?;
                    let stamp = Fingerprint::of(&source);
                    if let Some(old) = pack.0.get(&source.path) {
                        if *old != stamp {
                            return Err(context("texture changed during preflight".into()));
                        }
                        continue;
                    }
                    source.material_settings().map_err(&context)?;
                    source.decode().map_err(&context)?;
                    pack.0.insert(source.path, stamp);
                }
            }
        }
        for (map, path) in decals {
            if pack.0.contains_key(path) { continue; }
            let result = index.get_or_insert_with(|| Index::scan(root)).as_ref().map_err(Clone::clone)
                .and_then(|db| db.resolve(None, path))
                .and_then(|source| {
                    if !pack.0.contains_key(&source.path) {
                        source.material_settings()?;
                        source.decode()?;
                        let stamp = Fingerprint::of(&source);
                        pack.0.insert(source.path, stamp);
                    }
                    Ok(())
                });
            if let Err(error) = result {
                let label = match map {
                    MaterialMap::Normal => "normal",
                    MaterialMap::Orm => "orm",
                    _ => "albedo",
                };
                tracing::warn!("Decal {label} '{path}': {error}");
            }
        }
        Ok(pack)
    }

    pub(crate) fn stage(&self, root: &Path, stage: &Path) -> Result<BTreeMap<String, String>, String> {
        let mut hashes = BTreeMap::new();
        if self.0.is_empty() {
            return Ok(hashes);
        }
        // A new duplicate GUID or a moved file also invalidates the preflight.
        let db = Index::scan(root)?;
        for (path, expected) in &self.0 {
            let source = db.resolve(expected.guid, path)?;
            if source.path != *path || Fingerprint::of(&source) != *expected {
                return Err(format!("Mesh texture changed after preflight: {path}"));
            }
            let sidecar = format!("{path}.meta");
            if let Some(bytes) = source.meta.as_deref() {
                stage_file(stage, &sidecar, bytes, &mut hashes)?;
            } else if regular_source(stage, Path::new(&sidecar))?.is_some() {
                return Err(format!("Unexpected staged mesh texture sidecar: {sidecar}"));
            }
            stage_file(stage, path, &source.bytes, &mut hashes)?;
        }
        Ok(hashes)
    }
}

fn stage_file(stage: &Path, relative: &str, bytes: &[u8], hashes: &mut BTreeMap<String, String>) -> Result<(), String> {
    let hash = blake3::hash(bytes).to_hex().to_string();
    // A map can also be used by a Sprite. Never replace a different staged payload.
    if let Some(existing) = regular_source(stage, Path::new(relative))? {
        if hash_payload_file(&existing)? != hash {
            return Err(format!("Conflicting staged mesh texture: {relative}"));
        }
    } else {
        let path = stage.join(relative);
        let error = |e: std::io::Error| format!("{relative}: {e}");
        fs::create_dir_all(path.parent().expect("project-relative file")).map_err(error)?;
        fs::File::create_new(&path)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(error)?;
    }
    hashes.insert(relative.into(), hash);
    Ok(())
}

pub(crate) fn is_map(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let file = name.strip_suffix(".meta").unwrap_or(name);
    file.rsplit_once('.').is_some_and(|(_, suffix)| {
        ["png", "jpeg", "jpg", "webp"]
            .iter()
            .any(|ext| suffix.eq_ignore_ascii_case(ext))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::{AssetMeta, ImporterKind};

    #[test]
    fn decal_collects_and_stages_albedo_normal_and_orm_textures() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/phase2b2/mesh-texture-pkg");
        fs::create_dir_all(&base).unwrap();
        let work = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
        let root = work.path().join("source");
        fs::create_dir_all(root.join("assets")).unwrap();

        let albedo = "assets/decal_albedo.png";
        let normal = "assets/decal_normal.png";
        let orm = "assets/decal_orm.png";
        for (path, color, kind) in [
            (albedo, [200, 120, 80, 255], ImporterKind::TextureColor),
            (normal, [128, 128, 255, 255], ImporterKind::TextureNormal),
            (orm, [255, 180, 20, 255], ImporterKind::TextureColor),
        ] {
            image::RgbaImage::from_pixel(4, 4, image::Rgba(color)).save(root.join(path)).unwrap();
            AssetMeta::for_path(path, kind).write(&root.join(path)).unwrap();
        }

        let mut world = me_ecs::World::new();
        world.spawn((
            me_ecs::SceneRecordId(1),
            me_scene::SceneName("DecalAllChannels".into()),
            me_ecs::LocalTransform::default(),
            me_render::DecalProjector {
                albedo_path: albedo.into(),
                normal_path: normal.into(),
                orm_path: orm.into(),
                ..Default::default()
            },
        ));
        world.spawn((
            me_ecs::SceneRecordId(2),
            me_scene::SceneName("DecalMissingChannels".into()),
            me_ecs::LocalTransform::default(),
            me_render::DecalProjector {
                albedo_path: "assets/missing_albedo.png".into(),
                normal_path: "assets/missing_normal.png".into(),
                orm_path: "assets/missing_orm.png".into(),
                ..Default::default()
            },
        ));
        let scene = me_scene::capture_scene_document(&mut world, "Decals");

        let pack = MeshTexturePack::collect(&root, [(Path::new("assets/Main.mscene.ron"), &scene)]).unwrap();
        let stage = work.path().join("stage");
        let hashes = pack.stage(&root, &stage).unwrap();

        let mut expected = vec![
            albedo.to_owned(),
            format!("{albedo}.meta"),
            normal.to_owned(),
            format!("{normal}.meta"),
            orm.to_owned(),
            format!("{orm}.meta"),
        ];
        expected.sort();
        let actual: Vec<_> = hashes.keys().cloned().collect();
        assert_eq!(actual, expected);
        for rel in expected {
            assert_eq!(fs::read(stage.join(&rel)).unwrap(), fs::read(root.join(&rel)).unwrap());
        }
    }
}
