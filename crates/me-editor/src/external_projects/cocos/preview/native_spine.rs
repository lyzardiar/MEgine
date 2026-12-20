//! Convert setup-pose slots into independent native Canvas images in draw order.
pub(in crate::external_projects::cocos) mod curves;
use super::{AssetIndex, Sprite, TextureCache, raster, spine::Spines};
use crate::external_projects::{Source, cocos::native::sprites::write_texture};
use glam::Mat4;
use image::{Rgba, RgbaImage};
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode};
use me_base::AssetGuid;
use me_scene::{RectTransform, UiImage};
use serde_json::Value;
use std::path::Path;

pub(in crate::external_projects::cocos) mod script;
mod sheets;

pub(in crate::external_projects::cocos) struct BakedSlots {
    pub parts: Vec<Attachment>,
    pub tracks: Vec<Vec<me_anim::SpriteFrameRef>>,
    pub frames: u32,
    pub duration: f32,
}

pub(in crate::external_projects::cocos) fn bake_slots(
    project: &Path,
    source: &Source,
    assets: &AssetIndex,
    raw: &Value,
    animation: &str,
    fps: u32,
    key: &str,
    remaining: &mut u64,
) -> Result<BakedSlots, String> {
    let samples = super::spine::animated::sample(source, assets, raw, animation, fps)?;
    write_samples(
        project, source, raw, animation, key, remaining, samples, false,
    )
}

pub(in crate::external_projects::cocos) fn bake_once_slots(
    project: &Path,
    source: &Source,
    assets: &AssetIndex,
    raw: &Value,
    animation: &str,
    fps: u32,
    key: &str,
    remaining: &mut u64,
) -> Result<BakedSlots, String> {
    let samples = super::spine::animated::sample_mode(
        source,
        assets,
        raw,
        animation,
        fps,
        super::spine::animated::Mode::OnceSlots,
    )?;
    write_samples(
        project, source, raw, animation, key, remaining, samples, true,
    )
}

fn write_samples(
    project: &Path,
    source: &Source,
    raw: &Value,
    animation: &str,
    key: &str,
    remaining: &mut u64,
    samples: super::spine::animated::Samples,
    once: bool,
) -> Result<BakedSlots, String> {
    let mut parts = Vec::with_capacity(samples.names.len());
    let mut tracks = Vec::with_capacity(samples.names.len());
    let tint = super::color(raw, "_color", [255; 4]);
    for slot in 0..samples.names.len() {
        source.check_cancelled().map_err(|e| format!("{e:?}"))?;
        let relative = format!("assets/spine/Motion_{}_{slot:03}", &key[..28]);
        let (mut part, frames) = sheets::bake(project, &samples, slot, &relative, remaining, once)
            .map_err(|e| format!("Spine {animation}, slot {}: {e}", samples.names[slot]))?;
        tracks.push(frames);
        part.image.color = std::array::from_fn(|c| {
            let slot_tint = if once {
                255
            } else {
                samples.frames[0][slot].color[c]
            };
            f32::from(slot_tint) * f32::from(tint[c]) / (255.0 * 255.0)
        });
        parts.push(part);
    }
    Ok(BakedSlots {
        frames: samples.frames.len() as u32 - u32::from(once),
        duration: samples.duration,
        tracks,
        parts,
    })
}

pub(in crate::external_projects::cocos) struct Attachment {
    pub(in crate::external_projects::cocos) name: String,
    pub(in crate::external_projects::cocos) rect: RectTransform,
    pub(in crate::external_projects::cocos) scale: [f32; 3],
    pub(in crate::external_projects::cocos) image: UiImage,
}

pub(in crate::external_projects::cocos) fn attachments(
    project: &Path,
    source: &Source,
    assets: &AssetIndex,
    raw: &Value,
) -> Result<(Vec<Attachment>, String), String> {
    if !raw["_customMaterial"].is_null()
        || raw["_srcBlendFactor"].as_u64().unwrap_or(2) != 2
        || raw["_dstBlendFactor"].as_u64().unwrap_or(4) != 4
    {
        return Ok((Vec::new(), "Skeleton uses a custom material or non-standard blend factors; setup attachments were omitted".into()));
    }
    let mut layers = Vec::new();
    let report = Spines::default().prepare_named(
        raw,
        Mat4::IDENTITY,
        assets,
        source,
        &mut TextureCache::default(),
        |name, sprite| layers.push((name.to_owned(), sprite)),
    );
    if layers.is_empty() && report.code != "SPINE_STATIC_PREVIEW" {
        source
            .ensure_current()
            .map_err(|error| format!("Spine source changed or read was cancelled: {error:?}"))?;
        return Ok((Vec::new(), report.message));
    }
    let token = raw["_skeletonData"]["__uuid__"]
        .as_str()
        .unwrap_or_default();
    let skin = raw["defaultSkin"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("default");
    let skeleton = AssetGuid::from_hash(format!("{token}:{skin}").as_bytes());
    let mut result = Vec::with_capacity(layers.len());
    let mut pixels_left = 32 * 1024 * 1024u64;
    for (index, (name, sprite)) in layers.into_iter().enumerate() {
        source.check_cancelled().map_err(|e| format!("{e:?}"))?;
        let placement = Placement::new(&sprite).map_err(|error| format!("{name}: {error}"))?;
        let [w, h] = placement.pixels;
        pixels_left = pixels_left
            .checked_sub(u64::from(w) * u64::from(h))
            .ok_or("Spine attachment pixels exceed the import budget")?;
        let path = format!("assets/spine/{skeleton}-{index:04}.png");
        let mut meta = AssetMeta::for_path(&path, ImporterKind::Sprite);
        meta.sprite.filter_mode = if sprite.frame.nearest == [true; 2] {
            SpriteFilterMode::Nearest
        } else {
            SpriteFilterMode::Linear
        };
        let target = project.join(&path);
        if target.is_file() {
            let expected = project
                .canonicalize()
                .map_err(|err| err.to_string())?
                .join(&path);
            for (actual, expected) in [
                (target.clone(), expected.clone()),
                (
                    AssetMeta::sidecar_path(&target),
                    AssetMeta::sidecar_path(&expected),
                ),
            ] {
                if actual
                    .canonicalize()
                    .map_err(|err| format!("Invalid cached Spine sprite {path}: {err}"))?
                    != expected
                {
                    return Err(format!(
                        "Cached Spine sprite resolves outside its staging location: {path}"
                    ));
                }
            }
            let cached = AssetMeta::read(&target, &path, ImporterKind::Sprite)
                .map_err(|err| format!("Invalid cached Spine sprite {path}: {err}"))?;
            if cached.guid != meta.guid || cached.importer != ImporterKind::Sprite {
                return Err(format!("Conflicting cached Spine sprite at {path}"));
            }
        } else {
            let texture = placement.texture(&sprite);
            write_texture(project, &path, &texture, &meta)?;
        }
        result.push(Attachment {
            name,
            rect: placement.rect,
            scale: placement.scale,
            image: UiImage {
                sprite_guid: Some(meta.guid),
                sprite_path: path,
                color: sprite.color.map(|byte| f32::from(byte) / 255.0),
                raycast_target: false,
                ..Default::default()
            },
        });
    }
    Ok((result, report.message))
}

struct Placement {
    rect: RectTransform,
    scale: [f32; 3],
    pixels: [u32; 2],
    // Horizontal displacement across the image, measured in source texels.
    shear: f32,
}

impl Placement {
    fn new(sprite: &Sprite) -> Result<Self, String> {
        let [_, _, w, h] = sprite.frame.crop;
        let world = sprite.world;
        let extent = sprite.max - sprite.min;
        let x = world.x_axis.truncate().truncate() * extent.x;
        let y = world.y_axis.truncate().truncate() * extent.y;
        let center = world
            .transform_point3(((sprite.min + sprite.max) * 0.5).extend(0.0))
            .truncate();
        let axis = x
            .try_normalize()
            .ok_or("Invalid Spine attachment horizontal axis")?;
        let sx = x.length() / w as f32;
        let sy = axis.perp_dot(y) / h as f32;
        let mut shear = axis.dot(y) / sx;
        if shear.abs() < 0.001 {
            shear = 0.0;
        }
        let width = w as f32 + shear.abs().ceil();
        if !width.is_finite() || width > 8192.0 || !center.is_finite() || !sy.is_finite() {
            return Err("Invalid or oversized Spine attachment transform".into());
        }
        Ok(Self {
            rect: RectTransform {
                anchored_position: center.to_array(),
                size_delta: [width, h as f32],
                rotation_degrees: axis.y.atan2(axis.x).to_degrees(),
                ..Default::default()
            },
            scale: [sx, sy, 1.0],
            pixels: [width as u32, h],
            shear,
        })
    }

    fn texture(&self, sprite: &Sprite) -> RgbaImage {
        let frame = &sprite.frame;
        let [x, y, w, h] = frame.crop;
        if self.shear == 0.0 {
            return image::imageops::crop_imm(frame.image.as_ref(), x, y, w, h).to_image();
        }
        // Canvas has rotation and signed scale. Bake only the remaining shear
        // in this attachment's local image, preserving the pivot and both axes.
        let [width, height] = self.pixels;
        RgbaImage::from_fn(width, height, |i, j| {
            let v = (j as f32 + 0.5) / height as f32;
            let dx = i as f32 + 0.5 - width as f32 * 0.5;
            let u = 0.5 + (dx - self.shear * (0.5 - v)) / w as f32;
            if !(0.0..1.0).contains(&u) {
                return Rgba([0; 4]);
            }
            Rgba(raster::sample(frame, u, v, frame.nearest[1]).map(|value| value.round() as u8))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::external_projects::cocos::preview::{mapping::Mapping, textures::Frame};
    use glam::{Vec2, Vec3, Vec4};
    use std::sync::Arc;

    #[test]
    #[ignore = "requires MENGINE_SPINE_FIXTURE with two Spine JSON/atlas/png sets and sample.prefab"]
    fn native_spine_imports_only_the_visible_setup_attachments() {
        use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
        let checkout = PathBuf::from(std::env::var_os("MENGINE_SPINE_FIXTURE").unwrap());
        let page: Value =
            serde_json::from_slice(&fs::read(checkout.join("sample.prefab")).unwrap()).unwrap();
        let objects = page.as_array().unwrap();
        let skeletons: Vec<_> = objects
            .iter()
            .filter(|v| v["__type__"] == "sp.Skeleton")
            .collect();
        assert_eq!(skeletons.len(), 2);
        let fixture = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let destination = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        fs::create_dir(fixture.path().join("assets")).unwrap();
        // Capture only these two skeletons. No project-wide traversal is necessary.
        for stem in ["A2", "D_02"] {
            for ext in ["json", "json.meta", "atlas", "png"] {
                let input = checkout.join(format!("{stem}.{ext}"));
                fs::copy(
                    &input,
                    fixture
                        .path()
                        .join("assets")
                        .join(input.file_name().unwrap()),
                )
                .unwrap();
            }
        }
        let mut source = Source::new(fixture.path(), Arc::new(AtomicBool::new(false))).unwrap();
        source.capture(|_| true).unwrap();
        let assets = AssetIndex::build(&source, &mut Vec::new()).unwrap();
        for raw in skeletons {
            let (parts, _) = attachments(destination.path(), &source, &assets, raw).unwrap();
            let indexed = assets
                .resolve(raw["_skeletonData"]["__uuid__"].as_str().unwrap())
                .unwrap();
            match indexed.path.as_str() {
                "assets/A2.json" => {
                    assert!(parts.is_empty());
                    let mut remaining = 512 * 1024 * 1024;
                    let playback = bake_once_slots(
                        destination.path(),
                        &source,
                        &assets,
                        raw,
                        "effect1",
                        30,
                        "test-effect1-0000000000000000000000",
                        &mut remaining,
                    )
                    .unwrap();
                    assert_eq!(playback.frames, 30);
                    assert_eq!(playback.duration, 1.);
                    assert_eq!(playback.parts.len(), 10);
                    assert_eq!(playback.parts[0].name, "images/3");
                    for track in playback.tracks {
                        assert_eq!(track.len(), 31);
                        assert_eq!(track.first(), track.last());
                        assert!(track.iter().any(|frame| frame != &track[0]));
                    }
                }
                "assets/D_02.json" => {
                    assert_eq!(parts.len(), 20);
                    assert_eq!(parts.first().unwrap().name, "滑板");
                    assert_eq!(parts.last().unwrap().name, "前手1");
                    for part in &parts {
                        let file = destination.path().join(&part.image.sprite_path);
                        assert!(image::image_dimensions(&file).is_ok());
                        let meta =
                            AssetMeta::read(&file, &part.image.sprite_path, ImporterKind::Sprite)
                                .unwrap();
                        assert_eq!(Some(meta.guid), part.image.sprite_guid);
                    }
                    let (again, _) =
                        attachments(destination.path(), &source, &assets, raw).unwrap();
                    assert!(
                        again
                            .iter()
                            .zip(parts.iter())
                            .all(|(a, b)| a.image == b.image)
                    );
                }
                other => panic!("unexpected sample skeleton {other}"),
            }
        }
    }

    fn sprite(world: Mat4) -> Sprite {
        Sprite {
            world,
            frame: Frame {
                image: Arc::new(RgbaImage::from_pixel(6, 6, Rgba([100, 20, 30, 255]))),
                crop: [1, 1, 4, 4],
                original_size: Vec2::splat(4.0),
                offset: Vec2::ZERO,
                nearest: [true; 2],
            },
            min: Vec2::ZERO,
            max: Vec2::ONE,
            mapping: Mapping::Simple,
            color: [255; 4],
        }
    }

    #[test]
    fn rotated_reflected_slot_retains_center_scale_and_atlas_crop() {
        let sprite = sprite(Mat4::from_cols(
            Vec4::Y * 8.0,
            Vec4::X * 12.0,
            Vec4::Z,
            Vec4::new(10., 20., 0., 1.),
        ));
        let placement = Placement::new(&sprite).unwrap();
        assert_eq!(placement.rect.anchored_position, [16., 24.]);
        assert_eq!(placement.scale, [2., -3., 1.]);
        assert_eq!(placement.rect.rotation_degrees, 90.);
        assert_eq!(placement.texture(&sprite).dimensions(), (4, 4));
    }

    #[test]
    fn individual_sheared_slot_keeps_its_silhouette() {
        let sprite = sprite(Mat4::from_cols(
            Vec4::X * 4.,
            Vec4::new(4., 4., 0., 0.),
            Vec4::Z,
            Vec3::ZERO.extend(1.),
        ));
        let placement = Placement::new(&sprite).unwrap();
        let image = placement.texture(&sprite);
        assert_eq!(placement.rect.anchored_position, [4., 2.]);
        assert_eq!(image.dimensions(), (8, 4));
        assert_eq!(image.get_pixel(0, 0)[3], 0);
        assert_eq!(image.get_pixel(6, 0)[3], 255);
        assert_eq!(image.get_pixel(1, 3)[3], 255);
        assert_eq!(image.get_pixel(7, 3)[3], 0);
    }
}
