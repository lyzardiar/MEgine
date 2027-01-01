//! Sibling `.mtl` parsing and strict path-containment helpers for `obj_import`.

use crate::gltf_skin::{ModelAlbedo, ModelMaterial};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub(super) const MAX_MTL_BYTES: u64 = 4 << 20;
const MAX_TEXTURE_BYTES: u64 = 8 << 20;

#[derive(Clone, Debug)]
pub(super) struct MtlDef {
    pub material: ModelMaterial,
    pub texture_rel: Option<String>,
}

impl Default for MtlDef {
    fn default() -> Self {
        Self {
            material: ModelMaterial {
                name: "Default OBJ material".into(),
                metallic: 0.0,
                roughness: 0.8,
                ..ModelMaterial::default()
            },
            texture_rel: None,
        }
    }
}

pub(super) fn load_mtl_map(
    mtl_libs: &[String],
    base_dir: Option<&Path>,
    load_textures: bool,
) -> HashMap<String, MtlDef> {
    let mut map = HashMap::new();
    let Some(base_dir) = base_dir else { return map };
    for rel in mtl_libs {
        let Some(mtl_path) = resolve_contained(base_dir, rel) else { continue };
        let Ok(bytes) = read_bounded(&mtl_path, MAX_MTL_BYTES) else { continue };
        let Ok(text) = std::str::from_utf8(&bytes) else { continue };
        for (name, def) in parse_mtl(text, Some(base_dir), load_textures) {
            map.insert(name, def);
        }
    }
    map
}

pub(super) fn parse_mtl(
    text: &str,
    base_dir: Option<&Path>,
    load_textures: bool,
) -> HashMap<String, MtlDef> {
    let mut out = HashMap::new();
    let mut current: Option<MtlDef> = None;
    let flush = |cur: &mut Option<MtlDef>, map: &mut HashMap<String, MtlDef>| {
        if let Some(def) = cur.take() {
            map.insert(def.material.name.clone(), def);
        }
    };
    for raw_line in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(cmd) = parts.next() else { continue };
        if cmd == "newmtl" {
            flush(&mut current, &mut out);
            let name = line["newmtl".len()..].trim();
            if !name.is_empty() {
                let mut def = MtlDef::default();
                def.material.name = name.to_owned();
                current = Some(def);
            }
            continue;
        }
        let Some(def) = current.as_mut() else { continue };
        match cmd {
            "Kd" => {
                if let (Some(r), Some(g), Some(b)) = (parse_f32(&mut parts), parse_f32(&mut parts), parse_f32(&mut parts)) {
                    def.material.base_color[0] = r.clamp(0.0, 1.0);
                    def.material.base_color[1] = g.clamp(0.0, 1.0);
                    def.material.base_color[2] = b.clamp(0.0, 1.0);
                }
            }
            "Ke" => {
                if let (Some(r), Some(g), Some(b)) = (parse_f32(&mut parts), parse_f32(&mut parts), parse_f32(&mut parts)) {
                    def.material.emissive = [r.max(0.0), g.max(0.0), b.max(0.0)];
                }
            }
            "Ks" => {
                if let (Some(r), Some(g), Some(b)) = (parse_f32(&mut parts), parse_f32(&mut parts), parse_f32(&mut parts)) {
                    let spec = ((r + g + b) / 3.0).clamp(0.0, 1.0);
                    if spec > 0.5 && def.material.roughness < 0.35 {
                        def.material.metallic = ((spec - 0.5) * 2.0).clamp(0.0, 1.0);
                    }
                }
            }
            "Ns" => {
                if let Some(ns) = parse_f32(&mut parts) {
                    def.material.roughness = (2.0 / (ns.max(0.0) + 2.0)).sqrt().clamp(0.04, 1.0);
                }
            }
            "d" => {
                if let Some(a) = parse_f32(&mut parts) {
                    let a = a.clamp(0.0, 1.0);
                    def.material.base_color[3] = a;
                    def.material.blend = a < 0.999;
                }
            }
            "Tr" => {
                if let Some(tr) = parse_f32(&mut parts) {
                    let a = (1.0 - tr).clamp(0.0, 1.0);
                    def.material.base_color[3] = a;
                    def.material.blend = a < 0.999;
                }
            }
            "map_Kd" => {
                let rel = line["map_Kd".len()..].trim();
                if !rel.is_empty() {
                    def.texture_rel = Some(rel.to_owned());
                    if load_textures
                        && let Some(dir) = base_dir
                        && let Some(tex_path) = resolve_contained(dir, rel)
                        && let Ok(bytes) = read_bounded(&tex_path, MAX_TEXTURE_BYTES)
                    {
                        match ModelAlbedo::from_encoded(bytes) {
                            Ok(albedo) => def.material.albedo = Some(albedo),
                            Err(err) => def.material.notes.push(format!("map_Kd unavailable: {err}")),
                        }
                    }
                }
            }
            _ => {}
        }
    }
    flush(&mut current, &mut out);
    out
}

/// Strict path-containment check rejecting `..`, absolute paths, drive letters, and symlink escapes.
pub(crate) fn resolve_contained(base_dir: &Path, raw: &str) -> Option<PathBuf> {
    let raw = raw.trim().trim_matches('"');
    if raw.is_empty() || raw.contains([':', '?', '#']) || raw.starts_with(['/', '\\']) {
        return None;
    }
    let normalized = raw.replace('\\', "/");
    let rel = Path::new(&normalized);
    if rel.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return None;
    }
    let canon_base = base_dir.canonicalize().ok()?;
    let canon_target = canon_base.join(rel).canonicalize().ok()?;
    (canon_target.starts_with(&canon_base) && canon_target.is_file()).then_some(canon_target)
}

pub(crate) fn read_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, std::io::Error> {
    let meta = std::fs::symlink_metadata(path)?;
    if crate::file::is_link(&meta) || !meta.is_file() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "refusing non-regular file or symlink"));
    }
    if meta.len() > max_bytes {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "file exceeds size bound"));
    }
    let mut file = std::fs::File::open(path)?;
    let mut buf = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    (&mut file).take(max_bytes.saturating_add(1)).read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "file exceeds size bound"));
    }
    Ok(buf)
}

pub(super) fn parse_f32<'a>(parts: &mut impl Iterator<Item = &'a str>) -> Option<f32> {
    parts.next()?.parse::<f32>().ok().filter(|v| v.is_finite())
}
