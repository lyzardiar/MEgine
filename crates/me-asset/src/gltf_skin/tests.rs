use super::*;
use crate::cooker::{CookCache, CookKey, CookedVertex, cook_gltf_mesh, cook_gltf_mesh_uncached};
use gltf::json::Value;
use me_base::Mat4;
use std::{fs, path::PathBuf};

#[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod static_preload;

struct Fixture {
    directory: PathBuf,
    document: Value,
    bytes: Vec<u8>,
    joints: usize,
    weights: [usize; 2],
    inverse_binds: usize,
}

impl Fixture {
    fn new() -> Self {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts")
            .join(format!("gltf-skin-tests-{}", crate::file::unique_name()));
        fs::create_dir_all(&directory).unwrap();
        let document = json(r#"{
            "asset":{"version":"2.0"},
            "nodes":[{"mesh":0,"skin":0},{"name":"Tip","translation":[1,0,0]},{"name":"Root","children":[1]},
                     {"translation":[5,2,0],"children":[2]},{"translation":[999,0,0],"children":[0]}],
            "scenes":[{"nodes":[3,4]}],"scene":0,
            "skins":[{"joints":[1,2],"skeleton":2}],
            "meshes":[{"primitives":[]}],"accessors":[],"bufferViews":[]
        }"#);
        let mut fixture = Self { directory, document, bytes: Vec::new(), joints: 0, weights: [0; 2], inverse_binds: 0 };
        for (i, x) in [0.0, 8.0].into_iter().enumerate() {
            let pos = fixture.floats("VEC3", 3, &[x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x, 1.0, 0.0]);
            fixture.document["accessors"][pos]["min"] = json(&format!("[{x},0,0]"));
            fixture.document["accessors"][pos]["max"] = json(&format!("[{},1,0]", x + 1.0));
            let joints_bytes = if i == 0 {
                fixture.joints = fixture.bytes.len();
                vec![1, 0, 255, 0, 0, 1, 255, 0, 0, 1, 255, 0]
            } else {
                [0u16, 1, 65535, 0, 1, 0, 65535, 0, 1, 0, 65535, 0].iter().flat_map(|n| n.to_le_bytes()).collect()
            };
            let joints = fixture.accessor("VEC4", if i == 0 { 5121 } else { 5123 }, 3, &joints_bytes);
            fixture.weights[i] = fixture.bytes.len();
            let weights = fixture.floats("VEC4", 3, &[1.0, 0.0, 0.0, 0.0].repeat(3));
            let indices = fixture.accessor("SCALAR", 5121, 3, &[2, 0, 1]);
            fixture.document["meshes"][0]["primitives"].as_array_mut().unwrap().push(json(&format!(
                r#"{{"attributes":{{"POSITION":{pos},"JOINTS_0":{joints},"WEIGHTS_0":{weights}}},"indices":{indices}}}"#)));
        }
        fixture.inverse_binds = fixture.bytes.len();
        let matrices = [
            Mat4::from_translation(me_base::Vec3::new(-6.0, -2.0, 0.0)).to_cols_array(),
            Mat4::from_translation(me_base::Vec3::new(-5.0, -2.0, 0.0)).to_cols_array(),
        ];
        let ibn = fixture.floats("MAT4", 2, matrices.as_flattened());
        fixture.document["skins"][0]["inverseBindMatrices"] = Value::from(ibn);
        fixture
    }

    fn accessor(&mut self, kind: &str, component: u32, count: usize, bytes: &[u8]) -> usize {
        let views = self.document["bufferViews"].as_array_mut().unwrap();
        let view = views.len();
        views.push(json(&format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, self.bytes.len(), bytes.len())));
        self.bytes.extend_from_slice(bytes);
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let accessors = self.document["accessors"].as_array_mut().unwrap();
        let accessor = accessors.len();
        accessors.push(json(&format!(r#"{{"bufferView":{view},"componentType":{component},"count":{count},"type":"{kind}"}}"#)));
        accessor
    }

    fn floats(&mut self, kind: &str, count: usize, values: &[f32]) -> usize {
        let bytes: Vec<_> = values.iter().flat_map(|value| value.to_le_bytes()).collect();
        self.accessor(kind, 5126, count, &bytes)
    }

    fn insert_animation(&mut self) {
        let time_t = self.floats("SCALAR", 2, &[0.0, 1.0]);
        let time_r = self.floats("SCALAR", 2, &[0.25, 1.25]);
        let time_s = self.floats("SCALAR", 2, &[0.0, 2.0]);
        let t = self.floats("VEC3", 2, &[0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        let r = self.floats("VEC4", 2, &[0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 2.0]);
        let s = self.floats("VEC3", 6, &[70.0, 1.0, 71.0, 72.0, 2.0, 73.0].into_iter().flat_map(|n| [n; 3]).collect::<Vec<_>>());
        self.document["animations"] = json(&format!(r#"[
            {{"name":"Bend","channels":[
                  {{"sampler":1,"target":{{"node":1,"path":"rotation"}}}},
                  {{"sampler":0,"target":{{"node":2,"path":"translation"}}}},
                  {{"sampler":2,"target":{{"node":1,"path":"scale"}}}}],
              "samplers":[
                  {{"input":{time_t},"output":{t},"interpolation":"STEP"}},
                  {{"input":{time_r},"output":{r},"interpolation":"LINEAR"}},
                  {{"input":{time_s},"output":{s},"interpolation":"CUBICSPLINE"}}]}},
            {{"name":"Stretch","channels":[{{"sampler":0,"target":{{"node":1,"path":"scale"}}}}],
              "samplers":[{{"input":{time_s},"output":{s},"interpolation":"CUBICSPLINE"}}]}},
            {{"name":"MeshNodeOnly","channels":[{{"sampler":0,"target":{{"node":0,"path":"translation"}}}}],
              "samplers":[{{"input":{time_t},"output":{t}}}]}}
        ]"#));
    }

    fn set_float(&mut self, offset: usize, value: f32) {
        self.bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn gltf(&mut self) -> PathBuf {
        self.document["buffers"] = json(&format!(r#"[{{"uri":"model%20data.bin","byteLength":{}}}]"#, self.bytes.len()));
        let model = self.directory.join("model.gltf");
        fs::write(&model, gltf::json::serialize::to_vec(&self.document).unwrap()).unwrap();
        fs::write(self.directory.join("model data.bin"), &self.bytes).unwrap();
        model
    }

    fn glb(&mut self) -> PathBuf {
        self.document["buffers"] = json(&format!(r#"[{{"byteLength":{}}}]"#, self.bytes.len()));
        let model = self.directory.join("model.glb");
        fs::write(&model, self.glb_bytes()).unwrap();
        model
    }

    fn glb_bytes(&self) -> Vec<u8> {
        let mut json = gltf::json::serialize::to_vec(&self.document).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut bytes = b"glTF".to_vec();
        bytes.extend_from_slice(&2u32.to_le_bytes());
        bytes.extend_from_slice(&((28 + json.len() + self.bytes.len()) as u32).to_le_bytes());
        bytes.extend_from_slice(&(json.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"JSON");
        bytes.extend_from_slice(&json);
        bytes.extend_from_slice(&(self.bytes.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"BIN\0");
        bytes.extend_from_slice(&self.bytes);
        bytes
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { fs::remove_dir_all(&self.directory).unwrap(); }
}

fn json(text: &str) -> Value {
    gltf::json::deserialize::from_str(text).unwrap()
}

fn assert_fallback(model: CookedGltfModel, code: SkinDiagnosticCode) -> SkinDiagnosticLocation {
    let issue = model.skin.unwrap().unwrap_err();
    assert_eq!(issue.code, code, "{issue}");
    assert_eq!(model.mesh.vertices.len(), 6);
    assert_eq!(model.mesh.indices, [2, 0, 1, 5, 3, 4]);
    issue.location
}

#[test]
fn legacy_static_geometry_and_cache_match_48_byte_stream() {
    let mut fixture = Fixture::new();
    fixture.document["skins"] = json("[]");
    fixture.document["nodes"][0].as_object_mut().unwrap().remove("skin");
    let path = fixture.glb();
    let old = cook_gltf_mesh_uncached(&path).unwrap();
    let model = cook_gltf_model(&path, 0).unwrap();
    assert_eq!(size_of::<CookedVertex>(), 48);
    assert_eq!(size_of::<SkinVertexData>(), 24);
    assert_eq!(std::mem::offset_of!(SkinVertexData, weights), 8);
    assert!(model.skin.is_none());
    assert!(model.warnings.is_empty());
    assert_eq!(bytemuck::cast_slice::<_, u8>(&old.vertices), bytemuck::cast_slice::<_, u8>(&model.mesh.vertices));
    assert_eq!(old.indices, model.mesh.indices);
    assert_eq!(old.aabb_min, model.mesh.aabb_min);
    assert_eq!(old.aabb_max, model.mesh.aabb_max);
    assert_eq!(old.sphere_center, model.mesh.sphere_center);
    assert_eq!(old.sphere_radius, model.mesh.sphere_radius);
    let cache = CookCache::new(fixture.directory.join("cache"), u64::MAX).unwrap();
    let old_key = CookKey::compute(&fs::read(&path).unwrap(), &[], b"gltf_mesh_v4");
    for _ in 0..2 {
        let legacy = cook_gltf_mesh(&cache, old_key, &path).unwrap();
        let v5 = cached_cook_gltf_model(&cache, &path, 0).unwrap();
        assert_eq!(legacy.indices, v5.mesh.indices);
        assert!(v5.skin.is_none());
    }
}

#[test]
fn remaps_two_primitives_and_reversed_joints_in_bind_space() {
    let mut fixture = Fixture::new();
    let model = cook_gltf_model(&fixture.glb(), 0).unwrap();
    let skin = model.skin.unwrap().unwrap();
    assert_eq!(model.mesh.indices, [2, 0, 1, 5, 3, 4]);
    assert_eq!(model.mesh.vertices[0].position, [0.0, 0.0, 0.0]);
    assert_eq!(model.mesh.vertices[3].position, [8.0, 0.0, 0.0]);
    assert_eq!(model.mesh.vertices.len(), skin.vertices.len());
    assert_eq!(skin.vertices.iter().map(|vertex| vertex.joints[0]).collect::<Vec<_>>(), [0, 1, 1, 1, 0, 0]);
    assert!(skin.vertices.iter().all(|vertex| vertex.joints[2] == 0));
    assert_eq!(skin.joints[0].name, "Root");
    assert_eq!(skin.joints[0].parent, None);
    assert_eq!(skin.joints[0].rest_pose.translation, [5.0, 2.0, 0.0]);
    assert_eq!(skin.joints[0].inverse_bind_matrix[3], [-5.0, -2.0, 0.0, 1.0]);
    assert_eq!(skin.joints[1].name, "Tip");
    assert_eq!(skin.joints[1].parent, Some(0));
    assert_eq!(skin.joints[1].rest_pose.translation, [1.0, 0.0, 0.0]);
    assert_eq!(skin.joints[1].inverse_bind_matrix[3], [-6.0, -2.0, 0.0, 1.0]);
}

#[test]
fn channels_keep_independent_times_interpolation_and_cubic_centers() {
    let mut fixture = Fixture::new();
    fixture.insert_animation();
    let model = cook_gltf_model(&fixture.glb(), 0).unwrap();
    let skin = model.skin.unwrap().unwrap();
    assert_eq!(skin.clips.len(), 2);
    let clip = &skin.clips[0];
    assert_eq!((&*clip.name, clip.duration, clip.source_animation_index), ("Bend", 2.0, 0));
    assert!(clip.cubic_spline_downgraded && skin.clips[1].cubic_spline_downgraded);
    assert_eq!(clip.tracks.len(), 2);
    let root = &clip.tracks[0];
    assert_eq!(root.joint_index, 0);
    let translation = root.translation.as_ref().unwrap();
    assert_eq!(translation.times, [0.0, 1.0]);
    assert_eq!(translation.values, [[5.0, 2.0, 0.0], [5.0, 3.0, 0.0]]);
    assert_eq!(translation.interpolation, CookedAnimInterpolation::Step);
    assert!(root.rotation.is_none());
    let tip = &clip.tracks[1];
    assert_eq!(tip.joint_index, 1);
    let rotation = tip.rotation.as_ref().unwrap();
    assert_eq!(rotation.times, [0.25, 1.25]);
    assert_eq!(rotation.interpolation, CookedAnimInterpolation::Linear);
    assert_eq!(rotation.values[0], [0.0, 0.0, 0.0, 1.0]);
    assert!((rotation.values[1][2] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
    let scale = tip.scale.as_ref().unwrap();
    assert_eq!(scale.times, [0.0, 2.0]);
    assert_eq!(scale.interpolation, CookedAnimInterpolation::Linear);
    assert_eq!(scale.values, [[1.0; 3], [2.0; 3]]);
    assert_eq!(model.warnings.len(), 1);
    assert_eq!(model.warnings[0].code, SkinDiagnosticCode::CubicSplineDowngraded);
    assert_eq!(model.warnings[0].location.channel_index, Some(2));
}

#[test]
fn folds_rotated_scaled_ancestors_into_animated_root_channels() {
    let mut fixture = Fixture::new();
    fixture.insert_animation();
    fixture.document["nodes"][3]["rotation"] = json("[0,0,0.7071068,0.7071068]");
    fixture.document["nodes"][3]["scale"] = json("[2,2,2]");
    fixture.document["animations"][0]["channels"][0]["target"]["node"] = Value::from(2);
    let skin = cook_gltf_model(&fixture.glb(), 0).unwrap().skin.unwrap().unwrap();
    let root = &skin.clips[0].tracks[0];
    let translation = root.translation.as_ref().unwrap();
    assert!((me_base::Vec3::from_array(translation.values[1]) - me_base::Vec3::new(3.0, 2.0, 0.0)).length() < 1e-5);
    let rotations = &root.rotation.as_ref().unwrap().values;
    let last = me_base::Quat::from_array(rotations[1]);
    assert!((last * me_base::Vec3::X + me_base::Vec3::X).length() < 1e-5);
    assert!((me_base::Vec3::from_array(skin.joints[0].rest_pose.scale) - me_base::Vec3::splat(2.0)).length() < 1e-5);
}

#[test]
fn reads_normalized_sparse_weights_and_rejects_invalid_sparse_indices() {
    let mut fixture = Fixture::new();
    let indices_offset = fixture.bytes.len();
    let indices = fixture.accessor("SCALAR", 5121, 3, &[0, 1, 2]);
    let values = fixture.accessor("VEC4", 5121, 3, &[192, 63, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0]);
    let index_view = &fixture.document["accessors"][indices]["bufferView"];
    let value_view = &fixture.document["accessors"][values]["bufferView"];
    let sparse = json(&format!(r#"{{"componentType":5121,"count":3,"type":"VEC4","normalized":true,"sparse":{{
        "count":3,"indices":{{"bufferView":{index_view},"componentType":5121}},"values":{{"bufferView":{value_view}}}
    }}}}"#));
    fixture.document["accessors"][2] = sparse;
    let skin = cook_gltf_model(&fixture.glb(), 0).unwrap().skin.unwrap().unwrap();
    assert!((skin.vertices[0].weights[0] - 192.0 / 255.0).abs() < 1e-6);
    assert_eq!((skin.vertices[1].joints[0], skin.vertices[1].weights[0]), (1, 1.0));
    assert_eq!((skin.vertices[2].joints[1], skin.vertices[2].weights[1]), (0, 1.0));
    fixture.bytes[indices_offset + 2] = 1;
    assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidSkinAttributes);
}

#[test]
fn validates_active_weights_and_renormalizes_tolerance_boundaries() {
    use SkinDiagnosticCode::*;
    let mut fixture = Fixture::new();
    for (weight, code) in [
        (f32::NAN, InvalidWeights), (f32::INFINITY, InvalidWeights), (-0.1, InvalidWeights),
        (1e-4, ZeroWeightSum), (0.0, ZeroWeightSum), (0.989, UnnormalizedWeights), (1.6, UnnormalizedWeights),
    ] {
        fixture.set_float(fixture.weights[1], weight);
        let location = assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), code);
        assert_eq!(location.mesh_index, Some(0));
        assert_eq!(location.primitive_index, Some(1));
        assert_eq!(location.vertex_index, Some(3));
    }
    for weight in [0.99, 1.005, 1.01] {
        fixture.set_float(fixture.weights[1], weight);
        let skin = cook_gltf_model(&fixture.glb(), 0).unwrap().skin.unwrap().unwrap();
        assert_eq!(skin.vertices[3].weights, [1.0, 0.0, 0.0, 0.0]);
    }
    fixture.bytes[fixture.joints] = 255;
    let location = assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), JointIndexOutOfRange);
    assert_eq!(location.vertex_index, Some(0));
    assert_eq!(location.joint_index, Some(255));
    assert_eq!(location.influence_slot, Some(0));
}

#[test]
fn truncates_and_normalizes_extra_weight_sets_once() {
    let mut fixture = Fixture::new();
    for i in 0..2 {
        let attributes = &mut fixture.document["meshes"][0]["primitives"][i]["attributes"];
        attributes["JOINTS_1"] = attributes["JOINTS_0"].clone();
        let discarded = fixture.floats("VEC4", 3, &[0.25, 0.0, 0.0, 0.0].repeat(3));
        fixture.document["meshes"][0]["primitives"][i]["attributes"]["WEIGHTS_1"] = Value::from(discarded);
        for vertex in 0..3 {
            fixture.set_float(fixture.weights[i] + vertex * 16, 0.5);
            fixture.set_float(fixture.weights[i] + vertex * 16 + 4, 0.25);
        }
    }
    let model = cook_gltf_model(&fixture.glb(), 0).unwrap();
    assert_eq!(model.warnings.len(), 1);
    assert_eq!(model.warnings[0].code, SkinDiagnosticCode::ExtraInfluencesTruncated);
    let skin = model.skin.unwrap().unwrap();
    assert!(skin.vertices.iter().all(|vertex| vertex.weights == [2.0 / 3.0, 1.0 / 3.0, 0.0, 0.0]));
}

#[test]
fn validates_inverse_bind_accessor_and_defaults_absent_matrices() {
    let mut fixture = Fixture::new();
    fixture.set_float(fixture.inverse_binds + 64, f32::INFINITY);
    let location = assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidInverseBindMatrix);
    assert_eq!(location.joint_index, Some(1));
    let accessor = fixture.document["skins"][0]["inverseBindMatrices"].as_u64().unwrap() as usize;
    fixture.document["accessors"][accessor]["count"] = Value::from(1);
    assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidInverseBindMatrix);
    fixture.document["skins"][0]["inverseBindMatrices"] = Value::from(999);
    assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidInverseBindMatrix);
    fixture.document["skins"][0].as_object_mut().unwrap().remove("inverseBindMatrices");
    let skin = cook_gltf_model(&fixture.glb(), 0).unwrap().skin.unwrap().unwrap();
    assert!(skin.joints.iter().all(|joint| joint.inverse_bind_matrix == Mat4::IDENTITY.to_cols_array_2d()));
}

#[test]
fn rejects_cycles_multiple_parents_duplicates_and_empty_skeletons() {
    let mut fixture = Fixture::new();
    fixture.document["nodes"][1]["children"] = json("[3]");
    assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidSkeleton);
    fixture.document["nodes"][1].as_object_mut().unwrap().remove("children");
    fixture.document["nodes"][4]["children"] = json("[0,1]");
    assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidSkeleton);
    fixture.document["nodes"][4]["children"] = json("[0]");
    for joints in ["[2,2]", "[1,999]", "[]"] {
        fixture.document["skins"][0]["joints"] = json(joints);
        assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidSkeleton);
    }
}

#[test]
fn sorts_each_topology_level_by_source_slot_and_caps_joint_count() {
    let mut fixture = Fixture::new();
    fixture.document["skins"][0].as_object_mut().unwrap().remove("inverseBindMatrices");
    let nodes = fixture.document["nodes"].as_array_mut().unwrap();
    nodes.extend((5..260).map(|index| json(&format!(r#"{{"name":"N{index}"}}"#))));
    fixture.document["nodes"][2]["children"] = Value::Array([1].into_iter().chain(5..259).map(Value::from).collect());
    let joints: Vec<_> = (5..259).rev().chain([1, 2]).map(Value::from).collect();
    fixture.document["skins"][0]["joints"] = Value::Array(joints);
    let model = cook_gltf_model(&fixture.glb(), 0).unwrap();
    let skin = model.skin.unwrap().unwrap();
    assert_eq!(skin.joints.len(), 256);
    assert_eq!((&*skin.joints[0].name, &*skin.joints[1].name, &*skin.joints[255].name), ("Root", "N258", "Tip"));
    assert!(skin.joints[1..].iter().all(|joint| joint.parent == Some(0)));
    fixture.document["skins"][0]["joints"].as_array_mut().unwrap().push(Value::from(259));
    assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::JointLimitExceeded);
}

#[test]
fn selects_skin_meshes_with_geometry_for_an_invalid_selection() {
    let mut fixture = Fixture::new();
    let second = fixture.document["meshes"][0]["primitives"].as_array_mut().unwrap().pop().unwrap();
    fixture.document["meshes"].as_array_mut().unwrap().push(json(r#"{"primitives":[]}"#));
    fixture.document["meshes"][1]["primitives"] = Value::Array(vec![second]);
    let second_skin = fixture.document["skins"][0].clone();
    fixture.document["skins"].as_array_mut().unwrap().push(second_skin);
    fixture.document["nodes"].as_array_mut().unwrap().push(json(r#"{"mesh":1,"skin":1}"#));
    let path = fixture.glb();
    let cache_root = fixture.directory.join("cache");
    let cache = CookCache::new(&cache_root, u64::MAX).unwrap();
    for (skin_index, x) in [(0, 0.0), (1, 8.0)] {
        let model = cached_cook_gltf_model(&cache, &path, skin_index).unwrap();
        assert_eq!(model.mesh.vertices.len(), 3);
        assert_eq!(model.mesh.vertices[0].position, [x, 0.0, 0.0]);
        assert_eq!(model.skin.unwrap().unwrap().vertices.len(), 3);
    }
    assert_eq!(cache_files(&cache_root).len(), 2);
    let location = assert_fallback(cook_gltf_model(&path, 2).unwrap(), SkinDiagnosticCode::InvalidSkeleton);
    assert_eq!(location.skin_index, 2);
}

#[test]
fn distinguishes_invalid_skin_attributes_and_animation_from_invalid_geometry() {
    let mut fixture = Fixture::new();
    fixture.document["meshes"][0]["primitives"][1]["attributes"]["JOINTS_0"] = Value::from(999);
    assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidSkinAttributes);
    fixture.document["meshes"][0]["primitives"][1]["attributes"]["JOINTS_0"] = Value::from(5);
    fixture.insert_animation();
    fixture.document["animations"][0]["channels"][0]["sampler"] = Value::from(999);
    let location = assert_fallback(cook_gltf_model(&fixture.glb(), 0).unwrap(), SkinDiagnosticCode::InvalidAnimation);
    assert_eq!(location.animation_index, Some(0));
    fixture.document["meshes"][0]["primitives"][1]["attributes"]["POSITION"] = Value::from(999);
    assert!(matches!(cook_gltf_model(&fixture.glb(), 0), Err(AssetError::Gltf(_))));
}

#[test]
fn reopens_reimports_and_recooks_structurally_or_semantically_corrupt_cache() {
    let mut fixture = Fixture::new();
    fixture.insert_animation();
    let path = fixture.gltf();
    let root = fixture.directory.join("cache");
    let cache = CookCache::new(&root, u64::MAX).unwrap();
    let mut model = cached_cook_gltf_model(&cache, &path, 0).unwrap();
    let file = cache_files(&root).pop().unwrap();
    let hash = file.file_stem().unwrap().to_str().unwrap();
    let key = CookKey(std::array::from_fn(|index| u8::from_str_radix(&hash[index * 2..index * 2 + 2], 16).unwrap()));
    model.skin.as_mut().unwrap().as_mut().unwrap().clips[0].name = "ReadFromCache".into();
    write_cached_model(&cache, key, &model);
    drop(cache);
    let cache = CookCache::new(&root, u64::MAX).unwrap();
    assert_eq!(cached_cook_gltf_model(&cache, &path, 0).unwrap().skin.unwrap().unwrap().clips[0].name, "ReadFromCache");
    assert_eq!(reimport_gltf_model(&cache, &path, 0).unwrap().skin.unwrap().unwrap().clips[0].name, "Bend");
    assert_eq!(cached_cook_gltf_model(&cache, &path, 0).unwrap().skin.unwrap().unwrap().clips[0].name, "Bend");
    model.skin.as_mut().unwrap().as_mut().unwrap().vertices[0].weights = [0.0; 4];
    write_cached_model(&cache, key, &model);
    assert_eq!(cached_cook_gltf_model(&cache, &path, 0).unwrap().skin.unwrap().unwrap().vertices[0].weights, [1.0, 0.0, 0.0, 0.0]);
    fs::write(&file, b"broken cache").unwrap();
    assert!(cached_cook_gltf_model(&cache, &path, 0).unwrap().skin.unwrap().is_ok());
    assert!(fs::read(&file).unwrap().starts_with(b"MECOOK02"));
}

#[test]
fn external_buffer_changes_invalidate_keys_and_preserve_bad_skin_fallback() {
    let mut fixture = Fixture::new();
    let path = fixture.gltf();
    let root = fixture.directory.join("cache");
    let cache = CookCache::new(&root, u64::MAX).unwrap();
    assert!(cached_cook_gltf_model(&cache, &path, 0).unwrap().skin.unwrap().is_ok());
    let buffer_path = fixture.directory.join("model data.bin");
    let mut updated = fixture.bytes.clone();
    updated.push(0);
    fs::write(&buffer_path, updated).unwrap();
    assert!(cached_cook_gltf_model(&cache, &path, 0).unwrap().skin.unwrap().is_ok());
    assert_eq!(cache_files(&root).len(), 2);
    fixture.set_float(fixture.weights[1], 1.6);
    fs::write(&buffer_path, &fixture.bytes).unwrap();
    for _ in 0..2 {
        let model = cached_cook_gltf_model(&cache, &path, 0).unwrap();
        assert_fallback(model, SkinDiagnosticCode::UnnormalizedWeights);
    }
    assert_eq!(cache_files(&root).len(), 3);
    let fallback_file = cache_files(&root).into_iter().find(|path| {
        let (_, bytes) = crate::cooker::read_mcook_parts(path).unwrap();
        rkyv::from_bytes::<CookedGltfModel, rkyv::rancor::Error>(&bytes).unwrap().skin.unwrap().is_err()
    }).unwrap();
    fs::write(fallback_file, b"broken fallback cache").unwrap();
    assert_fallback(cached_cook_gltf_model(&cache, &path, 0).unwrap(), SkinDiagnosticCode::UnnormalizedWeights);
}

fn cache_files(root: &Path) -> Vec<PathBuf> {
    fs::read_dir(root).unwrap().flat_map(|entry| fs::read_dir(entry.unwrap().path()).unwrap())
        .map(|entry| entry.unwrap().path()).filter(|path| path.extension().is_some_and(|ext| ext == "mcook")).collect()
}

fn write_cached_model(cache: &CookCache, key: CookKey, model: &CookedGltfModel) {
    let archive = rkyv::to_bytes::<rkyv::rancor::Error>(model).unwrap();
    cache.write_mcook(key, &key.0, &archive).unwrap();
}

#[test]
fn resolves_only_the_material_of_the_cooked_primitives_and_reopens_external_base_maps() {
    let mut fixture = Fixture::new();
    fixture.document["materials"] = json(r#"[
        {"name":"Unused","pbrMetallicRoughness":{"baseColorFactor":[0,1,0,1]}},
        {"name":"Paint","doubleSided":true,"alphaMode":"MASK","alphaCutoff":0.37,"emissiveFactor":[0.1,0.2,0.3],
         "pbrMetallicRoughness":{"baseColorFactor":[1,0.3,0.2,0.7],"metallicFactor":0.2,"roughnessFactor":0.8,"baseColorTexture":{"index":0}}}
    ]"#);
    let uv = fixture.floats("VEC2", 3, &[0.0,0.0, 1.0,0.0, 0.0,1.0]);
    for primitive in fixture.document["meshes"][0]["primitives"].as_array_mut().unwrap() {
        primitive["material"] = Value::from(1);
        primitive["attributes"]["TEXCOORD_0"] = Value::from(uv);
    }
    fixture.document["images"] = json(r#"[{"uri":"paint%20base.png"}]"#);
    fixture.document["textures"] = json(r#"[{"source":0}]"#);
    let image = fixture.directory.join("paint base.png");
    let save = |pixel: [u8; 4]| image::RgbaImage::from_pixel(2, 2, image::Rgba(pixel)).save(&image).unwrap();
    save([180, 40, 20, 255]);
    let cache = CookCache::new(fixture.directory.join("cache"), u64::MAX).unwrap();
    let path = fixture.gltf();
    let load = || cached_cook_gltf_model(&cache, &path, 0).unwrap().material;
    let first = load();
    assert_eq!(first.name, "Paint");
    assert_eq!(first.base_color, [1.0,0.3,0.2,0.7]);
    assert_eq!((first.metallic, first.roughness, first.emissive), (0.2,0.8,[0.1,0.2,0.3]));
    assert_eq!((first.blend,first.alpha_cutoff,first.double_sided), (false,0.37,true));
    let old_image = first.albedo.unwrap();
    assert_eq!(old_image.decode().unwrap().get_pixel(0, 0).0, [180,40,20,255]);
    save([0,190,0,230]);
    let replacement = load().albedo.unwrap();
    assert_ne!(old_image.digest, replacement.digest);
    assert_eq!(replacement.decode().unwrap().get_pixel(0, 0).0, [0,190,0,230]);
    assert_eq!(cache_files(&fixture.directory.join("cache")).len(), 1);
    // The same pixels embedded in a GLB buffer view must survive the cook.
    let data = fs::read(&image).unwrap();
    let offset = fixture.bytes.len();
    fixture.bytes.extend_from_slice(&data);
    fixture.bytes.resize(fixture.bytes.len().next_multiple_of(4), 0);
    let views = fixture.document["bufferViews"].as_array_mut().unwrap();
    let index = views.len();
    views.push(serde_json::json!({"buffer":0,"byteOffset":offset,"byteLength":data.len()}));
    fixture.document["images"] = serde_json::json!([{"bufferView":index,"mimeType":"image/png"}]);
    assert_eq!(cook_gltf_model(&fixture.glb(), 0).unwrap().material.albedo.unwrap().digest, replacement.digest);
    let mounted = cook_glb_model_bytes(&fixture.glb_bytes(), 0).unwrap();
    assert_eq!(mounted.material.albedo.unwrap().digest, replacement.digest);
    assert_eq!(mounted.skin.unwrap().unwrap().joints.len(), 2);
    fixture.document["images"] = serde_json::json!([{"uri":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNYpWT8HwAEeAH/4nXheQAAAABJRU5ErkJggg=="}]);
    let embedded = cook_glb_model_bytes(&fixture.glb_bytes(), 0).unwrap().material.albedo.unwrap();
    assert_eq!(embedded.decode().unwrap().get_pixel(0, 0).0, [170, 34, 51, 255]);
    assert_eq!(cook_gltf_model(&fixture.gltf(), 0).unwrap().material.albedo.unwrap().digest, embedded.digest);
    // An implicit default on one primitive counts as a distinct material.
    fixture.document["meshes"][0]["primitives"][1].as_object_mut().unwrap().remove("material");
    let merged = cook_gltf_model(&fixture.glb(), 0).unwrap();
    let sections = |model: &CookedGltfModel| model.sections.iter()
        .map(|section| (section.first_index, section.index_count, section.material_slot)).collect::<Vec<_>>();
    assert_eq!(sections(&merged), [(0, 3, 0), (3, 3, 1)]);
    assert_eq!(merged.materials[0].name, "Paint");
    assert_eq!(merged.materials[1].name, ModelMaterial::default().name);
    assert!(merged.materials[1].albedo.is_none());

    fixture.document["meshes"][0]["primitives"][1]["material"] = Value::from(0);
    fixture.document["images"] = json(r#"[{"uri":"paint%20base.png"}]"#);
    let path = fixture.gltf();
    let cold = cached_cook_gltf_model(&cache, &path, 0).unwrap();
    save([230, 14, 88, 200]);
    let warm = cached_cook_gltf_model(&cache, &path, 0).unwrap();
    assert_eq!(sections(&warm), sections(&cold));
    assert_eq!(warm.mesh.indices, [2, 0, 1, 5, 3, 4]);
    assert_eq!(warm.materials[1].base_color, [0.0, 1.0, 0.0, 1.0]);
    let digest = warm.materials[0].albedo.as_ref().unwrap().digest;
    assert_ne!(digest, cold.materials[0].albedo.as_ref().unwrap().digest);
    let vertices = warm.skin.as_ref().unwrap().as_ref().unwrap().vertices.clone();

    let payload = PrecompiledGltfModel::encode_bin(warm).unwrap();
    assert_eq!(PrecompiledGltfModel::albedo_count(&payload), Some(1));
    let decoded = PrecompiledGltfModel::decode_bin(&payload).unwrap();
    assert_eq!(sections(&decoded), sections(&cold));
    assert_eq!(decoded.materials[0].albedo.as_ref().unwrap().digest, digest);
    assert_eq!(decoded.materials[0].alpha_cutoff, 0.37);
    assert_eq!(decoded.materials[1].base_color, [0.0, 1.0, 0.0, 1.0]);
    let decoded_vertices = &decoded.skin.as_ref().unwrap().as_ref().unwrap().vertices;
    assert_eq!(bytemuck::cast_slice::<_, u8>(decoded_vertices), bytemuck::cast_slice::<_, u8>(&vertices));
    fixture.document["meshes"][0]["primitives"][1]["mode"] = Value::from(5);
    assert!(cook_gltf_model(&fixture.gltf(), 0).unwrap_err().to_string().contains("triangle primitives"));
}

#[test]
fn unsupported_base_map_keeps_the_material_factors_and_never_opens_a_parent_uri() {
    let mut fixture = Fixture::new();
    let uv = fixture.floats("VEC2", 3, &[0.0; 6]);
    for primitive in fixture.document["meshes"][0]["primitives"].as_array_mut().unwrap() {
        primitive["material"] = Value::from(0);
        primitive["attributes"]["TEXCOORD_0"] = Value::from(uv);
    }
    fixture.document["materials"] = json(r#"[{"pbrMetallicRoughness":{"baseColorFactor":[0,0.4,1,1],"baseColorTexture":{"index":0}}}]"#);
    fixture.document["images"] = json(r#"[{"uri":"%2E%2E/secret.png"}]"#);
    fixture.document["textures"] = json(r#"[{"source":0}]"#);
    let material = cook_gltf_model(&fixture.gltf(), 0).unwrap().material;
    assert_eq!(material.base_color, [0.0,0.4,1.0,1.0]);
    assert!(material.albedo.is_none());
    assert!(material.notes.iter().any(|text| text.contains("relative to the model directory")));
}

#[test]
fn averages_metallic_roughness_texture_channels_and_falls_back_to_dielectric() {
    let mut fixture = Fixture::new();
    let uv = fixture.floats("VEC2", 3, &[0.0; 6]);
    for primitive in fixture.document["meshes"][0]["primitives"].as_array_mut().unwrap() {
        primitive["material"] = Value::from(0);
        primitive["attributes"]["TEXCOORD_0"] = Value::from(uv);
    }
    fixture.document["materials"] = json(r#"[{"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":0}}}]"#);
    fixture.document["images"] = json(r#"[{"uri":"orm.png"}]"#);
    fixture.document["textures"] = json(r#"[{"source":0}]"#);
    let image = fixture.directory.join("orm.png");
    let save = |g: u8, b: u8| image::RgbaImage::from_pixel(4, 4, image::Rgba([255, g, b, 255])).save(&image).unwrap();
    save(191, 0);
    let dielectric = cook_gltf_model(&fixture.gltf(), 0).unwrap().material;
    assert!(dielectric.metallic < 0.05, "metallic={}", dielectric.metallic);
    assert!((dielectric.roughness - 0.75).abs() < 0.02, "roughness={}", dielectric.roughness);
    save(64, 255);
    let metal = cook_gltf_model(&fixture.gltf(), 0).unwrap().material;
    assert!(metal.metallic > 0.95, "metallic={}", metal.metallic);
    assert!((metal.roughness - 0.25).abs() < 0.02, "roughness={}", metal.roughness);
    fixture.document["images"] = json(r#"[{"uri":"missing.png"}]"#);
    let fallback = cook_gltf_model(&fixture.gltf(), 0).unwrap().material;
    assert_eq!((fallback.metallic, fallback.roughness), (0.0, 1.0));
}

#[test]
fn mounted_glb_rejects_external_dependencies_and_text_containers() {
    let mut fixture = Fixture::new();
    fixture.document["buffers"] = json(r#"[{"uri":"mesh%20data.bin","byteLength":140}]"#);
    assert!(validate_glb_model_bytes(&fixture.glb_bytes()).unwrap_err().to_string().contains("external buffer URI"));
    fixture.document["buffers"] = json(&format!(r#"[{{"byteLength":{}}}]"#, fixture.bytes.len()));
    fixture.document["images"] = json(r#"[{"uri":"https://example.invalid/paint.png"}]"#);
    assert!(cook_glb_model_bytes(&fixture.glb_bytes(), 0).unwrap_err().to_string().contains("external image URI"));
    assert!(validate_glb_model_bytes(b"{}").unwrap_err().to_string().contains("binary .glb"));
}
