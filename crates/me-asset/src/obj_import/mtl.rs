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

/// Extended PBR metadata extracted from an `.mtl` material entry.
#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub(super) struct MtlPbrRecord {
    pub def: MtlDef,
    pub normal_map: Option<String>,
    pub bump_scale: Option<f32>,
    pub emissive_map: Option<String>,
    pub roughness_map: Option<String>,
    pub metallic_map: Option<String>,
    pub ao_map: Option<String>,
    pub ior: Option<f32>,
    pub explicit_roughness: bool,
    pub explicit_metallic: bool,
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
    parse_mtl_pbr(text, base_dir, load_textures)
        .into_iter()
        .map(|(k, rec)| (k, rec.def))
        .collect()
}

pub(super) fn parse_mtl_pbr(
    text: &str,
    base_dir: Option<&Path>,
    load_textures: bool,
) -> HashMap<String, MtlPbrRecord> {
    let mut out = HashMap::new();
    let mut current: Option<MtlPbrRecord> = None;
    let flush = |cur: &mut Option<MtlPbrRecord>, map: &mut HashMap<String, MtlPbrRecord>| {
        if let Some(rec) = cur.take() {
            map.insert(rec.def.material.name.clone(), rec);
        }
    };
    for raw_line in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(cmd) = parts.next() else { continue };
        let rest = line[cmd.len()..].trim();
        if cmd == "newmtl" {
            flush(&mut current, &mut out);
            if !rest.is_empty() {
                let mut rec = MtlPbrRecord::default();
                rec.def.material.name = rest.to_owned();
                current = Some(rec);
            }
            continue;
        }
        let Some(rec) = current.as_mut() else { continue };
        let def = &mut rec.def;
        match cmd {
            "Kd" => {
                if let (Some(r), Some(g), Some(b)) =
                    (parse_f32(&mut parts), parse_f32(&mut parts), parse_f32(&mut parts))
                {
                    def.material.base_color[0] = r.clamp(0.0, 1.0);
                    def.material.base_color[1] = g.clamp(0.0, 1.0);
                    def.material.base_color[2] = b.clamp(0.0, 1.0);
                }
            }
            "Ke" => {
                if let (Some(r), Some(g), Some(b)) =
                    (parse_f32(&mut parts), parse_f32(&mut parts), parse_f32(&mut parts))
                {
                    def.material.emissive = [r.max(0.0), g.max(0.0), b.max(0.0)];
                }
            }
            "Ks" => {
                if !rec.explicit_metallic
                    && let (Some(r), Some(g), Some(b)) =
                        (parse_f32(&mut parts), parse_f32(&mut parts), parse_f32(&mut parts))
                {
                    let spec = ((r + g + b) / 3.0).clamp(0.0, 1.0);
                    if spec > 0.5 && def.material.roughness < 0.35 {
                        def.material.metallic = ((spec - 0.5) * 2.0).clamp(0.0, 1.0);
                    }
                }
            }
            "Ns" => {
                if !rec.explicit_roughness
                    && let Some(ns) = parse_f32(&mut parts)
                {
                    def.material.roughness = (2.0 / (ns.max(0.0) + 2.0)).sqrt().clamp(0.04, 1.0);
                }
            }
            "Pr" => {
                if let Some(pr) = parse_f32(&mut parts) {
                    def.material.roughness = pr.clamp(0.04, 1.0);
                    rec.explicit_roughness = true;
                }
            }
            "Pm" => {
                if let Some(pm) = parse_f32(&mut parts) {
                    def.material.metallic = pm.clamp(0.0, 1.0);
                    rec.explicit_metallic = true;
                }
            }
            "Ni" => {
                if let Some(ni) = parse_f32(&mut parts)
                    && ni > 0.0
                {
                    rec.ior = Some(ni);
                    def.material.notes.push(format!("Ni (IOR)={ni:.3}"));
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
                let (_, rel) = parse_mtl_texture_directive(rest);
                if !rel.is_empty() {
                    def.texture_rel = Some(rel.clone());
                    if load_textures
                        && let Some(dir) = base_dir
                        && let Some(tex_path) = resolve_contained(dir, &rel)
                        && let Ok(bytes) = read_bounded(&tex_path, MAX_TEXTURE_BYTES)
                    {
                        match ModelAlbedo::from_encoded(bytes) {
                            Ok(albedo) => def.material.albedo = Some(albedo),
                            Err(err) => def.material.notes.push(format!("map_Kd unavailable: {err}")),
                        }
                    }
                }
            }
            "map_Bump" | "bump" | "norm" => {
                let (bm, rel) = parse_mtl_texture_directive(rest);
                if !rel.is_empty() {
                    rec.normal_map = Some(rel.clone());
                    if let Some(scale) = bm {
                        rec.bump_scale = Some(scale);
                        def.material.notes.push(format!("{cmd}: {rel} (bm={scale:.3})"));
                    } else {
                        def.material.notes.push(format!("{cmd}: {rel}"));
                    }
                    note_if_escaped(base_dir, &rel, cmd, &mut def.material.notes);
                }
            }
            "map_Ke" => {
                let (_, rel) = parse_mtl_texture_directive(rest);
                if !rel.is_empty() {
                    rec.emissive_map = Some(rel.clone());
                    def.material.notes.push(format!("map_Ke: {rel}"));
                    note_if_escaped(base_dir, &rel, "map_Ke", &mut def.material.notes);
                }
            }
            "map_Pr" => {
                let (_, rel) = parse_mtl_texture_directive(rest);
                if !rel.is_empty() {
                    rec.roughness_map = Some(rel.clone());
                    def.material.notes.push(format!("map_Pr: {rel}"));
                    note_if_escaped(base_dir, &rel, "map_Pr", &mut def.material.notes);
                }
            }
            "map_Pm" => {
                let (_, rel) = parse_mtl_texture_directive(rest);
                if !rel.is_empty() {
                    rec.metallic_map = Some(rel.clone());
                    def.material.notes.push(format!("map_Pm: {rel}"));
                    note_if_escaped(base_dir, &rel, "map_Pm", &mut def.material.notes);
                }
            }
            "map_Ka" => {
                let (_, rel) = parse_mtl_texture_directive(rest);
                if !rel.is_empty() {
                    rec.ao_map = Some(rel.clone());
                    def.material.notes.push(format!("map_Ka (AO): {rel}"));
                    note_if_escaped(base_dir, &rel, "map_Ka", &mut def.material.notes);
                }
            }
            _ => {}
        }
    }
    flush(&mut current, &mut out);
    out
}

fn note_if_escaped(base_dir: Option<&Path>, rel: &str, cmd: &str, notes: &mut Vec<String>) {
    if let Some(dir) = base_dir
        && resolve_contained(dir, rel).is_none()
    {
        notes.push(format!("{cmd} path rejected or missing: {rel}"));
    }
}

/// Parse optional leading MTL texture flags (such as `-bm 1.5`, `-s 1 1 1`) and return
/// `(bump_scale, texture_path)`. Plain filenames with spaces are preserved verbatim.
fn parse_mtl_texture_directive(rest: &str) -> (Option<f32>, String) {
    let mut bump_scale = None;
    let mut cursor = rest.trim();
    while cursor.starts_with('-') {
        let Some((flag, after_flag)) = split_first_token(cursor) else { break };
        cursor = after_flag.trim_start();
        match flag {
            "-bm" | "-boost" | "-texres" => {
                if let Some((val, tail)) = split_first_token(cursor) {
                    if flag == "-bm"
                        && let Ok(v) = val.parse::<f32>()
                        && v.is_finite()
                    {
                        bump_scale = Some(v);
                    }
                    cursor = tail.trim_start();
                }
            }
            "-blendu" | "-blendv" | "-cc" | "-clamp" | "-imfchan" | "-type" => {
                if let Some((_, tail)) = split_first_token(cursor) {
                    cursor = tail.trim_start();
                }
            }
            "-mm" => {
                cursor = skip_numeric_args(cursor, 2);
            }
            "-o" | "-s" | "-t" => {
                cursor = skip_numeric_args(cursor, 3);
            }
            _ => break,
        }
    }
    (bump_scale, cursor.trim().to_owned())
}

fn split_first_token(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    if s.is_empty() {
        return None;
    }
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    Some((&s[..end], &s[end..]))
}

fn skip_numeric_args(mut s: &str, max_count: usize) -> &str {
    for _ in 0..max_count {
        let Some((tok, tail)) = split_first_token(s) else { break };
        if tok.parse::<f32>().is_ok() {
            s = tail.trim_start();
        } else {
            break;
        }
    }
    s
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pbr_mtl_directives_and_bump_scale() {
        let mtl = "\
newmtl BrushedMetal
Kd 0.8 0.8 0.85
Pr 0.22
Pm 0.95
Ns 10.0
Ks 0.1 0.1 0.1
Ni 1.52
map_Kd metal albedo.png
map_Bump -bm 1.75 -s 2 2 1 metal_nrm.png
map_Ke metal_emissive.png
map_Pr metal_rough.png
map_Pm metal_metal.png
map_Ka metal_ao.png
";
        let records = parse_mtl_pbr(mtl, None, false);
        let rec = records.get("BrushedMetal").unwrap();
        assert_eq!(rec.def.texture_rel.as_deref(), Some("metal albedo.png"));
        assert!((rec.def.material.roughness - 0.22).abs() < 1e-5);
        assert!((rec.def.material.metallic - 0.95).abs() < 1e-5);
        assert!(rec.explicit_roughness);
        assert!(rec.explicit_metallic);
        assert_eq!(rec.ior, Some(1.52));
        assert_eq!(rec.normal_map.as_deref(), Some("metal_nrm.png"));
        assert_eq!(rec.bump_scale, Some(1.75));
        assert_eq!(rec.emissive_map.as_deref(), Some("metal_emissive.png"));
        assert_eq!(rec.roughness_map.as_deref(), Some("metal_rough.png"));
        assert_eq!(rec.metallic_map.as_deref(), Some("metal_metal.png"));
        assert_eq!(rec.ao_map.as_deref(), Some("metal_ao.png"));
        assert!(rec.def.material.notes.iter().any(|n| n.contains("bm=1.750")));
        assert!(rec.def.material.notes.iter().any(|n| n.contains("Ni (IOR)=1.520")));
    }

    #[test]
    fn supports_bump_and_norm_aliases() {
        let mtl = "\
newmtl Stone
bump -bm 0.5 stone_bump.png

newmtl Brick
norm brick_normal.png
";
        let records = parse_mtl_pbr(mtl, None, false);
        assert_eq!(records["Stone"].normal_map.as_deref(), Some("stone_bump.png"));
        assert_eq!(records["Stone"].bump_scale, Some(0.5));
        assert_eq!(records["Brick"].normal_map.as_deref(), Some("brick_normal.png"));
        assert_eq!(records["Brick"].bump_scale, None);
    }
}
