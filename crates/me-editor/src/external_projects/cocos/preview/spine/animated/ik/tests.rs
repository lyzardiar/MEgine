use super::*;
use serde_json::json;

fn fixture() -> Value {
    json!({
        "skeleton":{"spine":"3.8.99"},
        "bones":[
            {"name":"root","x":3,"rotation":21,"scaleX":-2,"scaleY":0.5,"shearY":12},
            {"name":"upper","parent":"root","length":3},
            {"name":"lower","parent":"upper","x":3,"length":4},
            {"name":"tip","parent":"lower","x":4},
            {"name":"target","parent":"root","x":3,"y":4}
        ],
        "ik":[{"name":"leg","bones":["upper","lower"],"target":"target","stretch":true}],
        "animations":{"move":{"bones":{"target":{"translate":[{},{"time":1,"x":-3,"y":10}]}}}}
    })
}

fn pose(data: &mut Value, t: f32) -> Result<(), String> {
    let clip = Clip::parse(data, "move")?;
    clip.sample(data["bones"].as_array_mut().unwrap(), t, false)
}

fn near(bone: &Value, field: &str, expected: f32) {
    let got = number(bone, field, f32::NAN);
    assert!(
        (got - expected).abs() < 0.001,
        "{field} = {got}, expected {expected}"
    );
}

fn world(bones: &[Value]) -> Vec<Mat4> {
    let mut by_name = HashMap::new();
    bones
        .iter()
        .map(|bone| {
            let parent = bone["parent"]
                .as_str()
                .map_or(Mat4::IDENTITY, |p| by_name[p]);
            let matrix = inherited(parent, bone).unwrap();
            by_name.insert(bone["name"].as_str().unwrap(), matrix);
            matrix
        })
        .collect()
}

#[test]
fn spine_ik_both_bends_stretch_and_reseek_under_mirrored_ancestor() {
    for positive in [true, false] {
        let mut data = fixture();
        data["ik"][0]["bendPositive"] = positive.into();
        let clip = Clip::parse(&mut data, "move").unwrap();
        let bones = data["bones"].as_array_mut().unwrap();
        for (t, looping) in [
            (0., false),
            (1., false),
            (1., true),
            (0.5, false),
            (0., false),
        ] {
            clip.sample(bones, t, looping).unwrap();
            let m = world(bones);
            assert!(m[3].w_axis.distance(m[4].w_axis) < 0.001);
            if t == 0. || looping {
                near(&bones[2], "rotation", if positive { 90. } else { -90. });
                assert_eq!(number(&bones[1], "scaleX", 1.), 1.);
            } else if t == 1. {
                near(&bones[1], "scaleX", 2.);
                near(&bones[1], "rotation", 90.);
                near(&bones[2], "rotation", 0.);
            }
        }
    }
}

#[test]
fn spine_ik_mix_shortest_arc_and_single_bone_stretch_compress() {
    let mut data = fixture();
    data["ik"][0]["mix"] = json!(0.5);
    pose(&mut data, 1.).unwrap();
    near(&data["bones"][1], "rotation", 45.);
    near(&data["bones"][1], "scaleX", 1.5);
    let mut data = fixture();
    data["ik"][0] = json!({"name":"aim","bones":["upper"],"target":"target",
        "mix":0.5,"uniform":true,"stretch":true,"compress":true});
    data["bones"][1]["rotation"] = json!(270);
    data["bones"][1]["length"] = json!(10);
    let clip = Clip::parse(&mut data, "move").unwrap();
    let bones = data["bones"].as_array_mut().unwrap();
    for (t, expected) in [(0., 0.75), (1., 1.2), (0., 0.75)] {
        clip.sample(bones, t, false).unwrap();
        near(&bones[1], "scaleX", expected);
        near(&bones[1], "scaleY", expected);
        if t == 0. {
            near(&bones[1], "rotation", 341.56506);
        }
    }
}

#[test]
fn spine_ik_order_refreshes_descendants_before_another_chain_uses_them() {
    let mut data = fixture();
    data["bones"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"aim","parent":"root"}));
    data["ik"].as_array_mut().unwrap().insert(
        0,
        json!({
            "name":"follow","order":1,"bones":["aim"],"target":"tip"
        }),
    );
    pose(&mut data, 1.).unwrap();
    near(&data["bones"][5], "rotation", 90.);
}

#[test]
fn spine_ik_rejects_singular_or_unhandled_rigs_and_other_timelines() {
    for (key, value) in [
        ("target", json!("tip")),
        ("target", json!("absent")),
        ("order", json!(2)),
        ("bones", json!(["upper", "tip"])),
        ("mix", json!(2)),
        ("skin", json!(true)),
        ("stretch", json!(1)),
        ("bones", json!(["root"])),
    ] {
        let mut data = fixture();
        data["ik"][0][key] = value;
        assert!(pose(&mut data, 0.).is_err());
    }
    for scale in [0., 1e-10] {
        let mut data = fixture();
        data["bones"][0]["scaleY"] = json!(scale);
        assert!(pose(&mut data, 0.).unwrap_err().contains("Singular"));
    }
    for key in ["ik", "deform", "drawOrder", "events", "transform", "paths"] {
        let mut data = fixture();
        data["animations"]["move"][key] = json!({"something":[{}]});
        assert!(pose(&mut data, 0.).unwrap_err().contains(key));
    }
}

#[test]
#[ignore = "set MENGINE_IK_JSON and MENGINE_IK_CLIPS for a local Spine 3.8 skeleton"]
fn spine_ik_local_animated_slots() {
    let path = std::path::PathBuf::from(std::env::var_os("MENGINE_IK_JSON").unwrap());
    let data: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let source = Source::new(path.parent().unwrap(), Default::default()).unwrap();
    let text = std::fs::read_to_string(path.with_extension("atlas")).unwrap();
    let png = path.with_extension("png");
    let atlas = atlas::parse(&text, png.file_name().unwrap().to_str().unwrap()).unwrap();
    let image = Arc::new(image::open(&png).unwrap().to_rgba8());
    assert_eq!(image.dimensions(), atlas.size);
    assert!(!data["ik"].as_array().unwrap().is_empty());
    for name in std::env::var("MENGINE_IK_CLIPS").unwrap().split(',') {
        let samples = once::sample(
            &source,
            data.clone(),
            "default",
            &atlas,
            &image,
            &mut TextureCache::default(),
            name,
            30,
            Mode::ScriptComposite {
                pixels_per_unit: 0.19,
                first_only: false,
            },
        )
        .unwrap();
        assert!(samples.frames.len() > 1 && !samples.names.is_empty());
        assert!(
            samples
                .frames
                .iter()
                .all(|frame| frame.len() == samples.names.len()
                    && frame.iter().all(|s| s.world.is_finite()))
        );
        eprintln!(
            "{name} frames={} slots={} duration={}",
            samples.frames.len(),
            samples.names.len(),
            samples.duration
        );
    }
}
