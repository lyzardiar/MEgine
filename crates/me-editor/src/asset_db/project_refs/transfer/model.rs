use super::disk;
use std::{fs::File, io::Read, path::Path};

pub(super) fn supports(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("gltf")
            || ext.eq_ignore_ascii_case("glb")
            || ext.eq_ignore_ascii_case("obj")
            || ext.eq_ignore_ascii_case("fbx")
    })
}

pub(super) fn visit(name: &str, path: &Path, remaining: &mut u64, mut emit: impl FnMut(&str, &str) -> Result<(), String>) -> Result<(), String> {
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("fbx")) {
        return Ok(());
    }
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("obj")) {
        let base_dir = path.parent().ok_or("Missing model folder")?;
        let canon_base = std::fs::canonicalize(base_dir).unwrap_or_else(|_| base_dir.to_path_buf());
        let mut prefix = name.split('/').collect::<Vec<_>>();
        prefix.pop();
        for companion in me_asset::obj_import::obj_companion_files(path) {
            let rel_tail = companion
                .strip_prefix(&canon_base)
                .or_else(|_| companion.strip_prefix(base_dir))
                .map_err(|_| super::contextual("OBJ companion", "Companion escapes model directory"))?;
            let mut parts = prefix.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
            for part in rel_tail.components() {
                parts.push(part.as_os_str().to_string_lossy().into_owned());
            }
            emit("OBJ companion", &parts.join("/"))?;
        }
        return Ok(());
    }
    let doc = if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) {
        read_glb(path, remaining)?
    } else {
        decode(&disk::read_document(path, remaining)?)?
    };
    let mut reference = |label: &str, uri: &str| {
        if uri.starts_with("data:") { return Ok(()); }
        let relative = asset_uri(name, path, uri).map_err(|err| super::contextual(label, err))?;
        emit(label, &relative)
    };
    for buffer in doc.buffers() {
        if let gltf::buffer::Source::Uri(uri) = buffer.source() { reference("glTF buffer", uri)?; }
    }
    for image in doc.images() {
        if let gltf::image::Source::Uri { uri, .. } = image.source() { reference("glTF image", uri)?; }
    }
    Ok(())
}

fn decode(bytes: &[u8]) -> Result<gltf::Document, String> {
    let json = serde_json::from_slice(bytes).map_err(|err| err.to_string())?;
    gltf::Document::from_json(json).map_err(|err| err.to_string())
}

fn read_glb(path: &Path, remaining: &mut u64) -> Result<gltf::Document, String> {
    let length = disk::check(path, false)?;
    let mut file = File::open(path).map_err(|err| err.to_string())?;
    let mut header = [0; 20];
    file.read_exact(&mut header).map_err(|err| err.to_string())?;
    let field = |offset: usize| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
    let json_size = u64::from(field(12));
    if &header[..4] != b"glTF" || field(4) != 2 || u64::from(field(8)) != length
        || &header[16..] != b"JSON" || json_size % 4 != 0 || json_size + 20 > length {
        return Err("Invalid GLB 2 header or JSON chunk".into());
    }
    disk::reserve_size(json_size, disk::DOCUMENT_LIMIT, remaining)?;
    let mut bytes = vec![0; json_size as usize];
    file.read_exact(&mut bytes).map_err(|err| err.to_string())?;
    let doc = decode(&bytes)?;
    let tail = length - 20 - json_size;
    let embedded = doc.buffers().find(|buffer| matches!(buffer.source(), gltf::buffer::Source::Bin));
    if tail != 0 || embedded.is_some() {
        let mut chunk = [0; 8];
        file.read_exact(&mut chunk).map_err(|err| err.to_string())?;
        let size = u64::from(u32::from_le_bytes(chunk[..4].try_into().unwrap()));
        if &chunk[4..] != b"BIN\0" || size % 4 != 0 || size + 8 != tail
            || embedded.is_some_and(|buffer| size < buffer.length() as u64 || size - buffer.length() as u64 > 3) {
            return Err("Invalid GLB binary buffer".into());
        }
    }
    Ok(doc)
}

fn asset_uri(name: &str, path: &Path, uri: &str) -> Result<String, String> {
    if uri.len() > 12_288 || uri.contains([':', '?', '#', '\\']) { return Err("Invalid relative asset URI".into()); }
    let mut bytes = Vec::with_capacity(uri.len());
    let mut input = uri.bytes();
    while let Some(byte) = input.next() {
        let byte = if byte == b'%' {
            let mut hex = || input.next().and_then(|b| char::from(b).to_digit(16)).map(|b| b as u8).ok_or("Invalid escape in asset URI");
            hex()? * 16 + hex()?
        } else { byte };
        bytes.push(byte);
    }
    let uri = std::str::from_utf8(&bytes).map_err(|err| err.to_string())?;
    if uri.contains([':', '\\', '\0']) { return Err("Invalid relative asset URI".into()); }
    let mut parts: Vec<_> = name.split('/').collect();
    parts.pop();
    let mut absolute = path.parent().ok_or("Missing model folder")?.to_owned();
    for part in uri.split('/') {
        match part {
            "" => return Err("Empty component in asset URI".into()),
            "." => continue,
            ".." => {
                if parts.len() == 1 { return Err("Asset URI escapes assets/".into()); }
                disk::check(&absolute, true)?;
                absolute.pop();
                parts.pop();
            }
            _ => { absolute.push(part); parts.push(part); }
        }
    }
    let relative = parts.join("/");
    if relative.len() > 4096 || me_project::relative_path(Path::new(&relative)).is_err() {
        return Err("Invalid project path in asset URI".into());
    }
    Ok(relative)
}
