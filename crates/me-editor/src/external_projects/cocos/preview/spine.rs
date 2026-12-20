//! Read-only Spine 3.8 setup pose. Only the indexed JSON stem determines
//! sibling paths. No animation, runtime integration or project code is loaded.
mod atlas;
mod mesh;
pub(super) mod animated;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::{Mat4, Vec2, Vec4};
use image::RgbaImage;
use serde_json::Value;

use super::mapping::Mapping;
use super::textures::{Frame, TextureError};
use super::{AssetIndex, Source, Sprite, TextureCache, color, number, positive};

const MAX_POSES: usize = 32;
const MAX_SPRITES: usize = 8192;
const MAX_DATA_BYTES: usize = 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 16 * MAX_DATA_BYTES;
const LIMITS: &str =
    "Static Spine 3.8 setup pose only. No timelines, constraints, clipping, animated deformation or custom blending.";

#[derive(Default)]
pub(super) struct Spines {
    poses: HashMap<(String, String), Result<Pose, Report>>,
    bytes: usize,
    submitted: usize,
    mesh_budget: mesh::Budget,
}

#[derive(Clone, Debug)]
pub(super) struct Report {
    pub(super) code: &'static str,
    pub(super) message: String,
}

impl Report {
    fn unsupported(reason: &str) -> Self {
        Self {
            code: "SPINE_UNSUPPORTED",
            message: format!("{LIMITS} {reason}"),
        }
    }

    fn limit() -> Self {
        Self {
            code: "LIMIT_EXCEEDED",
            message: format!("{LIMITS} Spine preview resource budget exceeded."),
        }
    }
}

struct Pose {
    layers: Vec<Sprite>,
    names: Vec<String>,
    report: Report,
}

impl Spines {
    pub(super) fn prepare(
        &mut self,
        raw: &Value,
        world: Mat4,
        assets: &AssetIndex,
        source: &Source,
        textures: &mut TextureCache,
        sprites: &mut Vec<Sprite>,
    ) -> Report {
        self.prepare_named(raw, world, assets, source, textures, |_, sprite| sprites.push(sprite))
    }

    pub(super) fn prepare_named(
        &mut self,
        raw: &Value,
        world: Mat4,
        assets: &AssetIndex,
        source: &Source,
        textures: &mut TextureCache,
        mut submit: impl FnMut(&str, Sprite),
    ) -> Report {
        let token = raw["_skeletonData"]["__uuid__"].as_str().unwrap_or_default();
        let Some(asset) = assets.resolve(token).filter(|a| a.importer == "spine-data") else {
            return Report::unsupported("Missing, ambiguous or incompatible SkeletonData UUID.");
        };
        let Some(stem) = asset.path.strip_suffix(".json").filter(|s| s.starts_with("assets/")) else {
            return Report::unsupported("Expected project JSON skeleton data.");
        };
        let skin = raw["defaultSkin"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("default");
        if skin.len() > 1024 || self.submitted >= MAX_SPRITES {
            return Report::limit();
        }
        let key = (asset.path.clone(), skin.to_owned());
        if self.poses.len() >= MAX_POSES && !self.poses.contains_key(&key) {
            return Report::limit();
        }
        let pose = self
            .poses
            .entry(key)
            .or_insert_with(|| load(stem, skin, source, textures, &mut self.bytes, &mut self.mesh_budget));
        let pose = match pose {
            Ok(pose) => pose,
            Err(error) => return error.clone(),
        };
        if self.submitted + pose.layers.len() > MAX_SPRITES {
            return Report::limit();
        }
        let tint = color(raw, "_color", [255; 4]);
        self.submitted += pose.layers.len();
        for (name, layer) in pose.names.iter().zip(&pose.layers) {
            let world = world * layer.world;
            if !world.is_finite() {
                continue;
            }
            submit(name, Sprite {
                mapping: Mapping::Simple,
                frame: layer.frame.clone(),
                world,
                min: layer.min,
                max: layer.max,
                color: multiply(tint, layer.color),
            });
        }
        pose.report.clone()
    }
}

fn load(
    stem: &str,
    skin: &str,
    source: &Source,
    textures: &mut TextureCache,
    total: &mut usize,
    budget: &mut mesh::Budget,
) -> Result<Pose, Report> {
    with_input(stem, source, textures, total, |data, atlas, image, textures| {
        setup(&data, skin, atlas, image, &mut mesh::Baker::new(textures, budget))
    })
}

// Resolve and bound the same single atlas page for both the initial pose and
// opt-in native bone clips. Never follow paths provided by the atlas itself.
fn with_input<T>(
    stem: &str,
    source: &Source,
    textures: &mut TextureCache,
    total: &mut usize,
    visit: impl FnOnce(Value, &atlas::Atlas<'_>, &Arc<RgbaImage>, &mut TextureCache) -> Result<T, Report>,
) -> Result<T, Report> {
    let mut read = |ext: &str| {
        if *total >= MAX_TOTAL_BYTES {
            return Err(Report::limit());
        }
        let bytes = source
            .file(&format!("{stem}.{ext}"))
            .ok()
            .flatten()
            .ok_or_else(|| Report::unsupported("Missing or unreadable JSON or sibling atlas."))?;
        *total += bytes.len();
        if bytes.len() > MAX_DATA_BYTES || *total > MAX_TOTAL_BYTES {
            return Err(Report::limit());
        }
        Ok(bytes)
    };
    let bytes = read("json")?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| Report::unsupported("Invalid Spine JSON."))?;
    if !data["skeleton"]["spine"]
        .as_str()
        .is_some_and(|v| v.starts_with("3.8."))
    {
        return Err(Report::unsupported("Expected skeleton version 3.8.x."));
    }
    let text = read("atlas")?;
    let page = format!("{}.png", stem.rsplit('/').next().unwrap_or_default());
    let atlas = std::str::from_utf8(&text)
        .ok()
        .and_then(|text| atlas::parse(text, &page))
        .ok_or_else(|| Report::unsupported("Expected a valid single-page atlas with a same-name PNG."))?;
    let image = textures
        .image(source, &format!("{stem}.png"))
        .map_err(|error| match error {
            TextureError::TooLarge => Report::limit(),
            _ => Report::unsupported("Atlas page is missing or unreadable."),
        })?;
    if image.dimensions() != atlas.size {
        return Err(Report::unsupported("Atlas page dimensions disagree with the PNG."));
    }
    visit(data, &atlas, &image, textures)
}

fn bone_transforms(bones: &[Value]) -> Result<(HashMap<&str, Mat4>, Vec<Mat4>), Report> {
    let malformed = || Report::unsupported("Invalid bones, slots or skin.");
    let mut by_name = HashMap::new();
    let mut transforms = Vec::with_capacity(bones.len());
    // Spine exports parents before their children. Reject forward references
    // and cycles rather than recursing through untrusted bone relationships.
    for bone in bones {
        let name = bone["name"].as_str().ok_or_else(malformed)?;
        let parent = match bone.get("parent") {
            Some(parent) => *by_name
                .get(parent.as_str().ok_or_else(malformed)?)
                .ok_or_else(malformed)?,
            None => Mat4::IDENTITY,
        };
        let matrix = inherited(parent, bone).ok_or_else(|| Report::unsupported("Unsupported bone inheritance."))?;
        if !matrix.is_finite() || by_name.insert(name, matrix).is_some() {
            return Err(malformed());
        }
        transforms.push(matrix);
    }
    Ok((by_name, transforms))
}

fn setup(
    data: &Value,
    skin: &str,
    atlas: &atlas::Atlas<'_>,
    image: &Arc<RgbaImage>,
    baker: &mut mesh::Baker<'_>,
) -> Result<Pose, Report> {
    let malformed = || Report::unsupported("Invalid bones, slots or skin.");
    let bones = data["bones"].as_array().ok_or_else(malformed)?;
    let slots = data["slots"].as_array().ok_or_else(malformed)?;
    let skins = data["skins"].as_array().ok_or_else(malformed)?;
    if bones.len() > 2048 || slots.len() > 2048 || skins.len() > 256 {
        return Err(Report::limit());
    }
    let find = |name: &str| skins.iter().find(|s| s["name"] == name).map(|s| &s["attachments"]);
    let selected = find(skin).ok_or_else(|| Report::unsupported("Selected skin not found."))?;
    let fallback = find("default").unwrap_or(&Value::Null);
    let (by_name, transforms) = bone_transforms(bones)?;
    let mut names = HashSet::new();
    let mut layers = Vec::new();
    let mut layer_names = Vec::new();
    let mut skipped = 0;
    let mut meshes = 0;
    for slot in slots {
        let name = slot["name"].as_str().ok_or_else(malformed)?;
        if !names.insert(name) {
            return Err(malformed());
        }
        let Some(key) = slot["attachment"].as_str() else {
            continue;
        };
        let attachment = selected[name].get(key).unwrap_or(&fallback[name][key]);
        let Some(bone) = slot["bone"].as_str().and_then(|b| by_name.get(b)) else {
            return Err(malformed());
        };
        let Some(layer) = layer(slot, attachment, key, *bone, &transforms, (atlas, image), baker) else {
            skipped += 1;
            continue;
        };
        if attachment["type"] == "mesh" {
            meshes += 1;
        }
        layers.push(layer);
        layer_names.push(if key == name { name.to_owned() } else { format!("{name} ({key})") });
    }
    let count = layers.len();
    let baked = baker.baked;
    let quads = meshes - baked;
    let limited = baker.limited;
    let report = Report {
        code: if limited > 0 {
            "LIMIT_EXCEEDED"
        } else {
            "SPINE_STATIC_PREVIEW"
        },
        message: format!(
            "{LIMITS} {count} layers, including {quads} meshes approximated as full quads and {baked} rasterized meshes. Skipped {skipped} attachments ({limited} over budget)."
        ),
    };
    Ok(Pose { layers, names: layer_names, report })
}

fn layer(
    slot: &Value,
    attachment: &Value,
    key: &str,
    bone: Mat4,
    bones: &[Mat4],
    (atlas, image): (&atlas::Atlas<'_>, &Arc<RgbaImage>),
    baker: &mut mesh::Baker<'_>,
) -> Option<Sprite> {
    // Black contributes zero to the second tint term, so ordinary tinting is exact.
    let dark_tint = !slot["dark"].is_null() && slot["dark"] != "000000";
    if slot["blend"].as_str().is_some_and(|b| b != "normal") || dark_tint {
        return None;
    }
    let path = attachment["path"]
        .as_str()
        .or_else(|| attachment["name"].as_str())
        .unwrap_or(key);
    let region = atlas.regions.get(path)?;
    let [_, _, w, h] = region.crop;
    let frame = Frame {
        image: Arc::clone(image),
        crop: region.crop,
        nearest: atlas.nearest,
        original_size: Vec2::new(w as f32, h as f32),
        offset: Vec2::ZERO,
    };
    let color = multiply(tint(slot)?, tint(attachment)?);
    let transform = match attachment["type"].as_str().unwrap_or("region") {
        "region" => {
            let size = Vec2::new(number(attachment, "width", 0.0), number(attachment, "height", 0.0));
            if !positive(size) {
                return None;
            }
            bone * local(attachment) * affine(Vec2::X * size.x, Vec2::Y * size.y, -size * 0.5)
        }
        "mesh" => {
            let vertices = mesh::points(attachment, bone, bones)?;
            let Some(quad) = mesh::setup_quad(&vertices) else {
                return baker.rasterize(&vertices, &attachment["triangles"], region.to_original, &frame, color);
            };
            quad
        }
        _ => return None,
    };
    let world = transform * region.to_original;
    if !world.is_finite() {
        return None;
    }
    Some(Sprite {
        frame,
        world,
        min: Vec2::ZERO,
        max: Vec2::ONE,
        mapping: Mapping::Simple,
        color,
    })
}

fn inherited(parent: Mat4, bone: &Value) -> Option<Mat4> {
    let local = local(bone);
    let mut world = parent * local;
    match bone["transform"].as_str().unwrap_or("normal") {
        "normal" => {}
        "onlyTranslation" => {
            world.x_axis = local.x_axis;
            world.y_axis = local.y_axis;
        }
        "noRotationOrReflection" => {
            // Keep the parent's axial stretch in world space, with reflection
            // removed. The origin still follows the complete parent matrix.
            let px = parent.x_axis.truncate().truncate();
            let py = parent.y_axis.truncate().truncate();
            let len2 = px.length_squared();
            let (x, y, angle) = if len2 > 0.0001 {
                let stretch = px.perp_dot(py).abs() / len2;
                (px, px.perp() * stretch, px.y.atan2(px.x).to_degrees())
            } else {
                // For a collapsed first axis, orient from the remaining axis.
                (Vec2::ZERO, Vec2::new(-py.x, py.y), 90.0 - py.y.atan2(py.x).to_degrees())
            };
            let origin = world.w_axis.truncate().truncate();
            let rotation = number(bone, "rotation", 0.0) - angle;
            world = affine(x, y, origin) * local_at(bone, rotation, Vec2::ZERO);
            if !world.is_finite() { return None; }
        }
        mode @ ("noScale" | "noScaleOrReflection") => {
            // Keep the fully transformed origin. Measure the bone direction
            // through the parent before removing stretch, preserving reflection.
            let px = parent.x_axis.truncate().truncate();
            let py = parent.y_axis.truncate().truncate();
            let orientation = px.perp_dot(py);
            if !orientation.is_finite() || orientation == 0.0 {
                return None;
            }
            let direction = Vec2::from_angle(number(bone, "rotation", 0.0).to_radians());
            let x = (px * direction.x + py * direction.y).try_normalize()?;
            let y = if mode == "noScale" { x.perp() * orientation.signum() } else { x.perp() };
            let origin = world.w_axis.truncate().truncate();
            world = affine(x, y, origin) * local_at(bone, 0.0, Vec2::ZERO);
        }
        _ => return None,
    }
    Some(world)
}

fn local(value: &Value) -> Mat4 {
    let origin = Vec2::new(number(value, "x", 0.0), number(value, "y", 0.0));
    local_at(value, number(value, "rotation", 0.0), origin)
}

fn local_at(value: &Value, angle: f32, origin: Vec2) -> Mat4 {
    let x = Vec2::from_angle((angle + number(value, "shearX", 0.0)).to_radians());
    let y = Vec2::from_angle((angle + number(value, "shearY", 0.0)).to_radians()).perp();
    affine(
        x * number(value, "scaleX", 1.0),
        y * number(value, "scaleY", 1.0),
        origin,
    )
}

fn affine(x: Vec2, y: Vec2, origin: Vec2) -> Mat4 {
    let axis = |v: Vec2| Vec4::new(v.x, v.y, 0.0, 0.0);
    Mat4::from_cols(axis(x), axis(y), Vec4::Z, axis(origin) + Vec4::W)
}

fn tint(value: &Value) -> Option<[u8; 4]> {
    let Some(raw) = value.get("color") else {
        return Some([255; 4]);
    };
    let hex = raw.as_str()?;
    if hex.len() != 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(u32::from_str_radix(hex, 16).ok()?.to_be_bytes())
}

fn multiply(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    std::array::from_fn(|i| ((u16::from(a[i]) * u16::from(b[i]) + 127) / 255) as u8)
}
