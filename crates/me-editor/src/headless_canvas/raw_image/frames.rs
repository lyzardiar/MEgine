//! RawImage Game readbacks and Scene RectTool measurements.
use super::*;
use crate::headless_canvas::authoring_input::game_frame;
use me_ui::UiRect;
use serde_json::{Value, json};

pub(super) fn selection(editor: &mut Verification, path: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    editor.state.scene_is_2d = true;
    editor.state.show_gizmos = true;
    editor.state.rect_tool = true;
    let tree = editor.tree();
    let scene = rect(&tree, "scene_view");
    let handles: Vec<_> = tree.iter().filter(|(_, node)| node.name == "scene_view::rect_resize").map(|(_, node)| center(node.computed_rect)).collect();
    let visible = handles.iter().all(|[x,y]| scene.contains(*x,*y));
    let min = [0,1].map(|axis| handles.iter().map(|p| p[axis]).fold(f32::INFINITY, f32::min));
    let max = [0,1].map(|axis| handles.iter().map(|p| p[axis]).fold(f32::NEG_INFINITY, f32::max));
    let size = [max[0] - min[0], max[1] - min[1]];
    editor.capture_tree(&tree, None, path)?;
    Ok(json!({"handles":handles,"bounds":[min[0],min[1],size[0],size[1]],"capture":path.file_name().and_then(|name| name.to_str()),
        "passed":handles.len() == 8 && visible && size[0] > 6. && size[1] > 6.}))
}

pub(super) fn game(editor: &mut Verification, output: &Path, name: &str) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    // Match the fixture's 320×180 pixel coordinates at native resolution.
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.;
    game_frame(editor, &output.join(format!("game-{name}.png")))
}

pub(super) fn changed(a: &image::RgbaImage, b: &image::RgbaImage, [x, y, w, h]: [u32;4]) -> usize {
    (y..y+h).flat_map(|y| (x..x+w).map(move |x| (x, y))).filter(|&(x,y)| a.get_pixel(x,y) != b.get_pixel(x,y)).count()
}

const GAME_POINTS: [[u32;2];4] = [[56,48],[88,48],[56,80],[88,80]];
pub(super) const RAW_REGION: [u32;4] = [40,32,64,64];

pub(super) fn verify_play(editor: &mut Verification, output: &Path, before: Option<image::RgbaImage>, starting: Option<image::RgbaImage>, runtime: Option<image::RgbaImage>) -> Result<Value, Box<dyn std::error::Error>> {
    let (Some(before), Some(starting), Some(runtime)) = (before, starting, runtime) else { return Ok(Value::Null); };
    let stopped = game(editor, output, "after-stop")?;
    let start_diff = changed(&before, &starting, RAW_REGION);
    let runtime_diff = changed(&before, &runtime, RAW_REGION);
    let stop_diff = changed(&before, &stopped, RAW_REGION);
    Ok(json!({"start_diff":start_diff,"runtime_diff":runtime_diff,"stop_diff":stop_diff,"region":RAW_REGION,
        "passed":start_diff == 0 && runtime_diff > 0 && stop_diff == 0}))
}

pub(super) fn verify_prefab(editor: &mut Verification, output: &Path, before: Option<image::RgbaImage>) -> Result<Value, Box<dyn std::error::Error>> {
    let Some(before) = before else { return Ok(Value::Null); };
    let after = game(editor, output, "prefab-after-revert")?;
    let override_diff = changed(&before, &after, [120,32,64,64]);
    let sibling_diff = changed(&before, &after, RAW_REGION);
    Ok(json!({"override_diff":override_diff,"sibling_diff":sibling_diff,"passed":override_diff > 0 && sibling_diff == 0}))
}

pub(super) fn points(image: &image::RgbaImage) -> [[u8;4];4] {
    GAME_POINTS.map(|[x,y]| image.get_pixel(x,y).0)
}

fn colors(image: &image::RgbaImage) -> usize {
    let [x, y, w, h] = RAW_REGION;
    (y..y+h).flat_map(|y| (x..x+w).map(move |x| image.get_pixel(x,y).0)).collect::<std::collections::BTreeSet<_>>().len()
}

fn checker(image: &image::RgbaImage) -> bool {
    colors(image) > 1 && (36..92).step_by(4).any(|y| (44..100).step_by(4).any(|x| {
        let [r,g,b,_] = image.get_pixel(x,y).0;
        r > g && b > g
    }))
}

fn same_frame(editor: &mut Verification, output: &Path, stage: &str, expected: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let tree = editor.tree();
    let slot = rect(&tree, "game_view");
    let texture = super::inspector::painted_text(editor, &tree, "RawImageTexturePick::lbl", Some(expected));
    let file = format!("same-frame-{stage}.png");
    let image = editor.capture_tree(&tree, None, &output.join(&file))?;
    let points = GAME_POINTS.map(|[x,y]| {
        let UiRect { x: left, y: top, width, height } = slot;
        let point = [(left + width * x as f32 / 320.).floor() as u32, (top + height * y as f32 / 180.).floor() as u32];
        json!({"position":point,"rgba":image.get_pixel(point[0],point[1]).0})
    });
    Ok(json!({"capture":file,"game_bounds":bounds(slot),"game_samples":points,"inspector":texture}))
}

pub(super) fn states(editor: &Verification, project: &Path, output: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    let mut probe = Verification::with_gpu(project, editor.dimensions, editor.gpu.clone());
    let mut evidence = serde_json::Map::new();
    let missing_path = project.join("assets/scenes/missing.mscene.ron");
    let mut missing = load_scene_ron(&missing_path)?;
    let long_path = "assets/UI/Production/Canvas/RawImage/Archive/LongReferences/ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_missing_texture.png";
    missing.entities.iter_mut().find(|record| record.name == "Raw").unwrap().ui_raw_image.as_mut().unwrap().texture.path = long_path.into();
    let long_scene = output.join("missing-long.mscene.ron");
    save_scene_ron(&long_scene, &missing)?;

    for (case, expected) in [("none","None"),("local","raw-image.png"),("missing-long","Missing Texture"),("wrong-type","Unsupported Texture"),("bad-uv","raw-image.png")] {
        let path = if case == "missing-long" { long_scene.clone() } else { project.join(format!("assets/scenes/{case}.mscene.ron")) };
        probe.state.open_scene_document(&path, &mut probe.app)?;
        let folder = output.join(case);
        fs::create_dir_all(&folder)?;
        set_inspector_width(&mut probe, 360.);
        select(&mut probe, "Raw");
        let layout_wide = super::inspector::layout(&mut probe, &folder, 360., expected)?;
        set_inspector_width(&mut probe, 200.);
        let entity = select(&mut probe, "Raw");
        let layout = super::inspector::layout(&mut probe, &folder, 200., expected)?;
        let frame = game(&mut probe, &folder, "before")?;
        let mut result = json!({"layout":layout,"layout_360":layout_wide,"game_samples":points(&frame),"region_colors":colors(&frame)});
        match case {
            "none" => {
                result["passed"] = json!(colors(&frame) == 1 && points(&frame).into_iter().all(|actual| pixel_matches(actual,[71,137,99,255])));
            }
            "local" => result["passed"] = json!(points(&frame) == [[0,255,0,255],[0,0,255,255],[0,255,255,255],[255,255,255,255]]),
            "wrong-type" => result["passed"] = json!(checker(&frame)),
            "missing-long" => {
                let reference: String = layout["text"].as_array().unwrap().iter().filter(|line| {
                    line["id"].as_str().is_some_and(|id| id.starts_with("RawImageTextureReference"))
                }).filter_map(|line| line["text"].as_str()).collect();
                result["passed"] = json!(checker(&frame) && reference == long_path);
                let before = raw(&probe, entity).clone();
                probe.state.dock.focus_or_open_tab(me_ui::DockTab::new("game_view","Game",true), &["scene_view"]);
                probe.state.game_aspect = crate::theme_ext::GameAspect::Ratio16x9;
                position_control(&mut probe, "RawImageTexturePick");
                let previous = same_frame(&mut probe, &folder, "missing", expected)?;
                let source = project.join("assets/raw-image.png");
                let depth = history_depth(&probe);
                assert!(crate::inspector_raw_image::drop_asset(&mut probe.state, &mut probe.app, "RawImageTexturePick", &source));
                let rebound = same_frame(&mut probe, &folder, "rebound", "raw-image.png")?;
                let after = raw(&probe, entity);
                assert_eq!(after, &UiRawImage {texture:texture_ref(project,"assets/raw-image.png")?, ..before});
                assert_eq!(history_depth(&probe), (depth.0+1,0));
                let restored = game(&mut probe, &folder, "rebound")?;
                let samples = points(&restored);
                let sample_match = samples.into_iter().enumerate().all(|(index, sample)| {
                    let observed = &rebound["game_samples"][index]["rgba"];
                    sample.into_iter().enumerate().all(|(ch, expected)| (observed[ch].as_u64().unwrap() as u8).abs_diff(expected) <= 1)
                });
                let changed = points(&frame) != samples && previous["game_samples"][0]["rgba"] != rebound["game_samples"][0]["rgba"];
                result["same_frame"] = json!({"before":previous,"after":rebound,"reference":long_path,"restored_samples":samples,
                    "passed":sample_match && changed && pixel_matches(samples[3],[71,137,99,255])});
            }
            "bad-uv" => {
                assert!(find_named_rect(&probe.tree(),"RawImageInvalidUv").is_some());
                position_control(&mut probe,"RawImageResetUv");
                click(&mut probe,"RawImageResetUv");
                assert_eq!(raw(&probe,entity).uv_rect, [0.,0.,1.,1.]);
                assert!(find_named_rect(&probe.tree(),"RawImageInvalidUv").is_none());
                let fixed = game(&mut probe,&folder,"fixed")?;
                result["passed"] = json!(colors(&frame) == 16 && frame == fixed);
                result["fixed_game_samples"] = json!(points(&fixed));
            }
            _ => unreachable!(),
        }
        evidence.insert(case.into(), result);
    }
    evidence.insert("long-name".into(), long_name(editor, project, output)?);
    Ok(Value::Object(evidence))
}

fn pixel_matches(actual: [u8;4], expected: [u8;4]) -> bool {
    actual.into_iter().zip(expected).all(|(a,b)| a.abs_diff(b) <= 1)
}

fn long_name(editor: &Verification, project: &Path, output: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    let fixture = output.join("long-name");
    fs::create_dir_all(fixture.join("assets"))?;
    let relative = "assets/ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_raw-image.png";
    let texture = fixture.join(relative);
    let source = project.join("assets/raw-image.png");
    fs::copy(&source, &texture)?;
    fs::copy(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&texture))?;
    let mut document = load_scene_ron(&project.join("assets/scenes/full.mscene.ron"))?;
    document.entities.iter_mut().find(|record| record.name == "Raw").unwrap().ui_raw_image.as_mut().unwrap().texture = texture_ref(&fixture, relative)?;
    let path = fixture.join("long-name.mscene.ron");
    save_scene_ron(&path, &document)?;
    let mut probe = Verification::with_gpu(&fixture, editor.dimensions, editor.gpu.clone());
    probe.state.open_scene_document(&path, &mut probe.app)?;
    set_inspector_width(&mut probe, 200.);
    select(&mut probe, "Raw");
    super::inspector::long_reference(&mut probe, &fixture, relative)
}
