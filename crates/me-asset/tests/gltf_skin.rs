use gltf::json::{Value, deserialize::from_str, serialize::to_string};
use me_asset::{CookCache, CookKey, CookedMesh, CookedVertex, CurveInterpMode, GltfSkinDiagnosticCode as Code, SkinVertexData, cook_gltf_mesh, cook_gltf_mesh_uncached, cook_gltf_mesh_with_skin, cook_gltf_mesh_with_skin_uncached, gltf_mesh_cook_key, invalidate_gltf_mesh, load_cooked_mesh, reimport_gltf_mesh_with_skin};
use me_base::{Mat4, Vec3};
use std::path::{Path, PathBuf};

struct Fixture {
    document: Value,
    bytes: Vec<u8>,
    positions_offset: usize,
}

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    accessors: Vec<String>,
    views: Vec<String>,
}

impl Buffer {
    fn add<T: bytemuck::Pod>(&mut self, values: &[T], component: u32, kind: &str, metadata: &str) -> usize {
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let offset = self.bytes.len();
        let bytes = bytemuck::cast_slice(values);
        self.bytes.extend_from_slice(bytes);
        let index = self.accessors.len();
        self.views.push(format!(r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{}}}"#, bytes.len()));
        self.accessors.push(format!(r#"{{"bufferView":{index},"componentType":{component},"count":{},"type":"{kind}"{metadata}}}"#, values.len()));
        index
    }
}

impl Fixture {
    fn new(joints: [u16; 4], weights: [f32; 4], joint16: bool, extra: bool, bad_ibm: bool) -> Self {
        let mut buffer = Buffer::default();
        let positions = [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 1.0, 0.0]];
        let positions_offset = buffer.bytes.len();
        let pos = buffer.add(&positions, 5126, "VEC3", r#","min":[0,0,0],"max":[2,1,0]"#);
        let joints = if joint16 {
            buffer.add(&[joints; 3], 5123, "VEC4", "")
        } else {
            buffer.add(&[joints.map(|joint| joint as u8); 3], 5121, "VEC4", "")
        };
        let weights = buffer.add(&[weights; 3], 5126, "VEC4", "");
        let primitive_weights = if extra {
            let extra_weights = buffer.add(&[[0.40_f32, 0.0, 0.0, 0.0]; 3], 5126, "VEC4", "");
            format!(r#","JOINTS_1":{joints},"WEIGHTS_1":{extra_weights}"#)
        } else {
            String::new()
        };
        let indices = buffer.add(&[2_u16, 1, 0], 5123, "SCALAR", "");
        let mut tip_bind = Mat4::from_translation(Vec3::new(-4.0, -3.0, 0.0)).to_cols_array_2d();
        if bad_ibm { tip_bind[2][1] = f32::INFINITY; }
        let ibm = buffer.add(&[tip_bind, Mat4::from_translation(Vec3::new(-4.0, 0.0, 0.0)).to_cols_array_2d()], 5126, "MAT4", "");
        let time = buffer.add(&[0.0_f32, 1.0], 5126, "SCALAR", r#","min":[0],"max":[1]"#);
        let scale_time = buffer.add(&[0.25_f32, 0.75], 5126, "SCALAR", r#","min":[0.25],"max":[0.75]"#);
        let translation = buffer.add(&[[0.0_f32, 2.0, 0.0], [1.0, 2.0, 0.0]], 5126, "VEC3", "");
        let scale = buffer.add(&[[1.0_f32; 3], [2.0; 3]], 5126, "VEC3", "");
        let rotation = buffer.add(&[[9.0_f32; 4], [0.0, 0.0, 0.0, 2.0], [9.0; 4], [9.0; 4], [0.0, 0.0, 2.0, 2.0], [9.0; 4]], 5126, "VEC4", "");
        let json = format!(r#"{{
            "asset":{{"version":"2.0"}},
            "buffers":[{{"uri":"model.bin","byteLength":{length}}}],
            "bufferViews":[{views}],"accessors":[{accessors}],
            "meshes":[{{"primitives":[
                {{"attributes":{{"POSITION":{pos},"JOINTS_0":{joints},"WEIGHTS_0":{weights}{primitive_weights}}},"indices":{indices}}},
                {{"attributes":{{"POSITION":{pos},"JOINTS_0":{joints},"WEIGHTS_0":{weights}{primitive_weights}}}}}
            ]}}],
            "nodes":[
                {{"name":"Root","translation":[1,0,0],"rotation":[0,0,0,2],"children":[3]}},
                {{"name":"Ancestor","translation":[3,0,0],"children":[0,4]}},
                {{"name":"Tip","translation":[0,2,0]}},
                {{"name":"Bridge","translation":[0,1,0],"children":[2]}},
                {{"mesh":0,"skin":0,"translation":[99,0,0]}}
            ],
            "skins":[{{"joints":[2,0],"inverseBindMatrices":{ibm}}}],
            "animations":[{{"name":"Bend","samplers":[
                {{"input":{time},"output":{translation},"interpolation":"STEP"}},
                {{"input":{time},"output":{rotation},"interpolation":"CUBICSPLINE"}},
                {{"input":{scale_time},"output":{scale},"interpolation":"LINEAR"}},
                {{"input":{time},"output":{translation},"interpolation":"LINEAR"}}
            ],"channels":[
                {{"sampler":0,"target":{{"node":2,"path":"translation"}}}},
                {{"sampler":1,"target":{{"node":2,"path":"rotation"}}}},
                {{"sampler":2,"target":{{"node":2,"path":"scale"}}}},
                {{"sampler":3,"target":{{"node":1,"path":"translation"}}}}
            ]}}]
        }}"#, length = buffer.bytes.len(), views = buffer.views.join(","), accessors = buffer.accessors.join(","));
        Self { document: from_str(&json).unwrap(), bytes: buffer.bytes, positions_offset }
    }

    fn gltf(&self, dir: &TestDir) -> PathBuf {
        let path = dir.0.join("model.gltf");
        std::fs::write(&path, to_string(&self.document).unwrap()).unwrap();
        std::fs::write(dir.0.join("model.bin"), &self.bytes).unwrap();
        path
    }

    fn glb(&self, dir: &TestDir) -> PathBuf {
        let mut document = self.document.clone();
        document["buffers"][0].as_object_mut().unwrap().remove("uri");
        let mut json = to_string(&document).unwrap().into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut bin = self.bytes.clone();
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut glb = b"glTF".to_vec();
        glb.extend_from_slice(&2_u32.to_le_bytes());
        glb.extend_from_slice(&((28 + json.len() + bin.len()) as u32).to_le_bytes());
        for (kind, bytes) in [(b"JSON", json), (b"BIN\0", bin)] {
            glb.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            glb.extend_from_slice(kind);
            glb.extend_from_slice(&bytes);
        }
        let path = dir.0.join("model.glb");
        std::fs::write(&path, glb).unwrap();
        path
    }

    fn static_only(&mut self) {
        self.document.as_object_mut().unwrap().remove("skins");
        self.document["nodes"][4].as_object_mut().unwrap().remove("skin");
        for primitive in self.document["meshes"][0]["primitives"].as_array_mut().unwrap() {
            let attributes = primitive["attributes"].as_object_mut().unwrap();
            attributes.remove("JOINTS_0");
            attributes.remove("WEIGHTS_0");
        }
    }
}

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("me-asset-skin-{name}-{}-{time}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn cache(&self) -> CookCache { CookCache::new(self.0.join("cache"), 1024 * 1024).unwrap() }
}

impl Drop for TestDir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn assert_slot0(mesh: &CookedMesh, path: &Path) {
    let legacy = cook_gltf_mesh_uncached(path).unwrap();
    assert_eq!(bytemuck::cast_slice::<_, u8>(&mesh.vertices), bytemuck::cast_slice::<_, u8>(&legacy.vertices));
    assert_eq!(mesh.indices, [2, 1, 0, 3, 4, 5]);
    assert_eq!(mesh.indices, legacy.indices);
    assert_eq!(mesh.aabb_min, legacy.aabb_min);
    assert_eq!(mesh.aabb_max, legacy.aabb_max);
    assert_eq!(mesh.sphere_center, legacy.sphere_center);
    assert_eq!(mesh.sphere_radius, legacy.sphere_radius);
}

#[test]
fn glb_topology_ancestors_ibm_and_channel_interpolation() {
    let dir = TestDir::new("glb");
    let path = Fixture::new([0, 1, 255, 0], [0.5, 0.5, 0.0, 0.0], false, false, false).glb(&dir);
    let cooked = cook_gltf_mesh_with_skin_uncached(&path, 0).unwrap();
    assert_slot0(&cooked.mesh, &path);
    let skin = cooked.skin.unwrap();
    assert_eq!(std::mem::size_of::<CookedVertex>(), 48);
    assert_eq!(std::mem::size_of::<SkinVertexData>(), 24);
    assert_eq!(std::mem::offset_of!(SkinVertexData, weights), 8);
    assert_eq!(skin.vertices.len(), 6);
    assert!(skin.vertices.iter().all(|vertex| vertex.joints == [1, 0, 0, 0] && vertex.weights == [0.5, 0.5, 0.0, 0.0]));
    assert_eq!(skin.skeleton.gltf_joint_to_topo, [1, 0]);
    let [root, tip] = skin.skeleton.joints.as_slice() else { panic!("expected two joints") };
    assert_eq!((root.name.as_str(), root.parent, tip.name.as_str(), tip.parent), ("Root", None, "Tip", Some(0)));
    assert_eq!(root.rest_pose.rotation, [0.0, 0.0, 0.0, 1.0]);
    let root_matrix = root.local_matrix(root.rest_pose);
    let tip_matrix = root_matrix * tip.local_matrix(tip.rest_pose);
    assert_eq!(root_matrix.transform_point3(Vec3::ZERO), Vec3::new(4.0, 0.0, 0.0));
    assert_eq!(tip_matrix.transform_point3(Vec3::ZERO), Vec3::new(4.0, 3.0, 0.0));
    assert_eq!(root_matrix * Mat4::from_cols_array_2d(&root.inverse_bind_matrix), Mat4::IDENTITY);
    assert_eq!(tip_matrix * Mat4::from_cols_array_2d(&tip.inverse_bind_matrix), Mat4::IDENTITY);
    let clip = &skin.clips[0];
    assert_eq!((&*clip.name, clip.duration, clip.tracks.len()), ("Bend", 1.0, 1));
    let track = &clip.tracks[0];
    assert_eq!(track.joint_index, 1);
    let translation = track.translation.as_ref().unwrap();
    assert_eq!(translation.interpolation, CurveInterpMode::Stepped);
    assert_eq!(translation.times, [0.0, 1.0]);
    assert_eq!(translation.values[1], [1.0, 2.0, 0.0]);
    let scale = track.scale.as_ref().unwrap();
    assert_eq!(scale.interpolation, CurveInterpMode::Linear);
    assert_eq!(scale.times, [0.25, 0.75]);
    let rotation = track.rotation.as_ref().unwrap();
    assert_eq!(rotation.interpolation, CurveInterpMode::Linear);
    assert!(rotation.cubic_spline_downgraded);
    assert_eq!(rotation.values[0], [0.0, 0.0, 0.0, 1.0]);
    assert!((rotation.values[1][2] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1.0e-6);
    assert_eq!(cooked.diagnostics.len(), 1);
    assert_eq!(cooked.diagnostics[0].code, Code::CubicSplineDowngraded);
}

#[test]
fn selects_skin_and_keeps_four_influences_with_u16_indices() {
    let dir = TestDir::new("select");
    let mut fixture = Fixture::new([0, 1, 0, 1], [0.10, 0.20, 0.15, 0.15], true, true, false);
    let mut second_skin = fixture.document["skins"][0].clone();
    second_skin["joints"] = from_str("[0,2]").unwrap();
    second_skin.as_object_mut().unwrap().remove("inverseBindMatrices");
    fixture.document["skins"].as_array_mut().unwrap().push(second_skin);
    let mut other_mesh = fixture.document["meshes"][0].clone();
    other_mesh["primitives"].as_array_mut().unwrap().pop();
    fixture.document["meshes"].as_array_mut().unwrap().push(other_mesh);
    fixture.document["nodes"].as_array_mut().unwrap().push(from_str(r#"{"mesh":1,"skin":1}"#).unwrap());
    let path = fixture.gltf(&dir);

    let cooked = cook_gltf_mesh_with_skin(&dir.cache(), &path, 1).unwrap();
    assert_eq!(cooked.diagnostics.iter().filter(|diagnostic| diagnostic.code == Code::ExtraInfluencesTruncated).count(), 1);
    let skin = cooked.skin.unwrap();
    assert_eq!(cooked.mesh.indices, [2, 1, 0]);
    assert_eq!(skin.skeleton.skin_index, 1);
    assert_eq!(skin.skeleton.gltf_joint_to_topo, [0, 1]);
    assert!(skin.skeleton.joints.iter().all(|joint| joint.inverse_bind_matrix == Mat4::IDENTITY.to_cols_array_2d()));
    for vertex in &skin.vertices {
        assert_eq!(vertex.joints, [0, 1, 0, 1]);
        assert!((vertex.weights.iter().sum::<f32>() - 1.0).abs() < 1.0e-6);
        assert!((vertex.weights[1] - 1.0 / 3.0).abs() < 1.0e-6);
    }

    let default = cook_gltf_mesh_with_skin_uncached(&path, 0).unwrap();
    assert_eq!(default.mesh.vertices.len(), 6);
    assert_eq!(default.skin.unwrap().vertices[0].joints, [1, 0, 1, 0]);
    assert_eq!(cook_gltf_mesh_uncached(&path).unwrap().vertices.len(), 9);
    assert_eq!(cook_gltf_mesh_with_skin_uncached(&path, 2).unwrap().skin_error().unwrap().code, Code::InvalidSkeleton);
    fixture.document["skins"][0]["joints"] = from_str("[2,555]").unwrap();
    let path = fixture.gltf(&dir);
    assert!(cook_gltf_mesh_with_skin_uncached(&path, 1).unwrap().skin.is_some());
    let broken = cook_gltf_mesh_with_skin_uncached(&path, 0).unwrap();
    assert_eq!(broken.skin_error().unwrap().joint_index, Some(1));
}

#[test]
fn reports_weight_faults_and_returns_identical_static_geometry() {
    let dir = TestDir::new("weights");
    for (joints, weights, code) in [
        ([0, 1, 0, 0], [0.8, 0.8, 0.0, 0.0], Code::UnnormalizedWeights),
        ([0, 1, 0, 0], [0.0; 4], Code::ZeroWeightSum),
        ([0, 2, 0, 0], [0.5, 0.5, 0.0, 0.0], Code::JointIndexOutOfRange),
        ([0, 1, 0, 0], [f32::NAN, 0.5, 0.0, 0.0], Code::InvalidWeights),
        ([0, 1, 0, 0], [f32::INFINITY, 0.5, 0.0, 0.0], Code::InvalidWeights),
        ([0, 1, 0, 0], [-0.1, 1.1, 0.0, 0.0], Code::InvalidWeights),
    ] {
        let path = Fixture::new(joints, weights, false, false, false).gltf(&dir);
        let cooked = cook_gltf_mesh_with_skin(&dir.cache(), &path, 0).unwrap();
        assert!(cooked.skin.is_none());
        assert_slot0(&cooked.mesh, &path);
        let error = cooked.skin_error().unwrap();
        assert_eq!((error.code, error.mesh_index, error.primitive_index, error.vertex_index), (code, Some(0), Some(0), Some(0)));
        if code == Code::UnnormalizedWeights { assert_eq!(error.weight_sum, Some(1.6)); }
        if code == Code::JointIndexOutOfRange { assert_eq!(error.joint_index, Some(2)); }
        let warm = cook_gltf_mesh_with_skin(&dir.cache(), &path, 0).unwrap();
        assert_eq!(warm.diagnostics, cooked.diagnostics);
    }
}

#[test]
fn invalid_skeletons_keep_slot0() {
    let dir = TestDir::new("invalid-rig");
    let base = || Fixture::new([0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0], false, false, false);
    let ibm = Fixture::new([0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0], false, false, true);
    let mut cycle = base();
    cycle.document["nodes"][2]["children"] = from_str("[0]").unwrap();
    cycle.document["nodes"][1]["children"] = from_str("[4]").unwrap();
    let mut duplicate = base();
    duplicate.document["skins"][0]["joints"] = from_str("[2,2]").unwrap();
    let mut missing = base();
    missing.document["skins"][0]["joints"] = from_str("[2,555]").unwrap();
    let mut empty = base();
    empty.document["skins"][0]["joints"] = from_str("[]").unwrap();

    for (fixture, expected) in [(ibm, Code::InvalidInverseBindMatrix), (cycle, Code::InvalidSkeleton), (duplicate, Code::InvalidSkeleton), (missing, Code::InvalidSkeleton), (empty, Code::InvalidSkeleton)] {
        let path = fixture.gltf(&dir);
        let cooked = cook_gltf_mesh_with_skin_uncached(&path, 0).unwrap();
        assert_eq!(cooked.skin_error().unwrap().code, expected);
        assert!(cooked.skin.is_none());
        assert_eq!(cooked.mesh.indices, [2, 1, 0, 3, 4, 5]);
    }
}

#[test]
fn supports_256_joints_and_keeps_source_order_within_each_depth() {
    let dir = TestDir::new("limit");
    let mut fixture = Fixture::new([255, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], true, false, false);
    fixture.document["animations"] = from_str("[]").unwrap();
    fixture.document["skins"][0].as_object_mut().unwrap().remove("inverseBindMatrices");
    let nodes = fixture.document["nodes"].as_array_mut().unwrap();
    nodes[0]["children"] = from_str("[2,3]").unwrap();
    nodes[2].as_object_mut().unwrap().remove("children");
    nodes[3].as_object_mut().unwrap().remove("children");
    nodes.resize_with(259, || from_str("{}").unwrap());
    let order: Vec<Value> = [3_u32, 2].into_iter().chain(5..258).chain([0]).map(Value::from).collect();
    fixture.document["skins"][0]["joints"] = Value::Array(order);
    let cooked = cook_gltf_mesh_with_skin_uncached(&fixture.gltf(&dir), 0).unwrap();
    let skin = cooked.skin.unwrap();
    assert_eq!(skin.skeleton.joints.len(), 256);
    assert_eq!(skin.skeleton.joints[253].node_index, 0);
    assert_eq!(skin.skeleton.joints[254].node_index, 3);
    assert_eq!(skin.skeleton.joints[255].node_index, 2);
    assert_eq!(skin.vertices[0].joints, [253, 0, 0, 0]);
    fixture.document["skins"][0]["joints"].as_array_mut().unwrap().push(Value::from(258_u32));
    let cooked = cook_gltf_mesh_with_skin_uncached(&fixture.gltf(&dir), 0).unwrap();
    assert_eq!(cooked.skin_error().unwrap().code, Code::JointLimitExceeded);
}

#[test]
fn static_v5_and_legacy_keep_mesh_layout_and_load_path() {
    let dir = TestDir::new("static");
    let mut fixture = Fixture::new([0; 4], [1.0, 0.0, 0.0, 0.0], false, false, false);
    fixture.static_only();
    let path = fixture.gltf(&dir);
    let cache = dir.cache();
    let old_key = CookKey::compute(&std::fs::read(&path).unwrap(), &[], b"gltf_mesh_v2");
    let v5 = cook_gltf_mesh_with_skin(&cache, &path, 0).unwrap();
    let legacy = cook_gltf_mesh(&cache, old_key, &path).unwrap();
    assert_eq!(legacy.indices, v5.mesh.indices);
    assert!(v5.skin.is_none() && v5.diagnostics.is_empty());
    assert_slot0(&v5.mesh, &path);
    assert_slot0(&load_cooked_mesh(&cache.path_for(old_key)).unwrap(), &path);
}

#[test]
fn v5_tracks_external_buffers_repairs_bad_cache_and_reimports_one_skin() {
    let dir = TestDir::new("cache");
    let mut fixture = Fixture::new([0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0], false, false, false);
    let path = fixture.gltf(&dir);
    let cache = dir.cache();
    let key_before = gltf_mesh_cook_key(&path, 0).unwrap();
    let first = cook_gltf_mesh_with_skin(&cache, &path, 0).unwrap();
    let old_time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let cache_path = cache.path_for(key_before);
    std::fs::OpenOptions::new().write(true).open(&cache_path).unwrap().set_modified(old_time).unwrap();
    assert_eq!(first.skin, cook_gltf_mesh_with_skin(&cache, &path, 0).unwrap().skin);
    assert_eq!(std::fs::metadata(&cache_path).unwrap().modified().unwrap(), old_time);

    fixture.bytes[fixture.positions_offset..fixture.positions_offset + 4].copy_from_slice(&(-2.0_f32).to_le_bytes());
    std::fs::write(dir.0.join("model.bin"), fixture.bytes).unwrap();
    let key_after = gltf_mesh_cook_key(&path, 0).unwrap();
    assert_ne!(key_before, key_after);
    let other_skin_key = gltf_mesh_cook_key(&path, 1).unwrap();
    assert_ne!(key_after, other_skin_key);
    let _ = cook_gltf_mesh_with_skin(&cache, &path, 1).unwrap();
    let other_bytes = std::fs::read(cache.path_for(other_skin_key)).unwrap();

    let changed_cache_path = cache.path_for(key_after);
    std::fs::create_dir_all(changed_cache_path.parent().unwrap()).unwrap();
    std::fs::copy(cache.path_for(key_before), &changed_cache_path).unwrap();
    let repaired = cook_gltf_mesh_with_skin(&cache, &path, 0).unwrap();
    assert_eq!(repaired.mesh.aabb_min[0], -2.0);
    assert_eq!(repaired.skin, first.skin);
    let artifact = std::fs::read(cache.path_for(key_after)).unwrap();
    std::fs::write(cache.path_for(key_after), b"truncated").unwrap();
    assert_eq!(cook_gltf_mesh_with_skin(&cache, &path, 0).unwrap().skin, first.skin);
    assert_eq!(std::fs::read(cache.path_for(key_after)).unwrap(), artifact);

    // Preserve a correct header and checksum while invalidating the decoded Slot 1 weights.
    let header_end = 44 + u32::from_le_bytes(artifact[40..44].try_into().unwrap()) as usize;
    let mut payload = zstd::stream::decode_all(&artifact[header_end..]).unwrap();
    let last_weights = payload.len() - 16;
    payload[last_weights..].fill(0);
    cache.write_mcook(key_after, &artifact[44..header_end], &payload).unwrap();
    assert_eq!(cook_gltf_mesh_with_skin(&cache, &path, 0).unwrap().skin, first.skin);
    assert_eq!(std::fs::read(cache.path_for(key_after)).unwrap(), artifact);

    assert!(invalidate_gltf_mesh(&cache, &path, 0).unwrap());
    assert!(!invalidate_gltf_mesh(&cache, &path, 0).unwrap());
    assert_eq!(reimport_gltf_mesh_with_skin(&cache, &path, 0).unwrap().skin, first.skin);
    assert_eq!(std::fs::read(cache.path_for(other_skin_key)).unwrap(), other_bytes);
    assert!(cache.contains(key_before));
}

#[test]
fn reads_normalized_integer_weights_for_a_single_joint() {
    let dir = TestDir::new("integer-weights");
    let mut fixture = Fixture::new([0; 4], [1.0, 0.0, 0.0, 0.0], false, false, false);
    fixture.document["skins"][0] = from_str(r#"{"joints":[0]}"#).unwrap();
    let accessor = fixture.document["meshes"][0]["primitives"][0]["attributes"]["WEIGHTS_0"].as_u64().unwrap() as usize;
    let view = fixture.document["accessors"][accessor]["bufferView"].as_u64().unwrap() as usize;
    let offset = fixture.document["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize;
    fixture.document["accessors"][accessor]["normalized"] = Value::from(true);

    for (component, bytes) in [
        (5121_u32, bytemuck::cast_slice(&[[64_u8, 64, 64, 63]; 3])),
        (5123, bytemuck::cast_slice(&[[16384_u16, 16384, 16384, 16383]; 3])),
    ] {
        fixture.document["accessors"][accessor]["componentType"] = Value::from(component);
        fixture.document["bufferViews"][view]["byteLength"] = Value::from(bytes.len());
        fixture.bytes[offset..offset + bytes.len()].copy_from_slice(bytes);
        let cooked = cook_gltf_mesh_with_skin_uncached(&fixture.gltf(&dir), 0).unwrap();
        let skin = cooked.skin.unwrap();
        assert_eq!(skin.skeleton.joints.len(), 1);
        assert!(skin.clips.is_empty());
        for vertex in skin.vertices {
            assert_eq!(vertex.joints, [0; 4]);
            assert!((vertex.weights.iter().sum::<f32>() - 1.0).abs() < 1.0e-6);
            assert!(vertex.weights.into_iter().all(|weight| (weight - 0.25).abs() < 0.003));
        }
    }
}

#[test]
fn bad_weight_accessor_keeps_slot0_and_identifies_the_second_primitive() {
    let dir = TestDir::new("weight-accessor");
    let mut fixture = Fixture::new([0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0], false, false, false);
    fixture.document["meshes"][0]["primitives"][1]["attributes"]["WEIGHTS_0"] = Value::from(555_u32);
    let cooked = cook_gltf_mesh_with_skin_uncached(&fixture.gltf(&dir), 0).unwrap();
    assert_eq!(cooked.mesh.indices, [2, 1, 0, 3, 4, 5]);
    assert!(cooked.skin.is_none());
    let fault = cooked.skin_error().unwrap();
    assert_eq!((fault.code, fault.mesh_index, fault.primitive_index), (Code::InvalidWeights, Some(0), Some(1)));
}
