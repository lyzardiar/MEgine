use me_asset::{AssetMeta, ImporterKind, SpriteAtlas};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub(super) enum SourceItem {
    Texture { path: PathBuf, relative: String, is_normal: bool },
    Sprite { path: PathBuf, relative: String },
    Mesh { path: PathBuf },
    Atlas { path: PathBuf, relative: String },
    Audio { path: PathBuf, relative: String },
}

impl SourceItem {
    pub(super) fn path(&self) -> &Path {
        match self { Self::Texture { path, .. } | Self::Sprite { path, .. } | Self::Mesh { path } | Self::Atlas { path, .. } | Self::Audio { path, .. } => path }
    }
}

pub(super) fn collect_sources(project: &Path, dir: &Path, strict: bool, audio_mount: &Path, out: &mut Vec<SourceItem>) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if strict => return Err(err),
        Err(_) => return Ok(()),
    };
    for entry in entries {
        let entry = match entry { Ok(entry) => entry, Err(err) if strict => return Err(err), Err(_) => continue };
        if dir == project && !me_project::asset_entry_visible(&entry) { continue; }
        let p = entry.path();
        let metadata = match std::fs::symlink_metadata(&p) {
            Ok(meta) => meta, Err(err) if strict => return Err(err), Err(_) => continue,
        };
        if is_link(&metadata) { continue; }
        if metadata.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" {
                continue;
            }
            collect_sources(project, &p, strict, audio_mount, out)?;
        } else if metadata.is_file() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match ext.as_str() {
                "png" | "jpg" | "jpeg" | "tga" | "webp" => {
                    let relative = p.strip_prefix(project).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    if AssetMeta::read(&p, &relative, ImporterKind::TextureColor).is_ok_and(|meta| meta.importer == ImporterKind::Sprite) {
                        out.push(SourceItem::Sprite { path: p, relative });
                        continue;
                    }
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let is_normal = stem.ends_with("_norm")
                        || stem.ends_with("_normal")
                        || stem.contains("normal");
                    out.push(SourceItem::Texture { path: p, relative, is_normal });
                }
                "wav" | "ogg" if is_audio_source(audio_mount, &p) => {
                    let relative = p.strip_prefix(project).expect("source is under project").to_string_lossy().replace('\\', "/");
                    out.push(SourceItem::Audio { path: p, relative });
                }
                "glb" | "gltf" => {
                    out.push(SourceItem::Mesh { path: p });
                }
                "ron" if SpriteAtlas::is_asset_path(&p) => {
                    let relative = p.strip_prefix(project).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    out.push(SourceItem::Atlas { path: p, relative });
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn is_audio_source(mount: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(mount) else { return false; };
    !relative.components().any(|part| {
        let name = part.as_os_str().to_string_lossy();
        name.eq_ignore_ascii_case("Library") || name == "tmp"
    })
}

pub(crate) fn is_link(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}
