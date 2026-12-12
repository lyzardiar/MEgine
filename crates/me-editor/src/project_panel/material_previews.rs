//! Worker-side previews of material factors. Never follow texture, shader or GUID references.

use glam::Vec3;
use image::{Rgba, RgbaImage};
use me_asset::{AlphaMode, ShadingModel};
use crate::asset_db::typed_material;
use std::{fs, io::Read, path::Path};

const MAX_BYTES: u64 = 64 * 1024;
const MAX_EDGE: u32 = 256;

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
    let format = format(path)?;
    let meta = fs::symlink_metadata(path).ok()?;
    if max_edge == 0 || !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let mut text = String::with_capacity(meta.len() as usize);
    fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_BYTES {
        return None;
    }
    let surface = parse(format, &text)?;
    Some(sphere(&surface, max_edge.min(MAX_EDGE)))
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

// A snapshot only records the factors here. Never open its referenced textures in a thumbnail job.
#[derive(serde::Deserialize)]
struct SnapshotRenderState {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    details: Option<SnapshotDetails>,
}

#[derive(serde::Deserialize)]
struct SnapshotDetails {
    transparent: bool,
    alpha_cutoff: f32,
}

struct Surface {
    model: Model,
    base: Vec3,
    metal: f32,
    rough: f32,
    emission: Vec3,
    opacity: f32,
    native_blend: bool,
}

fn parse(format: Format, text: &str) -> Option<Surface> {
    let ron = ron::Options::default().with_recursion_limit(16);
    let data: Factors = match format {
        Format::Json => serde_json::from_str(text).ok()?,
        Format::EditorRon => {
            let mut factors: Factors = ron.from_str(text).ok()?;
            let snapshot: SnapshotRenderState = ron.from_str(text).ok()?;
            match (snapshot.schema_version, snapshot.details) {
                (0, None) => {}
                (1, Some(details)) => {
                    if !details.alpha_cutoff.is_finite()
                        || (details.alpha_cutoff > 0.001 && factors.base_color[3] < details.alpha_cutoff)
                    {
                        return None;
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
            Factors {
                base_color: m.base_color,
                metallic: m.metallic,
                roughness: m.roughness,
                emissive: m.emissive,
                emissive_strength: Some(m.emissive_strength),
                shading_model: match m.shading_model {
                    ShadingModel::Pbr => 0,
                    ShadingModel::Toon => 1,
                    ShadingModel::Unlit => 2,
                },
                shader: String::new(),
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
    let model = match (data.shader.as_str(), data.shading_model) {
        ("pbr" | "", 0) => Model::Pbr,
        ("toon", 0) | ("", 1) => Model::Toon,
        ("unlit", 0) | ("", 2) => Model::Unlit,
        ("standard", 0) | ("", 3) => Model::Standard,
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
        model,
        base: base.clamp(Vec3::ZERO, Vec3::ONE),
        metal: data.metallic.clamp(0.0, 1.0),
        rough: data.roughness.clamp(0.045, 1.0),
        emission: emission.clamp(Vec3::ZERO, Vec3::splat(65504.0)),
        opacity: opacity.min(1.0),
        native_blend,
    })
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

fn shade(s: &Surface, n: Vec3) -> Vec3 {
    let key = n.dot(Vec3::new(-0.48, 0.64, 0.6));
    let rim = 1.0 - n.z;
    let light = 0.19 + 0.11 * n.y + key.max(0.0) * 0.92;
    let direct = match s.model {
        Model::Unlit => return s.base + s.emission,
        Model::Toon => {
            let band = 0.65 * smooth(0.05, 0.12, key) + 0.35 * smooth(0.55, 0.62, key);
            return s.base * (0.2 + 0.8 * band + 0.32 * rim.powi(3)) + s.emission;
        }
        Model::Pbr => s.base * (1.0 - s.metal) * light,
        Model::Standard => {
            // Half-vector for the key and an orthographic view along +Z.
            let h = n.dot(Vec3::new(-0.26833, 0.35777, 0.89443)).max(0.0);
            let spec = h.powf(128.0 - 122.0 * s.rough) * (1.0 - s.rough * 0.75);
            s.base * (1.0 - 0.5 * s.metal) * light
                + Vec3::splat(0.25).lerp(s.base, s.metal) * spec * key.max(0.0)
        }
    };
    let f0 = Vec3::splat(0.04).lerp(s.base, s.metal);
    let fresnel = f0.lerp(Vec3::splat(1.0 - s.rough).max(f0), rim.powi(5));
    let reflection = studio(2.0 * n.z * n - Vec3::Z, s.rough);
    direct + fresnel * reflection + s.emission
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
    let size = edge as f32;
    let radius = size * 0.44;
    RgbaImage::from_fn(edge, edge, |x, y| {
        let u = (x as f32 + 0.5) / size;
        let v = (y as f32 + 0.5) / size;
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
        let opacity = if s.native_blend {
            // The native lit transparent pass adds edge Fresnel and limits alpha.
            let edge = (1.0 - facing).powi(4) * 0.65;
            (s.opacity + (s.opacity.max(0.68) - s.opacity) * edge).clamp(0.04, 0.96)
        } else {
            s.opacity
        };
        let rgb = if coverage > 0.0 {
            let normal = Vec3::new(nx, ny, facing) / distance.max(1.0);
            display(shade(s, normal) * (coverage / alpha))
        } else {
            [0; 3]
        };
        Rgba([
            rgb[0],
            rgb[1],
            rgb[2],
            (255.0 * alpha * opacity + 0.5) as u8,
        ])
    })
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
        let diffuse = shade(&metal, Vec3::Z);
        metal.metal = 1.0;
        assert_ne!(diffuse, shade(&metal, Vec3::Z));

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
