//! Bounded worker-side material sphere previews.

use super::document_previews::{Assets, SurfaceMaps};
use glam::{Vec2, Vec3};
use me_scene::{MeshTextureRef, MeshTextureRefs};
use image::{Rgba, RgbaImage};
use me_asset::{AlphaMode, ShadingModel};
use crate::asset_db::typed_material;
use std::{fs, io::Read, path::Path, rc::Rc};

#[cfg(test)]
mod pack_tests;

const MAX_BYTES: u64 = 64 * 1024;
const MAX_EDGE: u32 = super::thumbnails::DETAIL_EDGE;

enum Format {
    Json,
    EditorRon,
    AssetRon,
}

fn format(path: &Path) -> Option<Format> {
    let ext = path.extension()?;
    if ext.eq_ignore_ascii_case("mmat") {
        return Some(Format::Json);
    }
    if ext.eq_ignore_ascii_case("ron") {
        let inner = Path::new(path.file_stem()?).extension()?;
        if inner.eq_ignore_ascii_case("mat") {
            return Some(Format::EditorRon);
        }
        if typed_material::is_asset(path) {
            return Some(Format::AssetRon);
        }
    }
    None
}

pub(crate) fn supports(path: &Path) -> bool {
    format(path).is_some()
}

pub(super) fn decode(path: &Path, max_edge: u32) -> Option<RgbaImage> {
    if max_edge == 0 { return None; }
    let surface = read_surface(path)?;
    if surface.mapping.is_some() { return None; }
    Some(sphere(&surface, max_edge.min(MAX_EDGE)))
}

pub(super) fn decode_mapped_cached(
    project: Option<&Path>,
    assets: &mut Assets<'_>,
    path: &Path,
    edge: u32,
    cancelled: &impl Fn() -> bool,
) -> Option<RgbaImage> {
    if edge == 0 || cancelled() { return None; }
    let edge = edge.min(MAX_EDGE);
    let file = assets.document(path)?;
    let (surface, raw_bytes) = read_surface_bytes(&file)?;
    let resolved_deps = if project.is_some() {
        resolve_cache_deps(assets, &file, &surface, cancelled)
    } else {
        None
    };
    if cancelled() { return None; }
    let cache_digest = match (project, resolved_deps.as_deref()) {
        (Some(_), Some(paths)) => Some(material_cache_digest(&raw_bytes, paths)),
        _ => None,
    };
    if let (Some(root), Some(digest)) = (project, cache_digest)
        && let Some(cached) = super::thumbnails::cache::disk::read_synthetic(root, "material-sphere-v1", digest, edge)
    {
        return Some(cached);
    }
    let maps = match &surface.mapping {
        Some(m) => Some(match &m.source {
            Source::Snapshot(refs) => SphereMaps {
                surface: assets.surface_maps(refs, m.tiling, m.offset, m.normal_scale, cancelled)?,
                orm: None,
                emissive: None,
            },
            Source::Pack { base, normal, orm, emissive } => {
                let mut load = |raw: &str| {
                    if cancelled() { return None; }
                    if raw.is_empty() { return Some(None); }
                    Some(Some(assets.pack_map(&file, raw)?))
                };
                SphereMaps {
                    surface: SurfaceMaps::pack(load(base)?, load(normal)?, m.normal_scale),
                    orm: load(orm)?,
                    emissive: load(emissive)?,
                }
            }
        }),
        None => None,
    };
    let rendered = render_sphere(&surface, edge, maps.as_ref(), cancelled)?;
    if let (Some(root), Some(digest)) = (project, cache_digest) && !cancelled() {
        let _ = super::thumbnails::cache::disk::write_synthetic(root, "material-sphere-v1", digest, edge, &rendered);
    }
    Some(rendered)
}

fn resolve_cache_deps(
    assets: &mut Assets<'_>,
    file: &Path,
    surface: &Surface,
    cancelled: &impl Fn() -> bool,
) -> Option<Vec<std::path::PathBuf>> {
    let mut resolved = Vec::new();
    if let Some(mapping) = &surface.mapping {
        match &mapping.source {
            Source::Snapshot(refs) => {
                for r in [&refs.base, &refs.normal, &refs.orm, &refs.emission].into_iter().flatten() {
                    if cancelled() { return None; }
                    resolved.push(assets.watch_map(r)?);
                }
            }
            Source::Pack { base, normal, orm, emissive } => {
                for raw in [base, normal, orm, emissive] {
                    if cancelled() { return None; }
                    if raw.is_empty() { continue; }
                    resolved.push(assets.watch_pack_map(file, raw)?);
                }
            }
        }
    }
    Some(resolved)
}

fn hash_stamp(hash: &mut blake3::Hasher, path: &Path) {
    hash.update(path.to_string_lossy().as_bytes());
    hash.update(&[0]);
    if let Some(stamp) = super::preview_stamp::FileStamp::observe(path) {
        hash.update(&[1]);
        hash.update(format!("{stamp:?}").as_bytes());
    } else {
        hash.update(&[2]);
    }
    hash.update(&[0]);
}

fn material_cache_digest(raw_bytes: &[u8], resolved_deps: &[std::path::PathBuf]) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(b"mat-sphere-cache-v1\0");
    hash.update(raw_bytes);
    hash.update(&[0]);
    for target in resolved_deps {
        hash_stamp(&mut hash, target);
        hash_stamp(&mut hash, &me_asset::AssetMeta::sidecar_path(target));
    }
    *hash.finalize().as_bytes()
}

fn read_surface(path: &Path) -> Option<Surface> {
    read_surface_bytes(path).map(|(surface, _)| surface)
}

fn read_surface_bytes(path: &Path) -> Option<(Surface, Vec<u8>)> {
    let format = format(path)?;
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let mut raw = Vec::with_capacity(meta.len() as usize);
    fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.len() as u64 > MAX_BYTES {
        return None;
    }
    let text = std::str::from_utf8(&raw).ok()?;
    let surface = parse(format, text.trim_start_matches('\u{feff}'))?;
    Some((surface, raw))
}

// Shared numeric factors in the editor's .mat.ron and the sample packs' .mmat.
// Require the three core fields so an unrelated document cannot produce a default sphere.
#[derive(serde::Deserialize)]
struct Factors {
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    #[serde(default)]
    emissive: [f32; 3],
    #[serde(default)]
    emissive_strength: Option<f32>,
    #[serde(default)]
    shading_model: u32,
    #[serde(default)]
    shader: String,
    #[serde(default)]
    base_color_texture: String,
    #[serde(default)]
    normal_texture: String,
    #[serde(default)]
    metallic_roughness_texture: String,
    #[serde(default)]
    emissive_texture: String,
    #[serde(default)]
    surface: String,
    #[serde(default)]
    alpha_cutoff: Option<f32>,
}

enum Model {
    Pbr,
    Toon,
    Unlit,
    Standard,
}

fn unit_tiling() -> [f32; 2] { [1.0; 2] }
fn unit_scale() -> f32 { 1.0 }
#[derive(serde::Deserialize)]
struct SnapshotRenderState {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    details: Option<SnapshotDetails>,
    #[serde(default = "unit_tiling")]
    uv_tiling: [f32; 2],
    #[serde(default)]
    uv_offset: [f32; 2],
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotDetails {
    transparent: bool,
    alpha_cutoff: f32,
    #[serde(default)]
    albedo: Option<MeshTextureRef>,
    #[serde(default)]
    normal: Option<MeshTextureRef>,
    #[serde(default = "unit_scale")]
    normal_scale: f32,
    #[serde(default, rename = "double_sided")]
    _double_sided: bool,
}

enum Source {
    Snapshot(MeshTextureRefs),
    Pack { base: String, normal: String, orm: String, emissive: String },
}

struct SphereMaps {
    surface: SurfaceMaps,
    orm: Option<Rc<RgbaImage>>,
    emissive: Option<Rc<RgbaImage>>,
}

struct Mapping {
    source: Source,
    tiling: [f32; 2],
    offset: [f32; 2],
    normal_scale: f32,
    alpha: f32,
    cutoff: f32,
    transparent: bool,
}

struct Surface {
    mapping: Option<Mapping>,
    model: Model,
    base: Vec3,
    metal: f32,
    rough: f32,
    emission: Vec3,
    opacity: f32,
    native_blend: bool,
}

fn parse_pack(text: &str) -> Option<(Factors, Option<Mapping>)> {
    #[derive(serde::Deserialize)]
    struct Pack {
        version: Option<u32>,
        #[serde(default = "unit_scale")]
        normal_scale: f32,
        #[serde(flatten)]
        factors: Factors,
        #[serde(flatten)]
        extra: std::collections::HashMap<String, serde::de::IgnoredAny>,
    }
    let Pack { version, normal_scale, mut factors, extra } = serde_json::from_str(text).ok()?;
    // Only the v10 package slots have defined path and channel semantics.
    // Other known authoring fields are ignored by V1MaterialFile as well.
    if version.is_some_and(|v| v != 10)
        || extra.keys().any(|key| !matches!(key.as_str(),
            "name" | "double_sided" | "clearcoat" | "clearcoat_roughness" | "anisotropy"
            | "toon_steps" | "toon_smoothness" | "toon_specular_size" | "toon_shadow_tint" | "toon_rim_color"))
    { return None; }
    if !has_maps(&factors) { return Some((factors, None)); }
    if !normal_scale.is_finite() || normal_scale < 0.0
        || !factors.base_color.iter().copied().chain([factors.metallic, factors.roughness])
            .all(|v| (0.0..=1.0).contains(&v))
        || factors.alpha_cutoff.is_some_and(|v| !(0.0..=1.0).contains(&v))
        || factors.emissive.iter().any(|&v| v < 0.0)
        || factors.emissive_strength.is_some_and(|v| v < 0.0)
    { return None; }
    let mode = factors.surface.to_ascii_lowercase();
    let mask = matches!(mode.as_str(), "mask" | "cutout" | "alpha_test");
    let alpha = factors.base_color[3];
    let cutoff = if mask { factors.alpha_cutoff.unwrap_or(0.5).clamp(0.05, 0.95) } else { 0.0 };
    if mask { factors.alpha_cutoff = Some(cutoff); }
    let mapping = Mapping {
        source: Source::Pack {
            base: std::mem::take(&mut factors.base_color_texture),
            normal: std::mem::take(&mut factors.normal_texture),
            orm: std::mem::take(&mut factors.metallic_roughness_texture),
            emissive: std::mem::take(&mut factors.emissive_texture),
        },
        tiling: unit_tiling(), offset: [0.0; 2], normal_scale, alpha, cutoff,
        transparent: !mask && (matches!(mode.as_str(), "blend" | "transparent") || alpha < 0.96),
    };
    Some((factors, Some(mapping)))
}

fn parse(format: Format, text: &str) -> Option<Surface> {
    let ron = ron::Options::default().with_recursion_limit(16);
    let mut mapping = None;
    let data: Factors = match format {
        Format::Json => {
            let (factors, maps) = parse_pack(text)?;
            mapping = maps;
            factors
        }
        Format::EditorRon => {
            let mut factors: Factors = ron.from_str(text).ok()?;
            let snapshot: SnapshotRenderState = ron.from_str(text).ok()?;
            match (snapshot.schema_version, snapshot.details) {
                (0, None) => {}
                (1, Some(details)) => {
                    if !snapshot.uv_tiling.iter().chain(&snapshot.uv_offset).all(|value| value.is_finite())
                        || !details.normal_scale.is_finite() || details.normal_scale < 0.0
                        || !(0.0..=1.0).contains(&factors.base_color[3])
                        || !(0.0..=1.0).contains(&details.alpha_cutoff)
                        || (details.alpha_cutoff > 0.001 && factors.base_color[3] < details.alpha_cutoff)
                    {
                        return None;
                    }
                    let refs = MeshTextureRefs { base: details.albedo, normal: details.normal, ..Default::default() };
                    if [&refs.base, &refs.normal].into_iter().flatten().any(|source| source.path.is_empty()) { return None; }
                    if !refs.is_empty() {
                        mapping = Some(Mapping {
                            source: Source::Snapshot(refs), tiling: snapshot.uv_tiling, offset: snapshot.uv_offset, normal_scale: details.normal_scale,
                            alpha: factors.base_color[3], cutoff: details.alpha_cutoff, transparent: details.transparent,
                        });
                    }
                    if details.transparent {
                        factors.surface = "blend".into();
                    } else {
                        factors.base_color[3] = 1.0;
                    }
                }
                _ => return None,
            }
            factors
        }
        Format::AssetRon => {
            let m = typed_material::parse(text).ok()?;
            if m.surface_shader.is_some()
                || m.base_color_texture.is_some()
                || m.normal_texture.is_some()
                || m.metallic_roughness_texture.is_some()
                || m.emissive_texture.is_some()
            {
                return None;
            }
            Factors {
                base_color: m.base_color,
                metallic: m.metallic,
                roughness: m.roughness,
                emissive: m.emissive,
                emissive_strength: Some(m.emissive_strength),
                shading_model: m.shading_model.id(),
                shader: String::new(),
                base_color_texture: String::new(),
                normal_texture: String::new(),
                metallic_roughness_texture: String::new(),
                emissive_texture: String::new(),
                surface: match m.alpha_mode {
                    AlphaMode::Opaque => "opaque",
                    AlphaMode::Mask => "mask",
                    AlphaMode::Blend => "blend",
                }
                .into(),
                alpha_cutoff: Some(m.alpha_cutoff),
            }
        }
    };
    if has_maps(&data) { return None; }
    let model_id = match (data.shader.as_str(), data.shading_model) {
        ("", id) => id,
        (shader, 0) => ShadingModel::id_from_legacy_shader(shader)?,
        _ => return None,
    };
    let model = match model_id {
        0 | 4 => Model::Pbr,
        1 => Model::Toon,
        2 => Model::Unlit,
        3 => Model::Standard,
        _ => return None,
    };
    let [r, g, b, alpha] = data.base_color;
    let base = Vec3::new(r, g, b);
    let emission = Vec3::from_array(data.emissive) * data.emissive_strength.unwrap_or(1.0);
    let cutoff = data.alpha_cutoff.unwrap_or(0.5);
    if !base.is_finite()
        || !emission.is_finite()
        || !alpha.is_finite()
        || !cutoff.is_finite()
        || !data.metallic.is_finite()
        || !data.roughness.is_finite()
    {
        return None;
    }
    let native_blend = matches!(format, Format::AssetRon) && data.surface == "blend" && !matches!(model, Model::Unlit);
    let opacity = match data.surface.to_ascii_lowercase().as_str() {
        "cutout" | "mask" | "alpha_test" if alpha < cutoff => return None,
        "cutout" | "mask" | "alpha_test" => 1.0,
        "transparent" | "blend" => alpha,
        "" | "opaque" if !matches!(format, Format::AssetRon) && alpha < 0.96 => alpha,
        "" | "opaque" => 1.0,
        _ => return None,
    };
    (native_blend || opacity > 0.0).then_some(Surface {
        mapping,
        model,
        base: base.clamp(Vec3::ZERO, Vec3::ONE),
        metal: data.metallic.clamp(0.0, 1.0),
        rough: data.roughness.clamp(0.045, 1.0),
        emission: emission.clamp(Vec3::ZERO, Vec3::splat(65504.0)),
        opacity: opacity.min(1.0),
        native_blend,
    })
}

fn has_maps(data: &Factors) -> bool {
    [&data.base_color_texture, &data.normal_texture, &data.metallic_roughness_texture, &data.emissive_texture]
        .iter().any(|path| !path.is_empty())
}

fn smooth(low: f32, high: f32, value: f32) -> f32 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// A two-panel studio reflected in the sphere. Blur the light boundaries and horizon
// analytically with roughness instead of loading an environment or tracing samples.
fn studio(r: Vec3, rough: f32) -> Vec3 {
    let blur = 0.04 + rough * rough;
    let sky = smooth(-blur, blur, r.y);
    let room = 0.08 + r.y.abs() * 0.32 + sky * 0.35;
    let key = smooth(
        -blur,
        blur,
        (0.33 - (r.x + 0.48).abs()).min(0.2 - (r.y - 0.64).abs()),
    ) * smooth(-blur, blur, r.z);
    let strip = smooth(
        -blur,
        blur,
        (0.1 - (r.z + 0.42).abs()).min(0.65 - (r.y - 0.2).abs()),
    ) * smooth(-blur, blur, r.x);
    Vec3::splat(room)
        + (Vec3::splat(key * 15.0) + Vec3::new(4.0, 5.2, 7.0) * strip) * (1.0 - rough).powi(2)
}

fn shade(s: &Surface, n: Vec3, base: Vec3, orm: Vec3, emissive: Vec3) -> Vec3 {
    let key = n.dot(Vec3::new(-0.48, 0.64, 0.6));
    let rim = 1.0 - n.z.max(0.0);
    // pbr_forward.wgsl: occlusion affects indirect light only. The studio
    // reflection and ambient gradient stand in for the scene environment.
    let ao = orm.x.clamp(0.16, 1.0);
    let rough = (s.rough * orm.y).clamp(0.045, 1.0);
    let metal = s.metal * orm.z;
    let emission = s.emission * emissive;
    let light = (0.19 + 0.11 * n.y) * ao + key.max(0.0) * 0.92;
    let direct = match s.model {
        Model::Unlit => return base + emission,
        Model::Toon => {
            let band = 0.65 * smooth(0.05, 0.12, key) + 0.35 * smooth(0.55, 0.62, key);
            return base * (0.2 + 0.8 * band + 0.32 * rim.powi(3)) + emission;
        }
        Model::Pbr => base * (1.0 - metal) * light,
        Model::Standard => {
            // Half-vector for the key and an orthographic view along +Z.
            let h = n.dot(Vec3::new(-0.26833, 0.35777, 0.89443)).max(0.0);
            let spec = h.powf(128.0 - 122.0 * rough) * (1.0 - rough * 0.75);
            base * (1.0 - 0.5 * metal) * light
                + Vec3::splat(0.25).lerp(base, metal) * spec * key.max(0.0)
        }
    };
    let f0 = Vec3::splat(0.04).lerp(base, metal);
    let fresnel = f0.lerp(Vec3::splat(1.0 - rough).max(f0), rim.powi(5));
    let reflection = studio(2.0 * n.z * n - Vec3::Z, rough);
    let spec_ao = if ao == 1.0 { 1.0 } else {
        ((n.z.max(0.0001) + ao).powf((-16.0 * rough - 1.0).exp2()) - 1.0 + ao).clamp(0.28, 1.0)
    };
    direct + fresnel * reflection * spec_ao + emission
}

// Match tonemap_agx.wgsl::tonemap_urp_neutral. All shading above uses linear factors.
fn display(mut color: Vec3) -> [u8; 3] {
    let x = color.min_element();
    color -= Vec3::splat(if x < 0.08 { x - 6.25 * x * x } else { 0.04 });
    let peak = color.max_element();
    if peak >= 0.76 {
        let mapped = 1.0 - 0.24 * 0.24 / (peak - 0.52);
        let desaturate = 1.0 - 1.0 / (1.0 + 0.15 * (peak - mapped));
        color = (color * (mapped / peak)).lerp(Vec3::splat(mapped), desaturate);
    }
    color
        .to_array()
        .map(|v| (v.max(0.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8)
}

fn sphere(s: &Surface, edge: u32) -> RgbaImage {
    render_sphere(s, edge, None, &|| false).expect("constant material preview cannot be cancelled")
}

fn render_sphere(s: &Surface, edge: u32, maps: Option<&SphereMaps>, cancelled: &impl Fn() -> bool) -> Option<RgbaImage> {
    let mut image = RgbaImage::new(edge, edge);
    for (y, row) in image.rows_mut().enumerate() {
        if cancelled() { return None; }
        for (x, pixel) in row.enumerate() {
            *pixel = sphere_pixel(s, maps, edge as f32, x as f32, y as f32);
        }
    }
    Some(image)
}

fn sphere_pixel(s: &Surface, maps: Option<&SphereMaps>, size: f32, x: f32, y: f32) -> Rgba<u8> {
    let radius = size * 0.44;
    let u = (x + 0.5) / size;
    let v = (y + 0.5) / size;
    let nx = (u - 0.5) / 0.44;
    let ny = (0.47 - v) / 0.44;
    let d2 = nx * nx + ny * ny;
    let distance = d2.sqrt();
    let coverage = ((1.0 - distance) * radius + 0.5).clamp(0.0, 1.0);
    let shadow = (1.0 - ((u - 0.535) / 0.36).powi(2) - ((v - 0.91) / 0.075).powi(2))
        .max(0.0)
        .powi(2)
        * 0.4;
    let alpha = coverage + shadow * (1.0 - coverage);
    let facing = (1.0 - d2).max(0.0).sqrt();
    let mut opacity = if s.native_blend {
        // The native lit transparent pass adds edge Fresnel and limits alpha.
        let edge = (1.0 - facing).powi(4) * 0.65;
        (s.opacity + (s.opacity.max(0.68) - s.opacity) * edge).clamp(0.04, 0.96)
    } else {
        s.opacity
    };
    let rgb = if coverage > 0.0 {
        let normal = Vec3::new(nx, ny, facing) / distance.max(1.0);
        let (base, shading_normal, orm, emissive) = if let (Some(maps), Some(m)) = (maps, &s.mapping) {
            // Match the engine sphere's longitude, latitude and positive-handed tangent.
            let theta = normal.z.atan2(normal.x);
            let uv = Vec2::new(theta / std::f32::consts::TAU, normal.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI);
            let sample = maps.surface.sample(uv);
            let fragment_alpha = m.alpha * sample.alpha;
            if m.cutoff > 0.001 && fragment_alpha < m.cutoff { return Rgba([0; 4]); }
            if m.transparent { opacity = fragment_alpha; }
            let (sin, cos) = theta.sin_cos();
            let tangent = Vec3::new(-sin, 0.0, cos);
            let perturbed = tangent * sample.normal.x + normal.cross(tangent) * sample.normal.y + normal * sample.normal.z;
            let orm = maps.orm.as_ref().map_or(Vec3::ONE, |map| SurfaceMaps::channel::<false>(map, uv));
            let emissive = maps.emissive.as_ref().map_or(Vec3::ONE, |map| SurfaceMaps::channel::<true>(map, uv));
            (s.base * sample.base, perturbed.normalize_or(normal), orm, emissive)
        } else {
            (s.base, normal, Vec3::ONE, Vec3::ONE)
        };
        display(shade(s, shading_normal, base, orm, emissive) * (coverage / alpha))
    } else {
        [0; 3]
    };
    Rgba([
        rgb[0],
        rgb[1],
        rgb[2],
        (255.0 * alpha * opacity + 0.5) as u8,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_gold_retains_roughness_and_coverage() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pbr-showcase/Materials");
        let smooth = dir.join("calib_gold_r0.mmat");
        assert!(decode(&smooth, 0).is_none());
        let polished = decode(&smooth, 64).unwrap();
        let matte = decode(&dir.join("calib_gold_r6.mmat"), 64).unwrap();
        assert_eq!(polished.dimensions(), (64, 64));
        assert_eq!(polished[(0, 0)][3], 0);
        assert_eq!(polished[(32, 32)][3], 255);
        assert!(polished.pixels().any(|p| (1..255).contains(&p[3])));
        assert!(polished[(32, 32)][0] > polished[(32, 32)][2]);
        assert!(polished[(24, 20)][2] > matte[(24, 20)][2]);
    }

    #[test]
    fn editor_and_typed_ron_preserve_linear_factors() {
        let editor = parse(
            Format::EditorRon,
            "(base_color:(0.8,0.2,0.1,1.0),metallic:0.0,roughness:0.45,shading_model:0)",
        )
        .unwrap();
        let mut metal = editor;
        let diffuse = shade(&metal, Vec3::Z, metal.base, Vec3::ONE, Vec3::ONE);
        metal.metal = 1.0;
        assert_ne!(diffuse, shade(&metal, Vec3::Z, metal.base, Vec3::ONE, Vec3::ONE));

        let typed = me_asset::MaterialAsset {
            shading_model: ShadingModel::Unlit,
            base_color: [0.125, 0.125, 0.125, 0.25],
            emissive: [0.1, 0.0, 0.0],
            emissive_strength: 2.0,
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            ..me_asset::MaterialAsset::default()
        };
        let material = parse(Format::AssetRon, &typed.to_ron_pretty().unwrap()).unwrap();
        let pixel = sphere(&material, 16)[(8, 8)];
        assert!((143..=145).contains(&pixel[0]));
        assert!((82..=84).contains(&pixel[1]));
        assert_eq!(pixel[3], 64);
    }

    #[test]
    fn typed_previews_never_substitute_a_shader_or_guid_texture() {
        let mut shader = me_asset::MaterialAsset::default();
        shader.surface_shader = Some("test.wgsl".into());
        let mut texture = me_asset::MaterialAsset::default();
        texture.emissive_texture = Some(me_base::AssetGuid::from_hash(b"test"));
        for unsupported in [shader, texture] {
            assert!(parse(Format::AssetRon, &unsupported.to_ron_pretty().unwrap()).is_none());
        }
    }

    #[test]
    fn snapshot_preview_obeys_blending_and_alpha_cutoff() {
        let decode = |transparent: bool, cutoff: f32| {
            let text = format!("(schema_version:1,details:Some((transparent:{transparent},alpha_cutoff:{cutoff},albedo:None)),base_color:(1.0,0.2,0.0,0.25),metallic:0.2,roughness:0.8)");
            parse(Format::EditorRon, &text)
        };
        assert_eq!(decode(false, 0.0).unwrap().opacity, 1.0);
        assert_eq!(decode(true, 0.0).unwrap().opacity, 0.25);
        assert!(decode(true, 0.5).is_none());
        assert!(decode(false, 0.5).is_none());
    }

    #[test]
    fn rejects_non_materials_invalid_factors_and_discarded_masks() {
        assert!(supports(Path::new("gold.MMAt")));
        assert!(supports(Path::new("paint.Mat.Ron")));
        assert!(supports(Path::new("paint.mmat.ron")));
        assert!(!supports(Path::new("paint.physmat.ron")));
        assert!(!supports(Path::new("paint.mmat.meta")));
        assert!(parse(Format::Json, "{}").is_none());
        assert!(
            parse(
                Format::EditorRon,
                "(base_color:(0.8,0.2,0.1,1.0),metallic:NaN,roughness:0.45)"
            )
            .is_none()
        );
        assert!(
            parse(
                Format::Json,
                r#"{"base_color":[1,1,1,0.1],"metallic":0,"roughness":1,"surface":"mask"}"#
            )
            .is_none()
        );
    }
}

#[cfg(test)]
mod mapped_tests {
    use super::*;
    use crate::project_panel::{document_previews::Dependencies, tests::stage};

    fn preview(root: &Path, details: &str, uv: &str, model: u32) -> Option<RgbaImage> {
        let path = root.join("assets/test.mat.ron");
        fs::write(&path, format!("(schema_version:1,base_color:(1.0,1.0,1.0,0.8),metallic:0.0,roughness:0.6,shading_model:{model},details:Some(({details})),{uv})")).unwrap();
        let mut deps = Dependencies::default();
        let mut assets = Assets::new(root, &mut deps).unwrap();
        decode_mapped_cached(None, &mut assets, &path, 64, &|| false)
    }

    #[test]
    fn mapped_material_albedo_uv_cutout_and_blend_use_texture_pixels() {
        let stage = stage();
        let root = stage.path();
        let texture = RgbaImage::from_fn(16, 4, |x, _| {
            if x < 8 { Rgba([245, 5, 0, 255]) } else { Rgba([0, 5, 245, 64]) }
        });
        texture.save(root.join("assets/check.png")).unwrap();
        let map = r#"albedo:Some((path:"assets/check.png",guid:None)),normal:None,normal_scale:1.0"#;
        let make = |cutoff, blend, uv| preview(root, &format!("{map},transparent:{blend},alpha_cutoff:{cutoff:.2}"), uv, 2).unwrap();
        let a = make(0.0, false, "");
        let b = make(0.0, false, "uv_offset:(0.5,0.0)");
        let repeat = make(0.0, false, "uv_tiling:(2.0,1.0)");
        let masked = make(0.5, false, "uv_offset:(0.5,0.0)");
        let blended = make(0.0, true, "uv_offset:(0.5,0.0)");
        let center = (32, 30);
        assert!(a[center][0] > a[center][2] && b[center][2] > b[center][0]);
        assert_ne!(repeat, a);
        assert_eq!(b[center][3], 255);
        assert_eq!(masked[center][3], 0);
        assert!((49..=53).contains(&blended[center][3]));
        assert!(decode(&root.join("assets/test.mat.ron"), 64).is_none());
    }

    #[test]
    fn material_sphere_disk_cache_hits_and_invalidates_on_change() {
        let stage = stage();
        let root = stage.path();
        let path = root.join("assets/cached.mat.ron");
        let mat_a = "(schema_version:1,details:Some((transparent:false,alpha_cutoff:0.0,normal_scale:1.0,double_sided:false)),base_color:(0.9,0.2,0.1,1.0),metallic:0.1,roughness:0.4)";
        let mat_b = "(schema_version:1,details:Some((transparent:false,alpha_cutoff:0.0,normal_scale:1.0,double_sided:false)),base_color:(0.1,0.2,0.9,1.0),metallic:0.1,roughness:0.4)";
        fs::write(&path, mat_a).unwrap();

        let (_, raw_a) = read_surface_bytes(&path).unwrap();
        let digest_a = material_cache_digest(&raw_a, &[]);
        assert!(crate::project_panel::thumbnails::cache::disk::read_synthetic(root, "material-sphere-v1", digest_a, 48).is_none());

        let mut deps = Dependencies::default();
        let mut assets = Assets::new(root, &mut deps).unwrap();
        let first = decode_mapped_cached(Some(root), &mut assets, &path, 48, &|| false).unwrap();
        let cached = crate::project_panel::thumbnails::cache::disk::read_synthetic(root, "material-sphere-v1", digest_a, 48).unwrap();
        assert_eq!(first, cached);

        let mut deps2 = Dependencies::default();
        let mut assets2 = Assets::new(root, &mut deps2).unwrap();
        let warm = decode_mapped_cached(Some(root), &mut assets2, &path, 48, &|| false).unwrap();
        assert_eq!(warm, first);

        fs::write(&path, mat_b).unwrap();
        let (_, raw_b) = read_surface_bytes(&path).unwrap();
        let digest_b = material_cache_digest(&raw_b, &[]);
        assert_ne!(digest_a, digest_b);
        assert!(crate::project_panel::thumbnails::cache::disk::read_synthetic(root, "material-sphere-v1", digest_b, 48).is_none());

        let mut deps3 = Dependencies::default();
        let mut assets3 = Assets::new(root, &mut deps3).unwrap();
        let updated = decode_mapped_cached(Some(root), &mut assets3, &path, 48, &|| false).unwrap();
        assert_ne!(updated, first);
        assert_eq!(crate::project_panel::thumbnails::cache::disk::read_synthetic(root, "material-sphere-v1", digest_b, 48).unwrap(), updated);
    }

    #[test]
    fn material_sphere_cache_hit_watches_dependencies_and_tracks_guid_rename() {
        let stage = stage();
        let root = stage.path();
        let tex_a = root.join("assets/albedo_a.png");
        let tex_b = root.join("assets/albedo_b.png");
        RgbaImage::from_pixel(4, 4, Rgba([240, 20, 20, 255])).save(&tex_a).unwrap();
        let meta = me_asset::AssetMeta::for_path("assets/albedo_a.png", me_asset::ImporterKind::TextureColor);
        let guid = meta.guid;
        meta.write(&tex_a).unwrap();

        let mat_path = root.join("assets/guid_cached.mat.ron");
        let guid_ron = ron::to_string(&guid).unwrap();
        fs::write(&mat_path, format!(
            "(schema_version:1,details:Some((transparent:false,alpha_cutoff:0.0,normal_scale:1.0,double_sided:false,albedo:Some((path:\"assets/albedo_a.png\",guid:Some({guid_ron}))))),base_color:(1.0,1.0,1.0,1.0),metallic:0.0,roughness:0.6)"
        )).unwrap();

        let mut paths = crate::asset_db::refresh::PreviewPaths::default();
        paths.insert(guid, Some(std::path::PathBuf::from("assets/albedo_a.png")));

        let mut deps1 = Dependencies::default();
        let mut assets1 = Assets::new(root, &mut deps1).unwrap();
        assets1.paths = Some(&paths);
        let first = decode_mapped_cached(Some(root), &mut assets1, &mat_path, 48, &|| false).unwrap();
        assert!(!deps1.changed(root));

        // Cache hit must still register the resolved texture dependency.
        let mut deps2 = Dependencies::default();
        let mut assets2 = Assets::new(root, &mut deps2).unwrap();
        assets2.paths = Some(&paths);
        let warm = decode_mapped_cached(Some(root), &mut assets2, &mat_path, 48, &|| false).unwrap();
        assert_eq!(warm, first);
        assert!(!deps2.changed(root));

        // Modifying the texture invalidates dependencies registered during the cache hit.
        RgbaImage::from_pixel(4, 4, Rgba([20, 20, 240, 255])).save(&tex_a).unwrap();
        assert!(deps2.changed(root));

        // Renaming the GUID-referenced texture changes the resolved path and cache digest.
        fs::rename(&tex_a, &tex_b).unwrap();
        fs::rename(me_asset::AssetMeta::sidecar_path(&tex_a), me_asset::AssetMeta::sidecar_path(&tex_b)).unwrap();
        paths.insert(guid, Some(std::path::PathBuf::from("assets/albedo_b.png")));
        let mut deps3 = Dependencies::default();
        let mut assets3 = Assets::new(root, &mut deps3).unwrap();
        assets3.paths = Some(&paths);
        let renamed = decode_mapped_cached(Some(root), &mut assets3, &mat_path, 48, &|| false).unwrap();
        assert_ne!(renamed, first);
    }

    #[test]
    fn mapped_material_normal_changes_lighting_and_missing_channel_fails() {
        let stage = stage();
        let root = stage.path();
        let maps = |scale| format!(r#"transparent:false,alpha_cutoff:0.0,normal:Some((path:"assets/normal.png",guid:None)),normal_scale:{scale:.1}"#);
        assert!(preview(root, &maps(1.0), "", 0).is_none());
        RgbaImage::from_pixel(4, 4, Rgba([240, 128, 180, 255])).save(root.join("assets/normal.png")).unwrap();
        let flat = preview(root, &maps(0.0), "", 0).unwrap();
        let slanted = preview(root, &maps(1.0), "", 0).unwrap();
        assert_ne!(flat[(32, 30)], slanted[(32, 30)]);
        let missing = format!(r#"{},albedo:Some((path:"assets/missing.png",guid:None))"#, maps(1.0));
        assert!(preview(root, &missing, "", 0).is_none());
    }
}
