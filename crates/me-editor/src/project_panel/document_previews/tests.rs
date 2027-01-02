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
    fs::write(&path, format!("(schema_version:114, name:\"Preview\", entities:[{}])", nodes.join(","))).unwrap();
    path
}

#[test]
fn preview_guid_follows_a_move_but_not_an_ambiguous_or_replaced_sidecar() {
    let project = stage();
    let root = project.path();
    let old = "assets/old.png";
    let actual = root.join("assets/current.png");
    let meta = AssetMeta::for_path(old, ImporterKind::Sprite);
    RgbaImage::from_pixel(8, 8, Rgba([0, 187, 40, 255])).save(&actual).unwrap();
    RgbaImage::from_pixel(8, 8, Rgba([230, 0, 0, 255])).save(root.join(old)).unwrap();
    meta.write(&actual).unwrap();
    let id = ron::to_string(&meta.guid).unwrap();
    let path = write_scene(root, "moved.mscene.ron", &[
        node(1, None, &format!("sprite:Some((sprite_guid:Some({id}),sprite_path:\"{old}\")),"))
    ]);
    let mut state = crate::state::EditorState::for_project(root.to_owned(), root.join("assets"));
    let render = |s: &crate::state::EditorState| decode_indexed(root, &path, 64, Some(&s.asset_refresh.preview_paths), || false);
    let (picture, deps) = render(&state);
    assert!(picture.unwrap().pixels().any(|p| p[1] > 140 && p[0] == 0));
    assert!(!deps.changed(root));
    meta.write(&root.join(old)).unwrap();
    state.refresh_assets();
    assert!(render(&state).0.is_none());
    fs::remove_file(AssetMeta::sidecar_path(&root.join(old))).unwrap();
    state.refresh_assets();
    assert!(render(&state).0.is_some());
    AssetMeta::for_path("assets/other.png", ImporterKind::Sprite).write(&actual).unwrap();
    assert!(deps.changed(root));
    assert!(render(&state).0.is_none());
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
fn canvas_preview_composes_pivot_rotation_and_signed_scale_in_ron_and_binary() {
    let project = stage();
    let root = project.path();
    let relative = "assets/canvas-mirror.png";
    let red = Rgba([246, 0, 0, 255]);
    let green = Rgba([0, 202, 38, 255]);
    RgbaImage::from_fn(16, 8, |x, _| if x < 8 { red } else { green })
        .save(root.join(relative)).unwrap();

    let canvas = node(1, None,
        "rect_transform:Some((rotation_degrees:33.0)),\
         ui_canvas:Some((render_mode:ScreenSpaceOverlay,reference_resolution:(128.0,128.0),pixel_perfect:false)),")
        .replace("scale:(1.0,1.0,1.0)", "scale:(9.0,-7.0,1.0)");
    let parent = node(2, Some(1),
        "rect_transform:Some((pivot:(0.25,0.75),size_delta:(40.0,32.0),rotation_degrees:90.0)),")
        .replace("scale:(1.0,1.0,1.0)", "scale:(-2.0,0.5,3.0)");
    let child = node(3, Some(2), &format!(
        "rect_transform:Some((anchor_min:(0.0,0.0),anchor_max:(0.0,0.0),pivot:(0.25,0.25),\
         anchored_position:(21.0,29.0),size_delta:(12.0,16.0),rotation_degrees:90.0)),\
         ui_image:Some((sprite_path:\"{relative}\")),"
    )).replace("scale:(1.0,1.0,1.0)", "scale:(1.5,2.0,0.0)");

    let (ron, bin) = binary_pair(root, "Mirrored.mscene.ron", &[canvas, parent, child]);
    let expected = decode(root, &ron, 128, || false).0.unwrap();
    assert_eq!(decode(root, &bin, 128, || false).0.as_ref(), Some(&expected));
    assert_eq!(expected.dimensions(), (128, 128));
    // With both pivot translations applied, the quad covers x=54.75..63.75
    // and y=26..90 in Canvas space, with the texture mirrored in x.
    assert_eq!(expected[(56, 70)], green);
    assert_eq!(expected[(62, 70)], red);
    for p in [(54, 70), (64, 70), (60, 37), (60, 102)] {
        assert_eq!(expected[p], Rgba([0; 4]));
    }
}

#[test]
fn collapsed_canvas_geometry_does_not_load_textures_or_change_prefab_framing() {
    let project = stage();
    let root = project.path();
    let background = node(1, None,
        "rect_transform:Some((size_delta:(64.0,32.0))),ui_image:Some((color:(0.0,0.5,0.0,1.0))),");
    let empty_rect = "rect_transform:Some((size_delta:(0.0,1000.0))),";
    let missing_image = "ui_image:Some((sprite_path:\"assets/missing.png\")),";
    let visible_child = node(3, Some(2),
        "rect_transform:Some((size_delta:(8.0,8.0))),ui_image:Some((color:(0.0,0.0,1.0,1.0))),");
    let baseline = write_scene(root, "Visible.prefab.ron", &[
        background.clone(), node(2, Some(1), empty_rect), visible_child.clone(),
    ]);
    let expected = decode(root, &baseline, 128, || false).0.unwrap();
    assert_eq!(expected[(64, 32)], Rgba([0, 0, 255, 255]));

    let collapsed_parent = node(4, Some(1),
        "rect_transform:Some((anchored_position:(400.0,100.0),rotation_degrees:31.0)),")
        .replace("scale:(1.0,1.0,1.0)", "scale:(0.0,-5.0,1.0)");
    let collapsed_child = node(5, Some(4), &format!(
        "rect_transform:Some((size_delta:(200.0,160.0),rotation_degrees:67.0)),{missing_image}"
    ));
    let path = write_scene(root, "Collapsed.prefab.ron", &[
        background, node(2, Some(1), &format!("{empty_rect}{missing_image}")),
        visible_child, collapsed_parent, collapsed_child,
    ]);
    let (actual, deps) = decode(root, &path, 128, || false);
    assert_eq!(actual, Some(expected));
    RgbaImage::from_pixel(8, 8, Rgba([255, 0, 0, 255])).save(root.join("assets/missing.png")).unwrap();
    assert!(!deps.changed(root));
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

const OPAQUE_CUBE: &str = "mesh:Some((mesh_id:0,base_color:(1.0,0.1,0.05,1.0),metallic:0.0,roughness:0.5,emissive:(0.0,0.0,0.0),shading_model:0)),";

#[test]
fn document_mesh_depth_transform_and_hierarchy_preserve_authored_geometry() {
    let project = stage();
    let root = project.path();
    let camera = node(1, None,
        "camera:Some((projection:Perspective,fov_y_degrees:60.0,near:0.01,far:100.0,clear_color:(0.0,0.0,0.0,1.0),active:true,)),");
    let farther = node(2, None, &OPAQUE_CUBE.replace("(1.0,0.1,0.05,1.0)", "(0.1,0.25,1.0,1.0)"));
    let parent = node(3, None, "").replace(
        "translation:(0.0,0.0,0.0)", "translation:(0.25,0.0,1.5)");
    let nearer = node(4, Some(3), OPAQUE_CUBE);
    let baseline = write_scene(root, "Overlap.mscene.ron", &[camera.clone(), farther.clone(), parent.clone(), nearer.clone()]);
    let (pixels, _) = decode(root, &baseline, 64, || false);
    let pixels = pixels.expect("real projected meshes");
    let middle = pixels.get_pixel(32, 32);
    assert!(middle[3] > 240 && middle[0] > middle[2].saturating_add(70), "nearer inherited red Cube is in front: {middle:?}");
    assert!(pixels.pixels().any(|p| p[3] > 240 && p[2] > p[0].saturating_add(70)), "the uncovered far Cube remains visible");

    let hidden_parent = node(5, None, "active:false,");
    let hidden_child = node(6, Some(5), &OPAQUE_CUBE.replace("mesh_id:0", "mesh_id:9012"));
    let disabled = node(7, None, &OPAQUE_CUBE.replace("mesh_id:0", "mesh_id:999,enabled:false"));
    let shadows_only = node(8, None, &OPAQUE_CUBE.replace("mesh_id:0", "mesh_id:999,cast_shadows:3"));
    let dirty = write_scene(root, "OverlapHidden.mscene.ron", &[
        camera, nearer, parent, farther, hidden_parent, hidden_child, disabled, shadows_only,
    ]);
    assert_eq!(decode(root, &dirty, 64, || false).0, Some(pixels));
}

#[test]
fn document_mesh_prefab_honors_rotation_and_single_sided_winding() {
    let project = stage();
    let root = project.path();
    let quad = OPAQUE_CUBE.replace("mesh_id:0", "mesh_id:5");
    let front = node(1, None, &quad);
    let back = front.replace("rotation:(0.0,0.0,0.0,1.0)", "rotation:(0.0,1.0,0.0,0.0)");
    let middle = write_scene(root, "Front.prefab.ron", &[front]);
    assert!(decode(root, &middle, 64, || false).0.is_some());
    let hidden = write_scene(root, "Back.prefab.ron", &[back.clone()]);
    assert!(decode(root, &hidden, 64, || false).0.is_none());
    let two_sided = write_scene(root, "TwoSided.prefab.ron", &[back.replace("mesh_id:5", "mesh_id:5,double_sided:true")]);
    assert!(decode(root, &two_sided, 64, || false).0.is_some());
}

#[test]
fn document_mesh_rejects_unsupported_content_and_bounds_work() {
    let project = stage();
    let root = project.path();
    let cube = node(1, None, OPAQUE_CUBE);
    let unsupported = [
        node(2, None, &OPAQUE_CUBE.replace("mesh_id:0", "mesh_id:100")),
        node(2, None, &OPAQUE_CUBE.replace("mesh_id:0", "mesh_id:0,albedo_tex:2")),
        node(2, None, "sprite:Some(()),"),
        node(2, None, "ui_image:Some((color:(1.0,0.0,0.0,1.0))),"),
        node(2, None, "animator_controller:Some(()),"),
        node(2, None, "scripts:[()],"),
    ];
    for (index, unsupported) in unsupported.into_iter().enumerate() {
        let path = write_scene(root, &format!("Unsupported{index}.prefab.ron"), &[cube.clone(), unsupported]);
        assert!(decode(root, &path, 64, || false).0.is_none(), "unsupported case {index} must not produce a partial thumbnail");
    }
    let many = (1..=17).map(|id| node(id, None, OPAQUE_CUBE)).collect::<Vec<_>>();
    let path = write_scene(root, "TooMany.prefab.ron", &many);
    assert!(decode(root, &path, 64, || false).0.is_none());

    let path = write_scene(root, "BeforeCancel.prefab.ron", &[cube]);
    assert!(decode(root, &path, 128, || false).0.is_some());
    let checks = std::cell::Cell::new(0);
    assert!(decode(root, &path, 128, || {
        checks.set(checks.get() + 1);
        checks.get() > 7
    }).0.is_none());
}

fn binary_fixture(nodes: &[String]) -> me_scene::SceneAsset {
    let records = nodes.iter().map(|node| {
        format!(r#"(name:"Preview Node",tag:"Untagged",{}"#, &node[1..])
    }).collect::<Vec<_>>().join(",");
    ron::from_str(&format!(
        r#"(schema_version:{},name:"Binary Preview",entities:[{records}])"#,
        me_scene::SCENE_SCHEMA_VERSION,
    )).unwrap()
}

fn binary_pair(project: &Path, source: &str, nodes: &[String]) -> (std::path::PathBuf, std::path::PathBuf) {
    let path = project.join("assets").join(source);
    let scene = binary_fixture(nodes);
    fs::write(&path, ron::to_string(&scene).unwrap()).unwrap();
    let binary = path.with_extension("bin");
    fs::write(&binary, me_scene::format::encode_scene_bin(&scene).unwrap()).unwrap();
    (path, binary)
}

#[test]
fn document_binary_preview_matches_ron_for_sprite_canvas_and_builtin_mesh() {
    let project = stage();
    let root = project.path();
    let relative = "assets/binary-test.png";
    RgbaImage::from_pixel(12, 8, Rgba([21, 198, 64, 255])).save(root.join(relative)).unwrap();
    let (ron, bin) = binary_pair(root, "TwoD.mscene.ron", &[
        node(1, None, "camera:Some((projection:Orthographic,orthographic_size:5.0,clear_flags:SolidColor,            fov_y_degrees:60.0,near:0.01,far:100.0,clear_color:(0.0,0.0,0.0,1.0),active:true,)),")
            .replace("translation:(0.0,0.0,0.0)", "translation:(0.0,0.0,10.0)"),
        node(2, None, &format!("sprite:Some((sprite_path:\"{relative}\",)),"))
            .replace("translation:(0.0,0.0,0.0)", "translation:(-1.5,0.0,0.0)"),
        node(3, None, "ui_canvas:Some((render_mode:ScreenSpaceOverlay,reference_resolution:(128.0,128.0),pixel_perfect:false)),"),
        node(4, Some(3), "rect_transform:Some((anchor_min:(1.0,1.0),anchor_max:(1.0,1.0),pivot:(1.0,1.0),anchored_position:(-8.0,-8.0),size_delta:(24.0,16.0))),            ui_image:Some((color:(0.0,0.0,1.0,1.0))),"),
        node(5, None, "active:false,"),
        node(6, Some(5), "sprite:Some((sprite_path:\"assets/missing.png\",)),"),
    ]);
    let ron = decode(root, &ron, 128, || false).0.unwrap();
    let (image, deps) = decode(root, &bin, 128, || false);
    assert_eq!(image.as_ref(), Some(&ron));
    assert!(ron.pixels().any(|p| p.0 == [21,198,64,255]));
    assert!(ron.pixels().any(|p| p.0 == [0,0,255,255]));
    assert!(!deps.changed(root));
    fs::remove_file(root.join(relative)).unwrap();
    assert!(deps.changed(root));
    assert!(decode(root, &bin, 128, || false).0.is_none());

    let (ron, bin) = binary_pair(root, "BuiltIn.mscene.ron", &[
        node(11, None, "camera:Some((projection:Perspective,fov_y_degrees:60.0,near:0.01,far:100.0,clear_color:(0.0,0.0,0.0,1.0),active:true,)),"),
        node(12, None, "").replace("translation:(0.0,0.0,0.0)", "translation:(0.25,0.0,1.5)"),
        node(13, Some(12), OPAQUE_CUBE),
    ]);
    let expected = decode(root, &ron, 80, || false).0.unwrap();
    assert_eq!(decode(root, &bin, 80, || false).0, Some(expected));
}

#[test]
fn document_textured_builtins_keep_ron_bin_pixels_uv_cutout_and_normal_lighting() {
    const BASE: &str = "assets/BuiltinBase.png";
    const NORMAL: &str = "assets/BuiltinNormal.png";
    let project = stage();
    let root = project.path();
    RgbaImage::from_fn(32, 16, |x, _| {
        Rgba(if x < 16 { [246, 5, 10, 255] } else { [6, 245, 9, 0] })
    }).save(root.join(BASE)).unwrap();
    RgbaImage::from_pixel(8, 8, Rgba([255, 128, 128, 255])).save(root.join(NORMAL)).unwrap();

    let camera = node(1, None, "camera:Some((projection:Perspective,fov_y_degrees:60.0,near:0.01,far:100.0,clear_color:(0.0,0.0,0.0,1.0),active:true,)),");
    let behind = node(2, None, &OPAQUE_CUBE.replace("mesh_id:0", "mesh_id:5")
        .replace("(1.0,0.1,0.05,1.0)", "(0.1,0.25,1.0,1.0)"));
    let front = |tiling: f32, offset: f32, normal_scale: Option<f32>| {
        let normal = normal_scale.map_or_else(String::new, |_| format!(",normal:Some((path:\"{NORMAL}\"))"));
        let strength = normal_scale.unwrap_or(1.0);
        node(3, None, &format!(
            r#"mesh:Some((mesh_id:5,base_color:(1.0,1.0,1.0,1.0),metallic:0.0,roughness:0.5,
                emissive:(0.0,0.0,0.0),shading_model:0,alpha_cutoff:0.5,normal_scale:{strength:.1},
                uv_tiling:({tiling:.1},1.0),uv_offset:({offset:.1},0.0))),
                mesh_textures:Some((base:Some((path:"{BASE}")){normal})),"#,
        )).replace("translation:(0.0,0.0,0.0)", "translation:(0.0,0.0,0.5)")
    };
    let render_pair = |name: &str, front: String| {
        let (ron, bin) = binary_pair(root, name, &[camera.clone(), behind.clone(), front]);
        let expected = decode(root, &ron, 64, || false).0.unwrap();
        let (actual, deps) = decode(root, &bin, 64, || false);
        assert_eq!(actual.as_ref(), Some(&expected));
        (expected, deps, ron, bin)
    };
    let red = |image: &RgbaImage, x| {
        let p = image.get_pixel(x, 32);
        assert!(p[3] > 240 && p[0] > p[2].saturating_add(70), "{x}: expected Base Map red, got {p:?}");
    };
    let blue = |image: &RgbaImage, x| {
        let p = image.get_pixel(x, 32);
        assert!(p[3] > 240 && p[2] > p[0].saturating_add(70), "{x}: expected far geometry through cutout, got {p:?}");
    };
    let (base, _, _, _) = render_pair("Textured.mscene.ron", front(1.0, 0.0, None));
    red(&base, 15);
    blue(&base, 48);
    let (offset, _, _, _) = render_pair("Offset.mscene.ron", front(1.0, 0.5, None));
    blue(&offset, 15);
    red(&offset, 48);
    let (repeat, _, _, _) = render_pair("Repeat.mscene.ron", front(2.0, 0.0, None));
    for x in [10, 39] { red(&repeat, x); }
    for x in [25, 54] { blue(&repeat, x); }
    let (lit, deps, ron, bin) = render_pair("Normal.mscene.ron", front(1.0, 0.0, Some(1.0)));
    let [r, g, b, _] = lit.get_pixel(15, 32).0;
    let [base_r, base_g, base_b, _] = base.get_pixel(15, 32).0;
    assert!(u32::from(r.abs_diff(base_r)) + u32::from(g.abs_diff(base_g)) + u32::from(b.abs_diff(base_b)) > 20);
    assert_eq!(lit.get_pixel(48, 32), base.get_pixel(48, 32));
    let (unscaled, _, _, _) = render_pair("ZeroNormalScale.mscene.ron", front(1.0, 0.0, Some(0.0)));
    assert_eq!(unscaled, base);

    let prefab = write_scene(root, "Textured.prefab.ron", &[front(1.0, 0.0, None)]);
    assert!(decode(root, &prefab, 48, || false).0.unwrap().pixels().any(|p| p[0] > p[2].saturating_add(70)));
    assert!(!deps.changed(root));
    fs::remove_file(root.join(NORMAL)).unwrap();
    assert!(deps.changed(root));
    for path in [ron, bin] { assert!(decode(root, &path, 64, || false).0.is_none()); }
}

#[test]
fn document_binary_preview_rejects_legacy_corrupt_oversize_and_deep_scenes() {
    let project = stage();
    let root = project.path();
    let path = root.join("assets/Bounded.mscene.bin");
    let mut records = vec![node(1, None, OPAQUE_CUBE)];
    let valid = me_scene::format::encode_scene_bin(&binary_fixture(&records)).unwrap();
    fs::write(&path, &valid).unwrap();
    assert!(decode(root, &path, 64, || false).0.is_some());
    assert!(decode(root, &path, 64, || true).0.is_none());
    assert!(me_scene::format::read_binary_scene_preview(&valid, 0, || false).is_err());
    let prefixed = [b"unexpected wrapper".as_slice(), &valid].concat();
    let unaligned = &prefixed[b"unexpected wrapper".len()..];
    assert!(me_scene::format::read_binary_scene_preview(unaligned, MAX_NODES, || false).is_ok());
    let mut legacy = valid.clone();
    legacy[..8].copy_from_slice(b"MSCENE03");
    let mut corrupt = valid[..8].to_vec();
    corrupt.extend_from_slice(&[0xff; 4]);
    let mut oversize = valid.clone();
    oversize.resize(MAX_DOCUMENT_BYTES as usize + 1, 0);
    let mut poisoned = valid.clone();
    poisoned[8..].fill(u8::MAX);
    for bytes in [legacy, corrupt, poisoned, oversize] {
        fs::write(&path, bytes).unwrap();
        assert!(decode(root, &path, 64, || false).0.is_none());
    }

    for id in 2..=(MAX_DEPTH + 2) as u64 { records.push(node(id, Some(id - 1), "")); }
    let deep = me_scene::format::encode_scene_bin(&binary_fixture(&records)).unwrap();
    assert!(me_scene::format::read_binary_scene_preview(&deep, MAX_NODES, || false).is_ok());
    fs::write(&path, deep).unwrap();
    assert!(decode(root, &path, 64, || false).0.is_none(), "bounded hierarchy placement rejects a valid but deep archive");
}

#[test]
fn document_binary_preview_preserves_unsupported_component_fallback() {
    let project = stage();
    let root = project.path();
    let (ron, bin) = binary_pair(root, "Mixed.mscene.ron", &[
        node(1, None, OPAQUE_CUBE),
        node(2, None, "ui_image:Some((color:(0.0,0.0,1.0,1.0))),"),
    ]);
    assert!(decode(root, &ron, 64, || false).0.is_none());
    assert!(decode(root, &bin, 64, || false).0.is_none());
}

#[test]
fn complex_canvas_preview_keeps_authored_pixels_inside_alpha_and_rect_masks() {
    let project = stage();
    let root = project.path();
    let mask = root.join("assets/mask.png");
    RgbaImage::from_fn(8, 8, |x, _| if x < 4 { Rgba([255; 4]) } else { Rgba([0; 4]) }).save(&mask).unwrap();
    let path = write_scene(root, "ComplexCanvas.mscene.ron", &[
        node(1, None, "ui_canvas:Some((reference_resolution:(128.0,128.0))),"),
        node(2, Some(1), "rect_transform:Some((size_delta:(128.0,128.0))),ui_image:Some((color:(1.0,0.0,0.0,1.0))),"),
        node(3, Some(1), "rect_transform:Some((size_delta:(48.0,48.0))),ui_image:Some((sprite_path:\"assets/mask.png\")),ui_mask:Some((show_mask_graphic:false,)),"),
        node(4, Some(3), "rect_transform:Some((size_delta:(64.0,32.0))),ui_rect_mask_2d:Some(()),"),
        node(5, Some(4), "rect_transform:Some((size_delta:(96.0,96.0))),ui_image:Some((color:(0.0,0.0,1.0,1.0))),"),
        node(6, Some(1), "rect_transform:Some(()),ui_text:Some((text:\"Raster text is optional\")),prefab_link:Some((source:(path:\"assets/ui.prefab.ron\"),instance_root_id:6,source_entity_id:4)),"),
    ]);
    let (picture, deps) = decode(root, &path, 128, || false);
    let pixels = picture.unwrap();
    let text = fs::read_to_string(&path).unwrap();
    for bad in [text.replace("assets/ui.prefab.ron", "assets/../bad.prefab.ron"),
        text.replace("instance_root_id:6", "instance_root_id:999")] {
        let bad_path = root.join("assets/Bad.mscene.ron");
        fs::write(&bad_path, bad).unwrap();
        assert!(decode(root, &bad_path, 128, || false).0.is_none());
    }
    assert_eq!(pixels[(54, 64)], Rgba([0,0,255,255]));
    for point in [(75,64), (54,44), (30,64)] { assert_eq!(pixels[point], Rgba([255,0,0,255])); }
    assert!(!deps.changed(root));
    fs::remove_file(&mask).unwrap();
    assert!(deps.changed(root));
    assert!(decode(root, &path, 128, || false).0.is_none());
}

#[test]
fn complex_prefab_isolates_root_and_rejects_background_only_or_escaped_asset() {
    let stage = stage();
    let root = stage.path();
    let base = [
        node(1, None, "rect_transform:Some((size_delta:(128.0,64.0))),ui_image:Some((color:(1.0,0.0,0.0,1.0))),"),
        node(2, Some(1), "rect_transform:Some(()),ui_text:Some((text:\"Title\")),"),
    ];
    let visible = node(3, Some(1), "rect_transform:Some((size_delta:(32.0,32.0))),ui_image:Some((color:(0.0,1.0,0.0,1.0))),");
    let mut nodes = base.to_vec();
    nodes.push(visible);
    let path = write_scene(root, "Complex.prefab.ron", &nodes);
    let image = decode(root, &path, 128, || false).0.unwrap();
    assert_eq!(image.dimensions(), (128,64));
    assert_eq!(image[(64,32)], Rgba([0,255,0,255]));

    nodes.push(node(4, Some(1), "rect_transform:Some((size_delta:(12.0,12.0))),ui_image:Some((sprite_path:\"../outside.png\")),"));
    let path = write_scene(root, "EscapedCanvas.prefab.ron", &nodes);
    assert!(decode(root, &path, 128, || false).0.is_none());

    let path = write_scene(root, "BackgroundOnly.prefab.ron", &base);
    assert!(decode(root, &path, 128, || false).0.is_none());
    let mut many = base.to_vec();
    many.extend((3..=(MAX_CANVAS_NODES as u64 + 1)).map(|id| node(id, Some(1), "")));
    let path = write_scene(root, "TooManyCanvasNodes.prefab.ron", &many);
    assert!(decode(root, &path, 128, || false).0.is_none());
}

#[test]
fn complex_canvas_stretched_prefab_uses_its_authoring_viewport_and_watches_the_sidecar() {
    let stage = stage();
    let root = stage.path();
    let path = write_scene(root,"Stretched.prefab.ron",&[
        node(1,None,"rect_transform:Some((anchor_min:(0.0,0.0),anchor_max:(1.0,1.0),size_delta:(0.0,0.0))),"),
        node(2,Some(1),"rect_transform:Some((size_delta:(32.0,32.0))),ui_image:Some((color:(0.0,1.0,0.0,1.0))),"),
        node(3,Some(1),"rect_transform:Some(()),ui_text:Some((text:\"Label\")),"),
    ]);
    let (missing, deps) = decode(root,&path,128,||false);
    assert!(missing.is_none());
    let mut meta = AssetMeta::for_path("assets/Stretched.prefab.ron",ImporterKind::Prefab);
    meta.prefab_canvas = Some([128,256]);
    meta.write(&path).unwrap();
    assert!(deps.changed(root));
    let (image,deps) = decode(root,&path,128,||false);
    let image = image.unwrap();
    assert_eq!(image.dimensions(),(64,128));
    assert_eq!(image[(32,64)],Rgba([0,255,0,255]));
    assert!(!deps.changed(root));
    meta.prefab_canvas = Some([u32::MAX,0]);
    meta.write(&path).unwrap();
    assert!(deps.changed(root));
    assert!(decode(root,&path,128,||false).0.is_none());
}

#[test]
fn complex_canvas_sliced_filled_and_group_opacity_use_real_graphics() {
    let project = stage();
    let root = project.path();
    let relative = "assets/sliced.png";
    let path = root.join(relative);
    RgbaImage::from_fn(6, 6, |x, y| if (2..4).contains(&x) && (2..4).contains(&y) {
        Rgba([0,255,0,255])
    } else { Rgba([255,0,0,255]) }).save(&path).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.sprite.border = [2.0; 4];
    meta.sprite.filter_mode = me_asset::SpriteFilterMode::Nearest;
    meta.write(&path).unwrap();
    let path = write_scene(root, "SlicedAndFilled.mscene.ron", &[
        node(1, None, "ui_canvas:Some((reference_resolution:(100.0,100.0))),"),
        node(2, Some(1), "rect_transform:Some((size_delta:(64.0,32.0),anchored_position:(0.0,20.0))),ui_image:Some((draw_mode:Sliced,sprite_path:\"assets/sliced.png\")),"),
        node(3, Some(1), "rect_transform:Some((size_delta:(32.0,16.0),anchored_position:(0.0,-20.0))),ui_canvas_group:Some((alpha:0.5)),ui_image:Some((draw_mode:Filled,fill:(method:Horizontal,origin:0,amount:0.5,clockwise:true),color:(0.0,0.0,1.0,1.0))),"),
    ]);
    let image = decode(root, &path, 100, || false).0.unwrap();
    assert_eq!(image[(18,30)], Rgba([255,0,0,255]));
    assert_eq!(image[(50,30)], Rgba([0,255,0,255]));
    assert_eq!(image[(38,70)][2], 255);
    assert!((127..=128).contains(&image[(38,70)][3]));
    assert_eq!(image[(58,70)], Rgba([0; 4]));
}

#[test]
fn complex_canvas_native_fixture_when_requested() {
    let Some(root) = std::env::var_os("MENGINE_CANVAS_THUMBNAILS_FIXTURE").map(std::path::PathBuf::from) else { return; };
    let state = crate::state::EditorState::for_project(root.clone(), root.join("assets"));
    for file in ["PairPage", "LoginPage", "LoadingPage", "NewMainpage"] {
        for relative in [format!("assets/prefabs/{file}.prefab.ron"), format!("assets/scenes/{file}.mscene.ron")] {
            let path = root.join(&relative);
            let (picture, deps) = decode_indexed(&root, &path, 128, Some(&state.asset_refresh.preview_paths), || false);
            let picture = picture.unwrap_or_else(|| panic!("No recognizable native thumbnail: {relative}"));
            assert!(!deps.changed(&root));
            let colors: std::collections::HashSet<_> = picture.pixels().filter(|pixel| pixel[3] != 0).map(|pixel| pixel.0).collect();
            assert!(colors.len() > 2, "Thumbnail contains no recognizable art: {relative}");
            println!("{relative}: {}x{}, {} colors", picture.width(), picture.height(), colors.len());
        }
    }
}
