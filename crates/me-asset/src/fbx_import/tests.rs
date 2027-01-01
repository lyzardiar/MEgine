use super::*;
use flate2::{Compression, write::ZlibEncoder};
use std::io::Write;

fn bin_prop_i64(out: &mut Vec<u8>, v: i64) {
    out.push(b'L');
    out.extend_from_slice(&v.to_le_bytes());
}
fn bin_prop_str(out: &mut Vec<u8>, s: &str) {
    out.push(b'S');
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}
fn bin_prop_f64_arr(out: &mut Vec<u8>, vals: &[f64], compress: bool) {
    out.push(b'd');
    out.extend_from_slice(&(vals.len() as u32).to_le_bytes());
    let raw: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
    if compress {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw).unwrap();
        let z = enc.finish().unwrap();
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(z.len() as u32).to_le_bytes());
        out.extend_from_slice(&z);
    } else {
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&raw);
    }
}
fn bin_prop_i32_arr(out: &mut Vec<u8>, vals: &[i32], compress: bool) {
    out.push(b'i');
    out.extend_from_slice(&(vals.len() as u32).to_le_bytes());
    let raw: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
    if compress {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw).unwrap();
        let z = enc.finish().unwrap();
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(z.len() as u32).to_le_bytes());
        out.extend_from_slice(&z);
    } else {
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&raw);
    }
}

fn begin_node(buf: &mut Vec<u8>, is_64: bool, name: &str, num_props: u64, props: &[u8]) -> usize {
    let start = buf.len();
    if is_64 {
        buf.extend_from_slice(&0u64.to_le_bytes());
        buf.extend_from_slice(&num_props.to_le_bytes());
        buf.extend_from_slice(&(props.len() as u64).to_le_bytes());
    } else {
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&(num_props as u32).to_le_bytes());
        buf.extend_from_slice(&(props.len() as u32).to_le_bytes());
    }
    buf.push(name.len() as u8);
    buf.extend_from_slice(name.as_bytes());
    buf.extend_from_slice(props);
    start
}

fn finish_node(buf: &mut Vec<u8>, is_64: bool, start: usize, has_children: bool) {
    if has_children {
        buf.resize(buf.len() + if is_64 { 25 } else { 13 }, 0);
    }
    let end = buf.len();
    if is_64 {
        buf[start..start + 8].copy_from_slice(&(end as u64).to_le_bytes());
    } else {
        buf[start..start + 4].copy_from_slice(&(end as u32).to_le_bytes());
    }
}

fn build_binary_fbx(version: u32, compress: bool) -> Vec<u8> {
    let is_64 = version >= 7500;
    let hdr = if is_64 { 25 } else { 13 };
    let mut out = FBX_BINARY_MAGIC.to_vec();
    out.extend_from_slice(&version.to_le_bytes());

    let objs = begin_node(&mut out, is_64, "Objects", 0, &[]);
    let mut gp = Vec::new();
    bin_prop_i64(&mut gp, 100);
    bin_prop_str(&mut gp, "Tri\0\x01Geometry");
    bin_prop_str(&mut gp, "Mesh");
    let geom = begin_node(&mut out, is_64, "Geometry", 3, &gp);

    let mut vp = Vec::new();
    bin_prop_f64_arr(&mut vp, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], compress);
    let verts = begin_node(&mut out, is_64, "Vertices", 1, &vp);
    finish_node(&mut out, is_64, verts, false);

    let mut ip = Vec::new();
    bin_prop_i32_arr(&mut ip, &[0, 1, !2], compress);
    let pvi = begin_node(&mut out, is_64, "PolygonVertexIndex", 1, &ip);
    finish_node(&mut out, is_64, pvi, false);

    finish_node(&mut out, is_64, geom, true);
    finish_node(&mut out, is_64, objs, true);
    out.resize(out.len() + hdr, 0);
    out
}

#[test]
fn parses_binary_fbx_v7400_raw_and_v7500_zlib() {
    for (version, compress) in [(7400, false), (7500, true)] {
        let bytes = build_binary_fbx(version, compress);
        assert!(looks_like_fbx(&bytes));
        let model = cook_fbx_bytes(&bytes).unwrap();
        assert_eq!(model.mesh.vertices.len(), 3, "v{version}");
        assert_eq!(model.mesh.indices, [0, 1, 2], "v{version}");
        assert!(model.mesh.vertices.iter().all(|v| (v.normal[2].abs() - 1.0).abs() < 1e-4));
    }
}

#[test]
fn parses_ascii_fbx_with_material_skin_cluster_and_animation() {
    let ascii = r#"; FBX 7.4.0 project file
Objects:  {
    Geometry: 10, "Geometry::Mesh", "Mesh" {
        Vertices: *12 {
            a: 0,0,0, 1,0,0, 1,1,0, 0,1,0
        }
        PolygonVertexIndex: *4 {
            a: 0,1,2,-4
        }
        LayerElementMaterial: 0 {
            MappingInformationType: "AllSame"
            Materials: *1 {
                a: 0
            }
        }
    }
    Material: 20, "Material::Steel", "" {
        Properties70:  {
            P: "DiffuseColor", "Color", "", "A",0.8,0.8,0.9
            P: "Roughness", "double", "Number", "",0.35
            P: "Metallic", "double", "Number", "",0.9
        }
    }
    Model: 30, "Model::MeshNode", "Mesh" {
    }
    Model: 40, "Model::RootBone", "LimbNode" {
        Properties70:  {
            P: "Lcl Translation", "Lcl Translation", "", "A",0,0,0
        }
    }
    Deformer: 50, "Deformer::Skin", "Skin" {
    }
    Deformer: 51, "Deformer::RootCluster", "Cluster" {
        Indexes: *4 {
            a: 0,1,2,3
        }
        Weights: *4 {
            a: 1.0,1.0,1.0,1.0
        }
        TransformLink: *16 {
            a: 1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1
        }
    }
    AnimationStack: 60, "AnimStack::Bounce", "" {
    }
    AnimationLayer: 61, "AnimLayer::Base", "" {
    }
    AnimationCurveNode: 62, "AnimCurveNode::T", "" {
    }
    AnimationCurve: 63, "AnimCurve::TY", "" {
        KeyTime: *2 {
            a: 0,46186158000
        }
        KeyValueFloat: *2 {
            a: 0.0,2.5
        }
    }
}
Connections:  {
    C: "OO",10,30
    C: "OO",20,30
    C: "OO",50,10
    C: "OO",51,50
    C: "OO",40,51
    C: "OO",61,60
    C: "OO",62,61
    C: "OP",62,40, "Lcl Translation"
    C: "OP",63,62, "d|Y"
}
"#;
    assert!(looks_like_fbx(ascii.as_bytes()));
    let model = cook_fbx_bytes(ascii.as_bytes()).unwrap();
    assert_eq!(model.mesh.indices.len(), 6);
    assert_eq!(model.material.name, "Steel");
    assert!((model.material.roughness - 0.35).abs() < 1e-5);
    assert!((model.material.metallic - 0.9).abs() < 1e-5);

    let skin = model.skin.unwrap().unwrap();
    assert_eq!(skin.joints.len(), 1);
    assert_eq!(skin.joints[0].name, "RootBone");
    assert_eq!(skin.vertices.len(), 6);
    assert_eq!(skin.vertices[0].weights, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(skin.clips.len(), 1);
    assert_eq!(skin.clips[0].name, "Bounce");
    assert!((skin.clips[0].duration - 1.0).abs() < 1e-5);
    let tr = skin.clips[0].tracks[0].translation.as_ref().unwrap();
    assert_eq!(tr.values[1], [0.0, 2.5, 0.0]);
}
