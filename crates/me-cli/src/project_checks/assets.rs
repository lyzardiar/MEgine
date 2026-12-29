use me_asset::{AssetMeta, ImporterKind, is_script_asset, meta::ASSET_META_SCHEMA_VERSION};
use me_base::AssetGuid;
use me_project::{Project, asset_entry_visible};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

#[derive(Default)]
pub(super) struct Inventory {
    pub(super) sources: BTreeSet<PathBuf>,
    pub(super) scripts: BTreeSet<PathBuf>,
    pub(super) sidecars: usize,
    pub(super) guids: BTreeMap<AssetGuid, (PathBuf, ImporterKind)>,
    pub(super) missing: Vec<(PathBuf, ImporterKind)>,
}

impl Inventory {
    pub(super) fn scan(project: &Project, issues: &mut Vec<String>) -> Self {
        let mut inventory = Self { sources: files(&project.root, &project.assets, issues), ..Self::default() };
        let conventional = (project.assets != project.root).then(|| files(&project.root, &project.root.join("scripts"), issues)).unwrap_or_default();
        inventory.scripts.extend(inventory.sources.iter().chain(&conventional).filter(|path| is_script_asset(path)).cloned());
        for path in &inventory.sources {
            let Some(expected) = expected_importer(path) else { continue; };
            let sidecar = AssetMeta::sidecar_path(path);
            if !inventory.sources.contains(&sidecar) {
                // Cooked scene archives can be derived from the adjacent authoring scene.
                if crate::package_scenes::is_scene(path, ".mscene.bin") && inventory.sources.contains(&path.with_extension("ron")) { continue; }
                inventory.missing.push((path.clone(), expected));
            }
        }
        for path in inventory.sources.iter().chain(&conventional).filter(|path| path.extension().is_some_and(|ext| ext == "meta")) {
            let source = path.with_extension("");
            if !inventory.sources.contains(&source) && !conventional.contains(&source) {
                if !project.root.join(&source).is_dir() { issues.push(format!("{}: orphan asset sidecar", path.display())); }
                continue;
            }
            let expected = expected_importer(&source);
            let meta = match read_meta(&project.root, &source, path, expected.unwrap_or(ImporterKind::Raw)) {
                Ok(meta) => meta,
                Err(error) => { issues.push(format!("{}: {error}", path.display())); continue; }
            };
            if meta.guid.is_zero() || !(1..=ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version) {
                issues.push(format!("{}: invalid GUID or metadata schema {}", path.display(), meta.schema_version));
                continue;
            }
            if let Some(expected) = expected && !compatible_importer(expected, meta.importer) {
                issues.push(format!("{}: expected {expected:?} metadata, found {:?}", path.display(), meta.importer));
                continue;
            }
            if let Some((previous, _)) = inventory.guids.get(&meta.guid) {
                issues.push(format!("{}: duplicate asset GUID {} also used by {}", path.display(), meta.guid, previous.display()));
            } else {
                inventory.guids.insert(meta.guid, (source, meta.importer));
            }
            inventory.sidecars += 1;
        }
        inventory
    }
}

fn files(root: &Path, start: &Path, issues: &mut Vec<String>) -> BTreeSet<PathBuf> {
    let mut result = BTreeSet::new();
    match fs::symlink_metadata(start) {
        Ok(meta) if meta.is_dir() && !me_project::cache_paths::is_reparse_or_symlink(&meta) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return result,
        Err(error) => { issues.push(format!("{}: {error}", start.display())); return result; }
        _ => { issues.push(format!("{}: expected a regular directory", start.display())); return result; }
    }
    let mut directories = vec![start.to_owned()];
    while let Some(directory) = directories.pop() {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) => { issues.push(format!("{}: {error}", directory.display())); continue; }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => { issues.push(format!("{}: {error}", directory.display())); continue; }
            };
            if !asset_entry_visible(&entry) { continue; }
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => directories.push(path),
                Ok(kind) if kind.is_file() => { result.insert(path.strip_prefix(root).expect("project-local asset").to_owned()); }
                Ok(_) => {}
                Err(error) => issues.push(format!("{}: {error}", path.display())),
            }
        }
    }
    result
}

fn read_meta(root: &Path, source: &Path, sidecar: &Path, importer: ImporterKind) -> Result<AssetMeta, String> {
    let path = super::project_file(root, sidecar)?;
    if importer == ImporterKind::Font {
        return AssetMeta::read(&root.join(source), &crate::web_manifest::slash(source), importer).map_err(|error| error.to_string());
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    AssetMeta::parse_bytes(&bytes).or_else(|error| {
        let Ok(text) = std::str::from_utf8(&bytes) else { return Err(error); };
        // Accept the engine's GUID-only legacy sidecars without masking a malformed current sidecar.
        if text.contains("schema_version") || text.contains("importer") { return Err(error); }
        AssetMeta::read(&root.join(source), &crate::web_manifest::slash(source), importer)
    }).map_err(|error| error.to_string())
}

pub(crate) fn expected_importer(path: &Path) -> Option<ImporterKind> {
    use ImporterKind::*;
    if is_script_asset(path) { return Some(Script); }
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    [
        (&[".mscene.ron", ".mscene.bin", ".mscene"][..], Scene),
        (&[".prefab.ron"], Prefab),
        (&[".spriteatlas.ron"], SpriteAtlas),
        (&[".spriterig.ron"], SpriteRig2D),
        (&[".spriteskeleton.ron"], SpriteSkeleton2D),
        (&[".spriteparts.ron"], SpriteParts2D),
        (&[".anim2d.ron"], Animation2DClip),
        (&[".controller.ron"], AnimatorController),
        (&[".tile.ron"], Tile),
        (&[".ruletile.ron"], RuleTile),
        (&[".ruletilevariant.ron"], RuleTileVariant),
        (&[".loctable.ron"], StringTable),
        (&[".navmesh.bin"], NavMesh3D),
        (&[".pmat2d.ron"], PhysicsMaterial2D),
        (&[".rendertexture.ron"], RenderTexture),
        (&[".glb", ".gltf"], GltfMesh),
        (&[".wav", ".ogg", ".mp3", ".flac"], Audio),
        (&[".ttf", ".otf", ".ttc", ".otc"], Font),
        (&[".png", ".jpg", ".jpeg", ".webp", ".tga", ".hdr"], TextureColor),
    ].into_iter().find_map(|(suffixes, importer)| suffixes.iter().any(|suffix| name.ends_with(suffix)).then_some(importer))
}

pub(crate) fn compatible_importer(expected: ImporterKind, actual: ImporterKind) -> bool {
    expected == actual || expected == ImporterKind::TextureColor && matches!(actual, ImporterKind::TextureNormal | ImporterKind::Sprite)
}
