use crate::gltf_skin::{cook_glb_model_bytes, valid_mesh};
use me_base::Mat4;

#[test]
fn cooks_glb_morph_targets_names_defaults_and_animation_weights() {
    let mut bin = Vec::<u8>::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut push_acc = |kind: &str, comp: u32, count: usize, data: &[u8]| -> usize {
        let offset = bin.len();
        bin.extend_from_slice(data);
        bin.resize(bin.len().next_multiple_of(4), 0);
        let view = views.len();
        views.push(serde_json::json!({"buffer": 0, "byteOffset": offset, "byteLength": data.len()}));
        let acc = accessors.len();
        accessors.push(serde_json::json!({"bufferView": view, "componentType": comp, "count": count, "type": kind}));
        acc
    };
    let to_bytes = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>();

    let pos = push_acc("VEC3", 5126, 3, &to_bytes(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    let idx = push_acc("SCALAR", 5121, 3, &[0, 1, 2]);
    let joints = push_acc("VEC4", 5121, 3, &[0; 12]);
    let weights = push_acc("VEC4", 5126, 3, &to_bytes(&[1.0, 0.0, 0.0, 0.0].repeat(3)));
    let ibm = push_acc("MAT4", 5126, 1, &to_bytes(&Mat4::IDENTITY.to_cols_array()));

    let m0_pos = push_acc("VEC3", 5126, 3, &to_bytes(&[0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
    let m0_nrm = push_acc("VEC3", 5126, 3, &to_bytes(&[0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
    let m1_pos = push_acc("VEC3", 5126, 3, &to_bytes(&[0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0]));

    let times = push_acc("SCALAR", 5126, 2, &to_bytes(&[0.0, 1.0]));
    // CubicSpline: [in0_t0, in0_t1, val0_t0, val0_t1, out0_t0, out0_t1,  in1_t0, in1_t1, val1_t0, val1_t1, out1_t0, out1_t1]
    let anim_w = push_acc(
        "SCALAR",
        5126,
        12,
        &to_bytes(&[9.0, 9.0, 0.25, 0.75, 9.0, 9.0, 9.0, 9.0, 1.0, 0.0, 9.0, 9.0]),
    );
    drop(push_acc);
    accessors[pos]["min"] = serde_json::json!([0.0, 0.0, 0.0]);
    accessors[pos]["max"] = serde_json::json!([1.0, 1.0, 0.0]);

    let doc = serde_json::json!({
        "asset": {"version": "2.0"},
        "nodes": [{"mesh": 0, "skin": 0}, {"name": "Root"}],
        "scenes": [{"nodes": [0, 1]}],
        "scene": 0,
        "skins": [{"joints": [1], "inverseBindMatrices": ibm}],
        "meshes": [{
            "weights": [0.2, 0.8],
            "extras": {"targetNames": ["Smile", "Blink"]},
            "primitives": [{
                "attributes": {"POSITION": pos, "JOINTS_0": joints, "WEIGHTS_0": weights},
                "indices": idx,
                "targets": [
                    {"POSITION": m0_pos, "NORMAL": m0_nrm},
                    {"POSITION": m1_pos}
                ]
            }]
        }],
        "animations": [{
            "name": "Face",
            "channels": [{"sampler": 0, "target": {"node": 0, "path": "weights"}}],
            "samplers": [{"input": times, "output": anim_w, "interpolation": "CUBICSPLINE"}]
        }],
        "buffers": [{"byteLength": bin.len()}],
        "bufferViews": views,
        "accessors": accessors
    });

    let mut json_bytes = serde_json::to_vec(&doc).unwrap();
    json_bytes.resize(json_bytes.len().next_multiple_of(4), b' ');
    let mut glb = b"glTF".to_vec();
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&((28 + json_bytes.len() + bin.len()) as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);

    let model = cook_glb_model_bytes(&glb, 0).unwrap();
    assert!(valid_mesh(&model.mesh));
    assert_eq!(model.morph_targets.len(), 2);
    assert_eq!(model.morph_default_weights, [0.2, 0.8]);
    assert_eq!(model.morph_targets[0].name, "Smile");
    assert_eq!(model.morph_targets[0].position_deltas[0], [0.0, 1.0, 0.0]);
    assert_eq!(model.morph_targets[0].normal_deltas[0], [0.0, 0.0, 1.0]);
    assert_eq!(model.morph_targets[1].name, "Blink");
    assert_eq!(model.morph_targets[1].position_deltas[1], [0.5, 0.0, 0.0]);
    assert_eq!(model.morph_targets[1].normal_deltas, vec![[0.0; 3]; 3]);

    let skin = model.skin.unwrap().unwrap();
    assert_eq!(skin.clips.len(), 1);
    let clip = &skin.clips[0];
    assert_eq!(clip.name, "Face");
    assert_eq!(clip.duration, 1.0);
    assert!(clip.cubic_spline_downgraded);
    assert_eq!(clip.morph_tracks.len(), 2);
    assert_eq!(clip.morph_tracks[0].target_index, 0);
    assert_eq!(clip.morph_tracks[0].weights, [0.25, 1.0]);
    assert_eq!(clip.morph_tracks[1].target_index, 1);
    assert_eq!(clip.morph_tracks[1].weights, [0.75, 0.0]);
}
