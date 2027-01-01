//! Resolve PBR materials for the primitives that this cooked mesh contains.
#[cfg(feature = "gltf-import")]
use super::Source;
#[cfg(feature = "gltf-import")]
use gltf::json::{self, validation::Checked::Valid};
#[cfg(feature = "gltf-import")]
use std::path::Component;
use std::{collections::HashMap, io::Cursor, sync::{Arc, Mutex, OnceLock, Weak}};
#[cfg(feature = "gltf-import")]
use std::{io::Read, path::Path};

const MAX_ENCODED: usize = 8 << 20;
const MAX_EDGE: u32 = 4096;
const MAX_PIXELS: u64 = 4 << 20;

#[derive(Clone, Debug)]
pub struct ModelAlbedo {
    pub digest: [u8; 32],
    bytes: Arc<Vec<u8>>,
    format: image::ImageFormat,
}

impl ModelAlbedo {
    pub fn from_encoded(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.len() > MAX_ENCODED { return Err("Encoded base map exceeds 8 MiB".into()); }
        let format = image::guess_format(&bytes).map_err(|e| e.to_string())?;
        if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) { return Err("Only PNG and JPEG base maps are supported".into()); }
        let (w, h) = bounded_reader(&bytes, format).into_dimensions().map_err(|e| e.to_string())?;
        if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE || u64::from(w) * u64::from(h) > MAX_PIXELS {
            return Err("Base map exceeds the 4096-edge or 4-megapixel limit".into());
        }
        // Directory imports can load many models concurrently. Share equal images and keep a
        // process bound on live encoded bytes, independently of the device's texture layer limit.
        static IMAGES: OnceLock<Mutex<HashMap<[u8; 32], (usize, Weak<Vec<u8>>)>>> = OnceLock::new();
        let digest = *blake3::hash(&bytes).as_bytes();
        let mut images = IMAGES.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
        if let Some(existing) = images.get(&digest).and_then(|(_, weak)| weak.upgrade()) {
            return Ok(Self { digest, bytes: existing, format });
        }
        images.retain(|_, (_, weak)| weak.strong_count() != 0);
        let used: usize = images.values().map(|(length, _)| *length).sum();
        if images.len() >= 2048 || used + bytes.len() > 128 << 20 {
            return Err("model base-map residency limit reached (128 MiB or 2048 unique images)".into());
        }
        let bytes = Arc::new(bytes);
        images.insert(digest, (bytes.len(), Arc::downgrade(&bytes)));
        Ok(Self { digest, bytes, format })
    }

    #[cfg(feature = "gltf-import")]
    pub(super) fn into_validated_bytes(self) -> Option<Vec<u8>> {
        self.decode().ok()?;
        Some(Arc::unwrap_or_clone(self.bytes))
    }

    pub fn encoded_bytes(&self) -> &[u8] { self.bytes.as_slice() }

    pub fn decode(&self) -> Result<image::RgbaImage, String> {
        bounded_reader(self.bytes.as_slice(), self.format).decode().map(|img| img.into_rgba8()).map_err(|e| e.to_string())
    }
}

fn bounded_reader(bytes: &[u8], format: image::ImageFormat) -> image::ImageReader<Cursor<&[u8]>> {
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    reader
}

#[derive(Clone, Debug, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct ModelMaterial {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub alpha_cutoff: f32,
    pub blend: bool,
    pub double_sided: bool,
    #[rkyv(with = rkyv::with::Skip)]
    pub albedo: Option<ModelAlbedo>,
    pub notes: Vec<String>,
}

impl Default for ModelMaterial {
    fn default() -> Self {
        Self { name: "Default glTF material".into(), base_color: [1.0; 4], metallic: 1.0,
            roughness: 1.0, emissive: [0.0; 3], alpha_cutoff: 0.0, blend: false, double_sided: false,
            albedo: None, notes: Vec::new() }
    }
}

#[cfg(feature = "gltf-import")]
impl ModelMaterial {
    fn fallback(reason: &str) -> Self {
        Self { name: "Neutral fallback".into(), metallic: 0.0, notes: vec![reason.into()], ..Self::default() }
    }
}

#[cfg(feature = "gltf-import")]
impl Source {
    pub(super) fn material_slots(&self, skin_index: u32) -> (Vec<ModelMaterial>, Vec<u32>) {
        let root = self.document.as_json();
        let (bound, _) = self.bound_meshes(skin_index);
        let whole_document = !bound.contains(&true);
        let primitives = root.meshes.iter().enumerate().filter(|(i, _)| whole_document || bound[*i])
            .flat_map(|(_, mesh)| mesh.primitives.iter());
        let mut slots = HashMap::new();
        let mut sources = Vec::new();
        let mut primitive_slots = Vec::new();
        for primitive in primitives {
            let material = primitive.material.map(|index| index.value());
            let slot = *slots.entry(material).or_insert_with(|| {
                let slot = sources.len();
                sources.push((material, true));
                slot
            });
            sources[slot].1 &= primitive.attributes.contains_key(&Valid(json::mesh::Semantic::TexCoords(0)));
            primitive_slots.push(slot as u32);
        }
        (sources.into_iter().map(|(material, has_uv)| self.material(material, has_uv)).collect(), primitive_slots)
    }

    fn material(&self, index: Option<usize>, has_uv: bool) -> ModelMaterial {
        let Some(index) = index else { return ModelMaterial::default(); };
        let root = self.document.as_json();
        let Some(source) = root.materials.get(index) else { return ModelMaterial::fallback("Invalid primitive material reference."); };
        let pbr = &source.pbr_metallic_roughness;
        let mut mat = ModelMaterial {
            name: source.name.clone().unwrap_or_else(|| format!("Material #{index}")),
            base_color: pbr.base_color_factor.0, metallic: pbr.metallic_factor.0, roughness: pbr.roughness_factor.0,
            emissive: source.emissive_factor.0, double_sided: source.double_sided, ..Default::default()
        };
        match source.alpha_mode {
            Valid(json::material::AlphaMode::Opaque) => mat.base_color[3] = 1.0,
            Valid(json::material::AlphaMode::Mask) => mat.alpha_cutoff = source.alpha_cutoff.as_ref().map_or(0.5, |cutoff| cutoff.0),
            Valid(json::material::AlphaMode::Blend) => {
                mat.blend = true;
                mat.notes.push("BLEND uses the engine's transparent PBR pass.".into());
            }
            _ => return ModelMaterial::fallback("Invalid alpha mode."),
        }
        if mat.alpha_cutoff > 1.0 {
            // glTF permits cutoffs above one, so every fragment must fail the mask.
            mat.base_color[3] = 0.0;
            mat.alpha_cutoff = 1.0;
        } else if mat.alpha_cutoff > 0.0 && mat.alpha_cutoff <= 0.001 {
            mat.notes.push("The renderer treats mask cutoffs up to 0.001 as opaque.".into());
        }
        if !mat.base_color.iter().chain([&mat.metallic, &mat.roughness, &mat.alpha_cutoff]).all(|v| v.is_finite() && (0.0..=1.0).contains(v))
            || !mat.emissive.iter().all(|v| v.is_finite() && *v >= 0.0)
        {
            return ModelMaterial::fallback("Invalid PBR factors or unsupported alpha cutoff.");
        }
        let has_emissive_ext = root
            .extensions_used
            .iter()
            .any(|ext| ext == "KHR_materials_emissive_strength");
        if mat.emissive.iter().any(|&v| v > 1.0) {
            mat.notes.push("HDR emissive factor (> 1.0) preserved.".into());
        } else if has_emissive_ext && mat.emissive.iter().any(|&v| v > 0.0) {
            mat.notes.push("Document declares KHR_materials_emissive_strength; base emissive factor preserved.".into());
        }
        let mut has_aux_texture = false;
        if let Some(nt) = &source.normal_texture {
            has_aux_texture = true;
            mat.notes.push(format!(
                "Normal map slot: texture={}, uv={}, scale={:.3}.",
                nt.index.value(),
                nt.tex_coord,
                nt.scale
            ));
        }
        if let Some(ot) = &source.occlusion_texture {
            has_aux_texture = true;
            mat.notes.push(format!(
                "Occlusion map slot: texture={}, uv={}, strength={:.3}.",
                ot.index.value(),
                ot.tex_coord,
                ot.strength.0
            ));
        }
        if let Some(et) = &source.emissive_texture {
            has_aux_texture = true;
            mat.notes.push(format!(
                "Emissive map slot: texture={}, uv={}.",
                et.index.value(),
                et.tex_coord
            ));
        }
        if has_aux_texture {
            mat.notes.push("Only the base-color texture is bound. Other slots use scalar factors.".into());
        }
        if let Some(info) = &pbr.metallic_roughness_texture {
            match self.sample_metallic_roughness(info) {
                Ok((mean_g, mean_b)) => {
                    mat.roughness = (pbr.roughness_factor.0 * mean_g).clamp(0.04, 1.0);
                    mat.metallic = (pbr.metallic_factor.0 * mean_b).clamp(0.0, 1.0);
                    mat.notes.push("Metallic-roughness map averaged into scalar factors.".into());
                }
                Err(error) => {
                    mat.metallic = 0.0;
                    mat.roughness = pbr.roughness_factor.0.clamp(0.04, 1.0);
                    mat.notes.push(format!("Metallic-roughness map unavailable: {error}. Falling back to dielectric metallic=0."));
                }
            }
        }
        if let Some(info) = &pbr.base_color_texture {
            match self.albedo(info, has_uv) {
                Ok((image, wrap_note)) => {
                    mat.albedo = Some(image);
                    if let Some(note) = wrap_note {
                        mat.notes.push(note);
                    }
                }
                Err(error) => mat.notes.push(format!("Base map unavailable: {error}. Using the base-color factor.")),
            }
        }
        mat
    }

    fn sample_metallic_roughness(&self, info: &json::texture::Info) -> Result<(f32, f32), String> {
        let bytes = self.image_bytes(info)?;
        let format = image::guess_format(&bytes).map_err(|e| e.to_string())?;
        if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
            return Err("Only PNG and JPEG metallic-roughness maps are supported".into());
        }
        let (w, h) = bounded_reader(&bytes, format).into_dimensions().map_err(|e| e.to_string())?;
        if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE || u64::from(w) * u64::from(h) > MAX_PIXELS {
            return Err("Metallic-roughness map exceeds the 4096-edge or 4-megapixel limit".into());
        }
        let img = bounded_reader(&bytes, format).decode().map_err(|e| e.to_string())?.into_rgba8();
        Ok(mean_metallic_roughness(&img))
    }

    fn albedo(&self, info: &json::texture::Info, has_uv: bool) -> Result<(ModelAlbedo, Option<String>), String> {
        let root = self.document.as_json();
        if info.tex_coord != 0 || !has_uv { return Err("every primitive needs TEXCOORD_0".into()); }
        if root.extensions_used.iter().any(|ext| ext == "KHR_texture_transform") {
            return Err("texture transforms are unsupported for this document".into());
        }
        let tex = root.textures.get(info.index.value()).ok_or("missing texture")?;
        let mut wrap_note = None;
        if let Some(index) = tex.sampler {
            let sampler = root.samplers.get(index.value()).ok_or("missing sampler")?;
            let valid_wrap = |w: &json::validation::Checked<json::texture::WrappingMode>| {
                matches!(
                    w,
                    Valid(
                        json::texture::WrappingMode::Repeat
                            | json::texture::WrappingMode::ClampToEdge
                            | json::texture::WrappingMode::MirroredRepeat
                    )
                )
            };
            if !valid_wrap(&sampler.wrap_s) || !valid_wrap(&sampler.wrap_t) {
                return Err("unsupported sampler wrapping mode".into());
            }
            let non_repeat = !matches!(sampler.wrap_s, Valid(json::texture::WrappingMode::Repeat))
                || !matches!(sampler.wrap_t, Valid(json::texture::WrappingMode::Repeat));
            if non_repeat {
                wrap_note = Some(format!(
                    "Sampler wrapping ({:?}, {:?}) preserved as hint; default runtime sampler uses Repeat.",
                    sampler.wrap_s, sampler.wrap_t
                ));
            }
        }
        Ok((ModelAlbedo::from_encoded(self.image_bytes(info)?)?, wrap_note))
    }

    fn image_bytes(&self, info: &json::texture::Info) -> Result<Vec<u8>, String> {
        let root = self.document.as_json();
        let tex = root.textures.get(info.index.value()).ok_or("missing texture")?;
        let image = root.images.get(tex.source.value()).ok_or("missing image")?;
        match (&image.uri, image.buffer_view) {
            (Some(uri), None) => uri_bytes(self.directory.as_deref(), uri),
            (None, Some(index)) => {
                let view = root.buffer_views.get(index.value()).ok_or("missing image buffer view")?;
                let offset = usize::try_from(view.byte_offset.as_ref().map_or(0, |off| off.0)).map_err(|_| "image offset overflow")?;
                let len = usize::try_from(view.byte_length.0).map_err(|_| "image length overflow")?;
                if len > MAX_ENCODED { return Err("encoded image exceeds 8 MiB".into()); }
                self.buffers.get(view.buffer.value()).and_then(|buf| buf.get(offset..offset.checked_add(len)?))
                    .ok_or_else(|| "image buffer view is out of bounds".to_string()).map(Vec::from)
            }
            _ => Err("invalid image source".into()),
        }
    }
}

#[cfg(feature = "gltf-import")]
fn mean_metallic_roughness(img: &image::RgbaImage) -> (f32, f32) {
    let (w, h) = img.dimensions();
    let total = u64::from(w) * u64::from(h);
    let step = ((total as f64 / 16_384.0).sqrt().ceil() as usize).max(1);
    let (mut g_sum, mut b_sum, mut count) = (0u64, 0u64, 0u64);
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let pixel = img.get_pixel(x, y);
            g_sum += u64::from(pixel[1]);
            b_sum += u64::from(pixel[2]);
            count += 1;
        }
    }
    let denom = (count.max(1) as f64) * 255.0;
    ((g_sum as f64 / denom) as f32, (b_sum as f64 / denom) as f32)
}

#[cfg(feature = "gltf-import")]
fn uri_bytes(directory: Option<&Path>, uri: &str) -> Result<Vec<u8>, String> {
    if uri.starts_with("data:") {
        let (prefix, encoded) = uri.split_once(',').ok_or("invalid image data URI")?;
        if !matches!(prefix, "data:image/png;base64" | "data:image/jpeg;base64") { return Err("unsupported data URI format".into()); }
        if encoded.len() > MAX_ENCODED.div_ceil(3) * 4 { return Err("encoded image exceeds 8 MiB".into()); }
        let mut data = gltf::buffer::Data::from_source_and_blob(gltf::buffer::Source::Uri(uri), directory, &mut None).map_err(|e| e.to_string())?;
        data.0.truncate(encoded.trim_end_matches('=').len() * 6 / 8);
        if data.0.len() > MAX_ENCODED { return Err("encoded image exceeds 8 MiB".into()); }
        return Ok(data.0);
    }
    let uri = urlencoding::decode(uri).map_err(|e| e.to_string())?;
    let relative = Path::new(uri.as_ref());
    if uri.contains([':', '\\', '?', '#']) || relative.components().any(|p| !matches!(p, Component::Normal(_) | Component::CurDir)) {
        return Err("expected an image relative to the model directory".into());
    }
    let directory = directory.ok_or("expected an embedded GLB image")?.canonicalize().map_err(|e| e.to_string())?;
    let path = directory.join(relative).canonicalize().map_err(|e| e.to_string())?;
    if !path.starts_with(&directory) { return Err("image resolves outside the model directory".into()); }
    if !path.is_file() { return Err("expected a regular image file".into()); }
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_ENCODED as u64 { return Err("expected a regular image of at most 8 MiB".into()); }
    let mut data = Vec::with_capacity(meta.len() as usize);
    (&mut file).take(MAX_ENCODED as u64 + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() > MAX_ENCODED { return Err("encoded image exceeds 8 MiB".into()); }
    Ok(data)
}

#[cfg(all(test, feature = "gltf-import", feature = "image-png"))]
mod tests {
    use super::super::cook_glb_model_bytes;

    fn make_glb(json_str: &str, bin: &[u8]) -> Vec<u8> {
        let mut json_bytes = json_str.as_bytes().to_vec();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let mut bin_bytes = bin.to_vec();
        while bin_bytes.len() % 4 != 0 {
            bin_bytes.push(0);
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&json_bytes);
        out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin_bytes);
        out
    }

    fn minimal_bin_with_png() -> (Vec<u8>, usize, usize) {
        let mut bin = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        for v in [0.0f32, 0.0, 1.0, 0.0, 0.0, 1.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        bin.resize(bin.len().next_multiple_of(4), 0);
        let img_offset = bin.len();
        let mut png = Vec::new();
        image::ImageEncoder::write_image(
            image::codecs::png::PngEncoder::new(&mut png),
            &[255, 128, 64, 255],
            1,
            1,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
        let img_len = png.len();
        bin.extend_from_slice(&png);
        (bin, img_offset, img_len)
    }

    #[test]
    fn preserves_hdr_emissive_non_repeat_sampler_and_aux_slot_notes() {
        let (bin, img_offset, img_len) = minimal_bin_with_png();
        let doc = serde_json::json!({
            "asset": { "version": "2.0" },
            "extensionsUsed": ["KHR_materials_emissive_strength"],
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 24 },
                { "buffer": 0, "byteOffset": 60, "byteLength": 6 },
                { "buffer": 0, "byteOffset": img_offset, "byteLength": img_len }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0] },
                { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2" },
                { "bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR" }
            ],
            "images": [{ "bufferView": 3, "mimeType": "image/png" }],
            "samplers": [{ "wrapS": 33071, "wrapT": 33648 }],
            "textures": [{ "source": 0, "sampler": 0 }],
            "materials": [{
                "name": "Neon",
                "emissiveFactor": [2.5, 0.5, 0.1],
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.8, 0.9, 1.0, 1.0],
                    "metallicFactor": 0.1,
                    "roughnessFactor": 0.4,
                    "baseColorTexture": { "index": 0 }
                },
                "normalTexture": { "index": 0, "scale": 0.75 },
                "occlusionTexture": { "index": 0, "strength": 0.6 },
                "emissiveTexture": { "index": 0 }
            }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "TEXCOORD_0": 1 }, "indices": 2, "material": 0 }] }],
            "nodes": [{ "mesh": 0 }],
            "scenes": [{ "nodes": [0] }],
            "scene": 0
        });
        let model = cook_glb_model_bytes(&make_glb(&doc.to_string(), &bin), 0).unwrap();
        let mat = &model.material;
        assert_eq!(mat.name, "Neon");
        assert_eq!(mat.emissive, [2.5, 0.5, 0.1]);
        assert!(mat.albedo.is_some(), "ClampToEdge/MirroredRepeat must not drop albedo");
        assert!(mat.notes.iter().any(|n| n.contains("HDR emissive")));
        assert!(mat.notes.iter().any(|n| n.contains("ClampToEdge")));
        assert!(mat.notes.iter().any(|n| n.contains("Normal map slot:") && n.contains("scale=0.750")));
        assert!(mat.notes.iter().any(|n| n.contains("Occlusion map slot:") && n.contains("strength=0.600")));
        assert!(mat.notes.iter().any(|n| n.contains("Emissive map slot:")));
    }
}
