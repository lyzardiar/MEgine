use glam::Vec3;
use image::Rgba;
use serde_json::json;

use super::super::{PreviewCamera, raster};
use super::*;

const ATLAS: &str = "
hero.png
size: 4, 5
format: RGBA8888
filter: Nearest,Nearest
repeat: none
face
  rotate: true
  xy: 1, 1
  size: 3, 2
  orig: 6, 4
  offset: 1, 2
  index: -1
";

fn skeleton() -> Value {
    json!({
        "bones": [{"name":"root","x":0.5},{"name":"head","parent":"root","y":-1}],
        "slots": [{"name":"head","bone":"head","attachment":"eye"}],
        "skins": [{"name":"default","attachments":{"head":{"eye":{"path":"face","width":6,"height":4}}}}]
    })
}

fn setup(data: &Value, skin: &str, atlas: &atlas::Atlas<'_>, image: &Arc<RgbaImage>) -> Result<Pose, Report> {
    let mut textures = TextureCache::default();
    let mut budget = mesh::Budget::default();
    super::setup(
        data,
        skin,
        atlas,
        image,
        &mut mesh::Baker::new(&mut textures, &mut budget),
    )
}

#[test]
fn external_preview_spine_rotated_trimmed_page_preserves_pixels_and_bone_origin() {
    let atlas = atlas::parse(ATLAS, "hero.png").unwrap();
    let mut image = RgbaImage::new(4, 5);
    // Original rows 123 / 456 packed counterclockwise in the page.
    for (i, value) in [3, 6, 2, 5, 1, 4].into_iter().enumerate() {
        image.put_pixel(1 + i as u32 % 2, 1 + i as u32 / 2, Rgba([value, 0, 0, 255]));
    }
    let pose = setup(&skeleton(), "default", &atlas, &Arc::new(image)).unwrap();
    let camera = PreviewCamera {
        object_id: "test".into(),
        position: [0.0, 0.0, 1.0],
        half_height: 1.0,
        design_resolution: [3.0, 2.0],
        visibility: u32::MAX,
        clear: [0; 4],
        viewport: [0.0, 0.0, 1.0, 1.0],
        near: 0.0,
        far: 2.0,
        view: Mat4::from_translation(-Vec3::Z),
    };
    let (pixels, truncated) = raster::render(&camera, &pose.layers, 3, 2);
    assert!(!truncated);
    assert_eq!(pixels.pixels().map(|p| p[0]).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn external_preview_spine_falls_back_per_slot_and_multiplies_tints() {
    let atlas = atlas::parse(ATLAS, "hero.png").unwrap();
    let mut data = skeleton();
    data["skins"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"alt","attachments":{}}));
    data["slots"][0]["color"] = json!("80FFFF80");
    data["skins"][0]["attachments"]["head"]["eye"]["color"] = json!("ff804080");
    data["slots"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"clip","bone":"root","attachment":"clip"}));
    data["skins"][0]["attachments"]["clip"] = json!({"clip":{"type":"clipping"}});
    let pose = setup(&data, "alt", &atlas, &Arc::new(RgbaImage::new(4, 5))).unwrap();
    assert_eq!(pose.layers.len(), 1);
    assert_eq!(multiply([255, 255, 255, 128], pose.layers[0].color), [128, 128, 64, 32]);
    assert!(pose.report.message.contains("Skipped 1"));
}

#[test]
fn external_preview_spine_rejects_bad_atlases_and_cyclic_bones() {
    for text in [
        ATLAS.replace("hero.png", "../hero.png"),
        ATLAS.replace("1, 1", "4294967295, 1"),
        ATLAS.replace("1, 1", "1, 3"),
        ATLAS.replace("1, 2", "4, 2"),
        ATLAS.repeat(2),
    ] {
        assert!(atlas::parse(&text, "hero.png").is_none());
    }
    let mut data = skeleton();
    data["bones"][0]["parent"] = json!("head");
    let atlas = atlas::parse(ATLAS, "hero.png").unwrap();
    assert!(setup(&data, "default", &atlas, &Arc::new(RgbaImage::new(4, 5))).is_err());
}

#[test]
fn external_preview_spine_no_scale_preserves_rotated_parent_and_neutral_dark_tint() {
    let atlas = atlas::parse(ATLAS, "hero.png").unwrap();
    let image = Arc::new(RgbaImage::new(4, 5));
    let mut data = skeleton();
    data["bones"] = json!([
        {"name":"root","rotation":-0.52},
        {"name":"body","parent":"root","rotation":90},
        {"name":"head","parent":"body","rotation":-90,"transform":"noScale"}
    ]);
    data["slots"][0]["dark"] = json!("000000");
    let pose = setup(&data, "default", &atlas, &image).unwrap();
    assert_eq!(pose.layers.len(), 1);
    // The rotated page's vertical axis points along the original image's X.
    let axis = pose.layers[0].world.y_axis.truncate().normalize();
    let expected = Vec2::from_angle((-0.52_f32).to_radians()).extend(0.0);
    assert!(axis.distance(expected) < 1e-5);
    data["slots"][0]["dark"] = json!("112233");
    let unsupported = setup(&data, "default", &atlas, &image).unwrap();
    assert!(unsupported.layers.is_empty());
    assert!(unsupported.report.message.contains("Skipped 1"));
}

#[test]
fn external_preview_spine_no_scale_keeps_reflection_origin_and_local_scale() {
    let parent = affine(Vec2::X * 2.0, -Vec2::Y, Vec2::new(10.0, 20.0));
    let bone = json!({"transform":"noScale","x":3,"y":4,"rotation":45,"scaleX":3,"scaleY":2});
    let world = inherited(parent, &bone).unwrap();
    let axis = Vec2::new(2.0, -1.0).normalize();
    assert!(world.x_axis.truncate().distance((axis * 3.0).extend(0.0)) < 1e-5);
    assert!(world.y_axis.truncate().distance((-axis.perp() * 2.0).extend(0.0)) < 1e-5);
    assert_eq!(world.w_axis, Vec4::new(16.0, 16.0, 0.0, 1.0));
    assert!(inherited(affine(Vec2::ZERO, Vec2::Y, Vec2::ZERO), &bone).is_none());
}

#[test]
fn external_preview_spine_inherits_stretch_without_parent_rotation_or_reflection() {
    // Rotated and reflected non-uniform scale, with a shear along parent X.
    let parent = affine(2.0 * Vec2::Y, Vec2::new(3., 0.5), Vec2::new(7., 10.));
    let mut bone = json!({"transform":"noRotationOrReflection","x":1,"y":4,"scaleY":2});
    let world = inherited(parent, &bone).unwrap();
    assert!(world.x_axis.distance(3.0 * Vec4::X) < 1e-5);
    assert!(world.y_axis.distance(4.0 * Vec4::Y) < 1e-5);
    assert_eq!(world.w_axis, Vec4::new(19., 14., 0., 1.));
    let flat = inherited(affine(Vec2::ZERO, Vec2::Y, Vec2::ZERO), &bone).unwrap();
    assert!(flat.x_axis.length() < 1e-5);
    assert!(flat.y_axis.distance(2.0 * Vec4::Y) < 1e-5);

    bone["transform"] = json!("noScaleOrReflection");
    let world = inherited(parent, &bone).unwrap();
    assert!(world.x_axis.distance(Vec4::Y) < 1e-5);
    assert!(world.y_axis.distance(-2.0 * Vec4::X) < 1e-5);
    assert_eq!(world.w_axis, Vec4::new(19., 14., 0., 1.));
}

#[test]
fn external_preview_spine_weighted_mesh_uses_quad_only_for_affine_setup() {
    let mut attachment = json!({
        "uvs": [0,0,1,0,1,1,0,1],
        "vertices": [1,0,0,1,1, 1,1,0,1,1, 1,1,0,0,1, 1,0,0,0,1]
    });
    let bones = [Mat4::IDENTITY, Mat4::from_translation(Vec3::X * 2.0)];
    let points = mesh::points(&attachment, Mat4::IDENTITY, &bones).unwrap();
    let matrix = mesh::setup_quad(&points).unwrap();
    assert_eq!(
        matrix.transform_point3(Vec3::new(1.0, 1.0, 0.0)),
        Vec3::new(2.0, 1.0, 0.0)
    );
    attachment["vertices"][2] = json!(1);
    let points = mesh::points(&attachment, Mat4::IDENTITY, &bones).unwrap();
    assert!(mesh::setup_quad(&points).is_none());
    attachment["vertices"][1] = json!(999);
    assert!(mesh::points(&attachment, Mat4::IDENTITY, &bones).is_none());
}

#[test]
fn external_preview_spine_rasterizes_weighted_mesh_with_rotated_trimmed_uvs() {
    let atlas = atlas::parse(ATLAS, "hero.png").unwrap();
    let mut image = RgbaImage::new(4, 5);
    for (i, value) in [3, 6, 2, 5, 1, 4].into_iter().enumerate() {
        image.put_pixel(1 + i as u32 % 2, 1 + i as u32 / 2, Rgba([value, 0, 0, 128]));
    }
    let image = Arc::new(image);
    let mut data = skeleton();
    // The center vertex has two influences. Its weighted position (1.75, 1)
    // differs from the affine prediction (1.5, 1).
    data["bones"] = json!([{"name":"root"},{"name":"head","parent":"root","x":0.5}]);
    data["skins"][0]["attachments"]["head"]["eye"] = json!({
        "type":"mesh","path":"face",
        "uvs":[1.0/6.0,0.5,4.0/6.0,0.5,4.0/6.0,0,1.0/6.0,0,2.5/6.0,0.25],
        "vertices":[1,0,0,0,1, 1,0,3,0,1, 1,0,3,2,1, 1,0,0,2,1, 2,0,1.5,1,0.5,1,1.5,1,0.5],
        "triangles":[0,1,4, 1,2,4, 2,3,4, 0,3,4]
    });
    let pose = setup(&data, "default", &atlas, &image).unwrap();
    assert!(pose.report.message.contains("1 rasterized"));
    let sprite = &pose.layers[0];
    assert_eq!(sprite.min, Vec2::ZERO);
    assert_eq!(sprite.max, Vec2::new(3.0, 2.0));
    let pixels = &sprite.frame.image;
    assert_eq!(pixels.pixels().map(|p| p[0]).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
    assert!(pixels.pixels().all(|p| p[3] == 128));
    data["skins"][0]["attachments"]["head"]["eye"]["triangles"][11] = json!(99);
    let invalid = setup(&data, "default", &atlas, &image).unwrap();
    assert!(invalid.layers.is_empty());
    assert!(invalid.report.message.contains("Skipped 1"));
}
