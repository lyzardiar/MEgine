use super::*;
use crate::project_panel::tests::stage;
use image::{Rgba, RgbaImage};
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
use std::fs;

fn node(id: u64, parent: Option<u64>, values: &str) -> String {
    let parent = parent.map_or_else(|| "None".into(), |parent| format!("Some({parent})"));
    format!("(stable_id:{id},parent_id:{parent},translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),{values})")
}

fn write_scene(project: &Path, name: &str, nodes: &[String]) -> std::path::PathBuf {
    let path = project.join("assets").join(name);
    fs::write(&path, format!("(schema_version:42, name:\"Preview\", entities:[{}])", nodes.join(","))).unwrap();
    path
}

#[test]
fn anchored_canvas_and_sprite_sheet_use_real_authored_pixels() {
    let project = stage();
    let root = project.path();
    let relative = "assets/sheet.png";
    let texture = root.join(relative);
    RgbaImage::from_fn(32, 16, |x, _| if x < 16 { Rgba([246, 0, 0, 255]) } else { Rgba([0, 202, 38, 255]) }).save(&texture).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.sprite.pixels_per_unit = 4.0;
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 2;
    meta.sprite.slices = vec![SpriteSlice { id: 1, name: "green".into(), rect_px: [16, 0, 16, 16], pivot: None, border: None }];
    fs::write(AssetMeta::sidecar_path(&texture), ron::to_string(&meta).unwrap()).unwrap();

    let guid = ron::to_string(&meta.guid).unwrap();
    let path = write_scene(root, "Stage.mscene.ron", &[
        node(1, None, "camera:Some((projection:Orthographic, orthographic_size:5.0, clear_flags:SolidColor,\
            fov_y_degrees:60.0, near:0.01, far:100.0, clear_color:(0.0,0.0,0.0,1.0), active:true,)),")
            .replace("translation:(0.0,0.0,0.0)", "translation:(0.0,0.0,10.0)"),
        node(2, None, &format!("sprite:Some((sprite_guid:Some({guid}),sprite_path:\"{relative}\",sprite_slice_id:1)),"))
            .replace("translation:(0.0,0.0,0.0)", "translation:(-2.0,0.0,0.0)"),
        node(3, None, "ui_canvas:Some((render_mode:ScreenSpaceOverlay,reference_resolution:(128.0,128.0),pixel_perfect:false)),"),
        node(4, Some(3), "rect_transform:Some((anchor_min:(1.0,1.0),anchor_max:(1.0,1.0),pivot:(1.0,1.0),anchored_position:(-8.0,-8.0),size_delta:(24.0,16.0))),\
            ui_image:Some((color:(0.0,0.0,1.0,1.0))),"),
        node(5, Some(3), "active:false,"),
        node(6, Some(5), "rect_transform:Some((size_delta:(128.0,128.0))),ui_image:Some((color:(1.0,1.0,0.0,1.0))),"),
    ]);
    let (image, deps) = decode(root, &path, 128, || false);
    let image = image.unwrap();
    assert_eq!(image.dimensions(), (128, 128));
    assert_eq!(image[(38, 66)].0, [0, 202, 38, 255]);
    assert_eq!(image[(100, 16)].0, [0, 0, 255, 255]);
    assert_eq!(image[(2, 2)].0, [0, 0, 0, 255]);
    assert!(!image.pixels().any(|pixel| pixel[0] > 0));
    assert!(!deps.changed(root));
    fs::remove_file(AssetMeta::sidecar_path(&texture)).unwrap();
    assert!(deps.changed(root));
    let (broken, broken_deps) = decode(root, &path, 128, || false);
    assert!(broken.is_none());
    assert!(!broken_deps.changed(root));
    fs::write(AssetMeta::sidecar_path(&texture), ron::to_string(&meta).unwrap()).unwrap();
    assert!(broken_deps.changed(root));
}

#[test]
fn prefab_fits_local_content_and_inherits_activation_and_rotation() {
    let project = stage();
    let path = write_scene(project.path(), "Card.prefab.ron", &[
        node(1, None, "rect_transform:Some((size_delta:(64.0,32.0))),ui_image:Some((color:(0.0,0.5,0.0,1.0))),"),
        node(2, Some(1), "rect_transform:Some((anchor_min:(0.5,0.5),anchor_max:(0.5,0.5),size_delta:(8.0,20.0),rotation_degrees:90.0)),\
            ui_image:Some((color:(1.0,0.0,0.0,1.0))),"),
        node(3, Some(1), "active:false,"),
        node(4, Some(3), "rect_transform:Some((size_delta:(64.0,32.0))),ui_image:Some((color:(0.0,0.0,1.0,1.0))),"),
    ]);
    let image = decode(project.path(), &path, 128, || false).0.unwrap();
    let (w, h) = image.dimensions();
    assert_eq!([w, h], [128, 64]);
    assert_eq!(image[(w / 2 + 11, h / 2)].0, [255, 0, 0, 255]);
    assert_eq!(image[(w / 2, h / 2 + 11)].0, [0, 128, 0, 255]);
    assert!(!image.pixels().any(|pixel| pixel[2] != 0));
}

#[test]
fn escaped_references_and_out_of_mount_sources_have_no_preview() {
    let project = stage();
    let root = project.path();
    RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 255])).save(root.join("outside.png")).unwrap();
    for reference in ["../outside.png", "outside.png", "assets/../../outside.png"] {
        let path = write_scene(root, "Escape.prefab.ron", &[
            node(1, None, &format!("sprite:Some((sprite_path:\"{reference}\",)),"))
        ]);
        assert!(decode(root, &path, 48, || false).0.is_none());
    }
}

#[test]
fn hierarchies_with_cycles_or_excessive_depth_and_unsupported_draws_keep_icons() {
    let project = stage();
    let root = project.path();
    let path = write_scene(root, "Cycle.prefab.ron", &[
        node(1, Some(2), "sprite:Some(()),"), node(2, Some(1), ""),
    ]);
    assert!(decode(root, &path, 48, || false).0.is_none());
    let mut nodes = vec![node(1, None, "sprite:Some(()),")];
    for i in 2..=32 { nodes.push(node(i, Some(i - 1), "")); }
    let path = write_scene(root, "Deep.prefab.ron", &nodes);
    assert!(decode(root, &path, 48, || false).0.is_none());
    let path = write_scene(root, "Complex.prefab.ron", &[node(1, None, "sprite:Some(()), ui_text:Some((text:\"Real text\",)),")]);
    assert!(decode(root, &path, 48, || false).0.is_none());
}
