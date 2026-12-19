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
fn external_preview_spine_weighted_mesh_requires_affine_setup() {
    let mut attachment = json!({
        "uvs": [0,0,1,0,1,1,0,1],
        "vertices": [1,0,0,1,1, 1,1,0,1,1, 1,1,0,0,1, 1,0,0,0,1]
    });
    let bones = [Mat4::IDENTITY, Mat4::from_translation(Vec3::X * 2.0)];
    let matrix = mesh::setup_quad(&attachment, Mat4::IDENTITY, &bones).unwrap();
    assert_eq!(
        matrix.transform_point3(Vec3::new(1.0, 1.0, 0.0)),
        Vec3::new(2.0, 1.0, 0.0)
    );
    attachment["vertices"][2] = json!(1);
    assert!(mesh::setup_quad(&attachment, Mat4::IDENTITY, &bones).is_none());
    attachment["vertices"][1] = json!(999);
    assert!(mesh::setup_quad(&attachment, Mat4::IDENTITY, &bones).is_none());
}
