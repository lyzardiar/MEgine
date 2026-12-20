//! Convert Spine clipping attachments to the local UV domain of each covered
//! draw slot. The rasterizer tests pixel centers against the original polygon.
use super::*;
use std::sync::Arc;

type Polygon = Arc<[Vec2]>;

pub(super) struct Masks(Vec<Option<Polygon>>);

impl Masks {
    pub(super) fn extract(data: &mut Value, skin: &str, order: &[usize]) -> Result<Self, String> {
        let skins = data["skins"].as_array().ok_or("Missing Spine skins")?;
        let skin_data = |name: &str| {
            skins
                .iter()
                .find(|v| v["name"] == name)
                .map(|v| &v["attachments"])
        };
        let selected = skin_data(skin).ok_or("Missing Spine skin")?;
        let fallback = skin_data("default").unwrap_or(&Value::Null);
        let slots = data["slots"].as_array().ok_or("Missing Spine slots")?;
        let mut by_slot = Vec::new();
        let mut hide = Vec::new();
        let mut world = None;
        let mut current: Option<(Option<&str>, Polygon)> = None;
        for &i in order {
            let slot = slots.get(i).ok_or("Invalid clipping slot")?;
            let name = slot["name"].as_str().ok_or("Missing Spine slot name")?;
            let shape = slot["attachment"]
                .as_str()
                .map(|key| selected[name].get(key).unwrap_or(&fallback[name][key]));
            if let Some(shape) = shape.filter(|a| a["type"] == "clipping") {
                hide.push(i);
                // Spine applies one clip at a time. A second start inside the
                // clipped range is ignored and cannot reset the first mask.
                if current.is_some() {
                    continue;
                }
                if world.is_none() {
                    let bones = data["bones"].as_array().ok_or("Missing Spine bones")?;
                    if bones.len() > 2048 {
                        return Err("Too many clipping bones".into());
                    }
                    world = Some(bone_transforms(bones).map_err(|error| error.message)?);
                }
                let (by_name, transforms) = world.as_ref().unwrap();
                let bone = slot["bone"]
                    .as_str()
                    .and_then(|b| by_name.get(b))
                    .ok_or("Missing clipping bone")?;
                let count = shape["vertexCount"]
                    .as_u64()
                    .filter(|n| (3..=128).contains(n))
                    .ok_or("Invalid clipping polygon size")?;
                let points = mesh::positions(shape, *bone, transforms, count as usize)
                    .ok_or("Invalid clipping vertices")?;
                let end = match shape.get("end") {
                    Some(Value::String(end)) if slots.iter().any(|s| s["name"] == end.as_str()) => {
                        Some(end.as_str())
                    }
                    Some(Value::Null) | None => None,
                    _ => return Err("Unknown Spine clipping end slot".into()),
                };
                current = Some((end, points.into()));
                continue;
            }
            if let Some((end, points)) = &current {
                if by_slot.is_empty() {
                    by_slot.resize(slots.len(), None);
                }
                by_slot[i] = Some(points.clone());
                if *end == Some(name) {
                    current = None;
                }
            }
        }
        for i in hide {
            data["slots"][i]["attachment"] = Value::Null;
        }
        Ok(Self(by_slot))
    }

    pub(super) fn apply(&self, index: usize, sprite: &mut Sprite) -> Result<(), String> {
        let Some(Some(points)) = self.0.get(index) else {
            return Ok(());
        };
        let origin = sprite
            .world
            .transform_point3(sprite.min.extend(0.))
            .truncate();
        let size = sprite.max - sprite.min;
        let x = sprite.world.x_axis.truncate().truncate() * size.x;
        let y = sprite.world.y_axis.truncate().truncate() * size.y;
        let det = x.perp_dot(y);
        if !det.is_finite() || det.abs() < 1e-10 || !matches!(sprite.mapping, Mapping::Simple) {
            return Err("Invalid clipped Spine layer".into());
        }
        let mut polygon = Vec::with_capacity(points.len());
        for point in points.iter() {
            let diff = *point - origin;
            let uv = Vec2::new(diff.perp_dot(y), x.perp_dot(diff)) / det;
            if !uv.is_finite() {
                return Err("Invalid Spine mask transform".into());
            }
            polygon.push(uv);
        }
        sprite.mapping = Mapping::Clipped(polygon);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::external_projects::cocos::preview::{PreviewCamera, raster};
    use image::Rgba;
    use serde_json::json;

    fn skeleton() -> Value {
        json!({
            "bones":[{"name":"root","x":1}],
            "slots":[
                {"name":"last"}, {"name":"mask","bone":"root","attachment":"clip"},
                {"name":"body"}, {"name":"after"}
            ],
            "skins":[{"name":"default","attachments":{"mask":{"clip":{
                "type":"clipping","end":"last","vertexCount":6,
                "vertices":[-1,0, 3,0, 3,2, 1,2, 1,4, -1,4]
            }}}}]
        })
    }

    #[test]
    fn mask_includes_end_slot_in_draw_order_and_renders_concave_shape() {
        let mut data = skeleton();
        let masks = Masks::extract(&mut data, "default", &[1, 2, 0, 3]).unwrap();
        assert!(data["slots"][1]["attachment"].is_null());
        assert!(masks.0[0].is_some() && masks.0[2].is_some() && masks.0[3].is_none());
        let mut sprite = Sprite {
            mapping: Mapping::Simple,
            frame: Frame {
                image: Arc::new(RgbaImage::from_pixel(1, 1, Rgba([255; 4]))),
                crop: [0, 0, 1, 1],
                nearest: [true, true],
                original_size: Vec2::ONE,
                offset: Vec2::ZERO,
            },
            // Mirrored across X. The absent quarter stays at world top right.
            world: affine(Vec2::new(-4., 0.), Vec2::new(0., 4.), Vec2::new(4., 0.)),
            min: Vec2::ZERO,
            max: Vec2::ONE,
            color: [255; 4],
        };
        let camera = PreviewCamera {
            object_id: String::new(),
            position: [2., 2., 1.],
            half_height: 2.,
            design_resolution: [4., 4.],
            visibility: u32::MAX,
            clear: [0; 4],
            viewport: [0., 0., 1., 1.],
            near: 0.,
            far: 10.,
            view: Mat4::from_translation(glam::Vec3::new(-2., -2., -1.)),
        };
        masks.apply(3, &mut sprite).unwrap();
        assert!(matches!(sprite.mapping, Mapping::Simple));
        masks.apply(0, &mut sprite).unwrap();
        let (pixels, limited) = raster::render(&camera, [&sprite], 4, 4);
        assert!(!limited);
        for (x, y, p) in pixels.enumerate_pixels() {
            assert_eq!(p[3] != 0, x < 2 || y >= 2, "unexpected mask at {x},{y}");
        }
    }

    #[test]
    fn weighted_clipping_rejects_bad_bones_and_unbounded_work() {
        let mut data = skeleton();
        let mask = &mut data["skins"][0]["attachments"]["mask"]["clip"];
        mask["vertices"] = json!([1, 0, 0, 0, 1, 1, 0, 4, 0, 1, 1, 0, 0, 4, 1]);
        mask["vertexCount"] = json!(3);
        let order = &[1, 2, 0, 3];
        let masks = Masks::extract(&mut data.clone(), "default", order).unwrap();
        assert_eq!(masks.0[0].as_ref().unwrap()[0], Vec2::X);
        data["skins"][0]["attachments"]["mask"]["clip"]["vertices"][1] = json!(123);
        assert!(Masks::extract(&mut data, "default", order).is_err());
        data["skins"][0]["attachments"]["mask"]["clip"]["vertexCount"] = json!(129);
        assert!(Masks::extract(&mut data, "default", order).is_err());
    }
}
