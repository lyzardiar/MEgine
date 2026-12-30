use super::{Part, Settings};
use serde_json::{Value, json};

const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;

pub(super) fn encode(parts: &[Part; 3], albedo_png: &[u8], settings: Settings, trees: u32) -> Result<Vec<u8>, String> {
    let has_forest = !parts[1].positions.is_empty();
    if parts[0].positions.is_empty() || has_forest == parts[2].positions.is_empty() || albedo_png.is_empty() {
        return Err("Invalid terrain GLB parts or missing albedo".into());
    }

    let mut geometry = Geometry::default();
    let part_count = if has_forest { 3 } else { 1 };
    let primitives = parts[..part_count].iter().enumerate().map(|(index, part)| geometry.primitive(part, index)).collect::<Result<Vec<_>, _>>()?;
    let image = geometry.view(None, albedo_png.iter().copied());
    let mut materials = vec![json!({
        "name": "Ground", "pbrMetallicRoughness": {
            "baseColorFactor": [1, 1, 1, 1], "baseColorTexture": { "index": 0 }, "metallicFactor": 0, "roughnessFactor": 1
        }
    })];
    if has_forest {
        for (name, base) in [("Bark", [0.24, 0.125, 0.059, 1.0]), ("Pine Needles", [0.039, 0.165, 0.066, 1.0])] {
            materials.push(json!({ "name": name, "pbrMetallicRoughness": { "baseColorFactor": base, "metallicFactor": 0, "roughnessFactor": 1 } }));
        }
    }

    // The importer only supports REPEAT. Ground UVs already address pixel centers.
    let document = json!({
        "asset": { "version": "2.0", "extras": { "terrain": settings, "planted": trees } },
        "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
        "meshes": [{ "name": "Terrain", "primitives": primitives }],
        "materials": materials, "textures": [{ "source": 0 }],
        "images": [{ "mimeType": "image/png", "bufferView": image }],
        "accessors": geometry.accessors, "bufferViews": geometry.views,
        "buffers": [{ "byteLength": geometry.bin.len() }]
    });
    let document = serde_json::to_vec(&document).map_err(|error| error.to_string())?;
    container(document, geometry.bin)
}

#[derive(Default)]
struct Geometry {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Geometry {
    fn primitive(&mut self, part: &Part, material: usize) -> Result<Value, String> {
        let count = part.positions.len();
        if part.normals.len() != count || (material == 0 && part.uv.len() != count) || (material != 0 && !part.uv.is_empty()) || part.triangles.is_empty() {
            return Err("Invalid terrain GLB geometry lengths".into());
        }

        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for position in &part.positions {
            for (axis, &value) in position.iter().enumerate() {
                if !value.is_finite() { return Err("Non-finite terrain GLB position".into()); }
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }

        let positions = self.attribute(&part.positions, "VEC3");
        self.accessors[positions]["min"] = json!(min);
        self.accessors[positions]["max"] = json!(max);
        let normals = self.attribute(&part.normals, "VEC3");
        let mut attributes = json!({ "POSITION": positions, "NORMAL": normals });
        if !part.uv.is_empty() {
            attributes["TEXCOORD_0"] = json!(self.attribute(&part.uv, "VEC2"));
        }

        let view = self.view(Some(ELEMENT_ARRAY_BUFFER), part.triangles.iter().flatten().flat_map(|index| index.to_le_bytes()));
        let indices = self.accessor(view, UNSIGNED_INT, part.triangles.len() * 3, "SCALAR");
        Ok(json!({ "attributes": attributes, "indices": indices, "material": material, "mode": 4 }))
    }

    fn attribute<const N: usize>(&mut self, values: &[[f32; N]], shape: &str) -> usize {
        let view = self.view(Some(ARRAY_BUFFER), values.iter().flatten().flat_map(|value| value.to_le_bytes()));
        self.accessor(view, FLOAT, values.len(), shape)
    }

    fn view(&mut self, target: Option<u32>, bytes: impl Iterator<Item = u8>) -> usize {
        pad(&mut self.bin, 0);
        let offset = self.bin.len();
        self.bin.extend(bytes);
        let mut view = json!({ "buffer": 0, "byteOffset": offset, "byteLength": self.bin.len() - offset });
        if let Some(target) = target { view["target"] = json!(target); }
        let index = self.views.len();
        self.views.push(view);
        index
    }

    fn accessor(&mut self, view: usize, component_type: u32, count: usize, shape: &str) -> usize {
        let index = self.accessors.len();
        self.accessors.push(json!({ "bufferView": view, "componentType": component_type, "count": count, "type": shape }));
        index
    }
}

fn pad(bytes: &mut Vec<u8>, fill: u8) {
    bytes.resize(bytes.len().next_multiple_of(4), fill);
}

fn container(mut document: Vec<u8>, mut bin: Vec<u8>) -> Result<Vec<u8>, String> {
    pad(&mut document, b' ');
    pad(&mut bin, 0);
    let limit = || "Terrain GLB exceeds 32-bit container size".to_owned();
    let json_len = u32::try_from(document.len()).map_err(|_| limit())?;
    let bin_len = u32::try_from(bin.len()).map_err(|_| limit())?;
    let total = json_len.checked_add(bin_len).and_then(|length| length.checked_add(28)).ok_or_else(limit)?;
    let mut glb = Vec::with_capacity(total as usize);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&total.to_le_bytes());
    glb.extend_from_slice(&json_len.to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.append(&mut document);
    glb.extend_from_slice(&bin_len.to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.append(&mut bin);
    Ok(glb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle(uv: Vec<[f32; 2]>) -> Part {
        Part {
            positions: vec![[-1.0, 0.0, -1.0], [-1.0, 1.0, 1.0], [1.0, 2.0, -1.0]],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            uv,
            triangles: vec![[0, 1, 2]],
        }
    }

    fn u32_at(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[test]
    fn container_aligns_chunks_and_uses_required_padding_bytes() {
        let glb = container(b"{}".to_vec(), vec![27, 3, 5]).unwrap();
        assert_eq!(&glb[..4], b"glTF");
        assert_eq!(u32_at(&glb, 4), 2);
        assert_eq!(u32_at(&glb, 8) as usize, glb.len());
        assert_eq!(u32_at(&glb, 12), 4);
        assert_eq!(&glb[16..24], b"JSON{}  ");
        assert_eq!(u32_at(&glb, 24), 4);
        assert_eq!(&glb[28..], &[b'B', b'I', b'N', 0, 27, 3, 5, 0]);
    }

    #[test]
    fn primitives_keep_local_indices_and_distinct_materials() {
        let settings = Settings::default();
        let image = b"embedded payload";
        let uv = vec![[0.125, 0.25], [0.125, 0.75], [0.875, 0.25]];
        let glb = encode(&[triangle(uv.clone()), triangle(vec![]), triangle(vec![])], image, settings, 1).unwrap();
        let glb = gltf::binary::Glb::from_slice(&glb).unwrap();
        let json: Value = serde_json::from_slice(&glb.json).unwrap();
        let bin = glb.bin.unwrap();

        assert_eq!(json["asset"]["extras"]["terrain"], serde_json::to_value(settings).unwrap());
        assert_eq!(json["asset"]["extras"]["planted"], 1);
        assert_eq!(json["materials"].as_array().unwrap().len(), 3);
        assert_ne!(json["materials"][1]["pbrMetallicRoughness"]["baseColorFactor"], json["materials"][2]["pbrMetallicRoughness"]["baseColorFactor"]);
        let parts = json["meshes"][0]["primitives"].as_array().unwrap();
        assert_eq!(parts.len(), 3);
        let accessors = json["accessors"].as_array().unwrap();
        let views = json["bufferViews"].as_array().unwrap();
        assert!(views.iter().all(|view| view["byteOffset"].as_u64().unwrap() % 4 == 0));
        let data = |accessor: &Value| {
            let view = &views[accessor["bufferView"].as_u64().unwrap() as usize];
            let offset = view["byteOffset"].as_u64().unwrap() as usize;
            let len = view["byteLength"].as_u64().unwrap() as usize;
            &bin[offset..offset + len]
        };
        for (index, part) in parts.iter().enumerate() {
            assert_eq!(part["material"], index);
            assert_eq!(part["attributes"].get("TEXCOORD_0").is_some(), index == 0);
            let indices = &accessors[part["indices"].as_u64().unwrap() as usize];
            assert_eq!(data(indices).chunks_exact(4).map(|chunk| u32_at(chunk, 0)).collect::<Vec<_>>(), [0, 1, 2]);
        }
        let position = &accessors[parts[0]["attributes"]["POSITION"].as_u64().unwrap() as usize];
        assert_eq!(position["min"], json!([-1.0, 0.0, -1.0]));
        assert_eq!(position["max"], json!([1.0, 2.0, 1.0]));
        let uv_accessor = &accessors[parts[0]["attributes"]["TEXCOORD_0"].as_u64().unwrap() as usize];
        assert_eq!(data(uv_accessor), uv.iter().flatten().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>());
        let image_view = &json["images"][0]["bufferView"];
        assert_eq!(data(&json!({ "bufferView": image_view })), image);
    }

    #[test]
    fn omits_forest_primitive_and_material_tables_when_empty() {
        let parts = [triangle(vec![[0.5, 0.5]; 3]), Part::default(), Part::default()];
        let glb = encode(&parts, b"embedded payload", Settings::default(), 0).unwrap();
        let glb = gltf::binary::Glb::from_slice(&glb).unwrap();
        let json: Value = serde_json::from_slice(&glb.json).unwrap();
        assert_eq!(json["meshes"][0]["primitives"].as_array().unwrap().len(), 1);
        assert_eq!(json["materials"].as_array().unwrap().len(), 1);
    }
}
