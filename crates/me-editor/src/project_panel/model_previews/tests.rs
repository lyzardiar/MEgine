use super::*;
use serde_json::json;

#[test]
fn project_glbs_have_distinct_centered_silhouettes() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cube = assets.join("static-mesh-lod-group/assets/meshes/CubeLOD0.glb");
    let manta = assets.join("abyssal-garden/Models/manta_glider.glb");
    assert!(supports(Path::new("Model.GLB")) && supports(Path::new("Model.glTF")));
    assert!(!supports(Path::new("model.glb.meta")));
    assert!(decode(&cube, 0).is_none());
    let cube = decode(&cube, 64).unwrap();
    let manta = decode(&manta, 64).unwrap();
    for image in [&cube, &manta] {
        assert_eq!(image.dimensions(), (64, 64));
        assert!(image.pixels().any(|p| (1..255).contains(&p[3])));
        let mut bounds = [63, 63, 0, 0];
        for (x, y, _) in image.enumerate_pixels().filter(|(_, _, p)| p[3] != 0) {
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max(x);
            bounds[3] = bounds[3].max(y);
        }
        let [left, top, right, bottom] = bounds;
        assert!(left.min(top) >= 3 && right.max(bottom) <= 60);
        assert!((left + right).abs_diff(63) <= 3 && (top + bottom).abs_diff(63) <= 3);
        assert!((right - left).max(bottom - top) >= 51);
    }
    let differences = cube
        .pixels()
        .zip(manta.pixels())
        .filter(|(a, b)| a[3] != b[3])
        .count();
    assert!(differences > 256);
    let lit = cube.pixels().filter(|p| p[3] == 255).map(|p| p[0]);
    assert!(lit.clone().max().unwrap() - lit.min().unwrap() > 40);
}

fn embedded_triangle() -> serde_json::Value {
    json!({
        "asset": {"version":"2.0"},
        "scene": 0, "scenes":[{"nodes":[0]}],
        "nodes":[{"children":[1], "translation":[3,0,0]}, {"mesh":0, "scale":[2,1,1]}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[1,0,0,1]}}],
        "buffers":[{"byteLength":36, "uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA"}],
        "bufferViews":[{"buffer":0,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}]
    })
}

#[test]
fn embedded_gltf_respects_scene_transforms_and_base_color() {
    let meshes = source::parse(serde_json::to_vec(&embedded_triangle()).unwrap()).unwrap();
    let vertices = &meshes[0].vertices;
    let origin = vertices[0].position;
    assert!((origin.length() - 3.0).abs() < 1e-5);
    assert!((origin.distance(vertices[1].position) - 2.0).abs() < 1e-5);
    assert!((origin.distance(vertices[2].position) - 1.0).abs() < 1e-5);
    let image = render(meshes, 48).unwrap();
    assert!(image.pixels().any(|p| p[3] == 255 && p[0] > p[1] + 64));
}

#[test]
fn nearer_triangle_wins_in_both_orders() {
    let triangle = |z, color| Primitive {
        vertices: [(-1.0, -1.0), (1.0, -1.0), (0.0, 1.0), (1e6, 1e6)]
            .map(|(x, y)| Vertex {
                position: Vec3::new(x, y, z),
                normal: Vec3::Z,
            })
            .to_vec(),
        indices: vec![0, 1, 2],
        color,
        surface: None,
    };
    let near = || triangle(1.0, Vec3::X);
    let far = || triangle(-1.0, Vec3::Y);
    let image = render(vec![far(), near()], 32).unwrap();
    assert_eq!(image, render(vec![near(), far()], 32).unwrap());
    let center = image.get_pixel(16, 16);
    assert!(center[0] > center[1] && center[3] == 255);
}

#[test]
fn rejects_external_buffers_and_invalid_geometry() {
    for (pointer, value) in [
        ("/buffers/0/uri", json!("../model.bin")),
        ("/buffers/0/uri", json!("file:///model.bin")),
        ("/buffers/0/uri", json!("https://example.invalid/model.bin")),
        ("/nodes/0/children", json!([0])),
        ("/accessors/0/count", json!(u64::MAX)),
        ("/bufferViews/0/byteLength", json!(35)),
        ("/meshes/0/primitives/0/attributes/POSITION", json!(9999)),
    ] {
        let mut source = embedded_triangle();
        *source.pointer_mut(pointer).unwrap() = value;
        assert!(
            source::parse(serde_json::to_vec(&source).unwrap()).is_none(),
            "{pointer}"
        );
    }
    assert!(source::parse(b"glTF\x02\0\0\0\x01\0\0\0\0\0\0\0".to_vec()).is_none());
}
