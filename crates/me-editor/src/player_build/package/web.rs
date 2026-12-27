//! Validate the bytes produced by the CLI without executing any project JavaScript.
use super::{ProjectSceneEntry, SINGLE_JS_FILE, WEB_BINDINGS, WEB_WASM, artifact};
use base64::{engine::general_purpose::STANDARD, read::DecoderReader};
use me_project::{contained_file, web_bundle::{self, hdr, host, manifest::{WebFileEntry, WebManifest}}};
use std::{fs::{self, File}, io::{self, BufRead, BufReader, Read}, path::{Path, PathBuf}};

pub(super) fn verify(root: &Path, single: bool, profile: &str, expected: &[ProjectSceneEntry]) -> Result<PathBuf, String> {
    let path = root.join(SINGLE_JS_FILE);
    let json = if single {
        for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
            if entry.map_err(|e| e.to_string())?.file_name() != SINGLE_JS_FILE { return Err("Unexpected extra artifact in the Single JS package.".into()); }
        }
        let header = web_bundle::inspect(&path).map_err(|e| format!("{SINGLE_JS_FILE}: {e}"))?;
        serde_json::from_str::<String>(&header.manifest_literal).map_err(|e| format!("{SINGLE_JS_FILE} manifest literal: {e}"))?
    } else {
        fs::read_to_string(artifact(root, "mengine-web-manifest.json")?).map_err(|e| e.to_string())?
    };
    let manifest = WebManifest::checked(serde_json::from_str(&json)).map_err(|e| format!("Web manifest: {e}"))?;
    if !manifest.build_id.starts_with(&format!("web-wasm-{profile}-")) { return Err("Incorrect Web build profile.".into()); }
    if manifest.startup_build_index != Some(0) || manifest.scenes.len() != expected.len() {
        return Err("Packaged Web startup index or scene count differs from Build Settings.".into());
    }
    for (index, (scene, row)) in manifest.scenes.iter().zip(expected).enumerate() {
        if scene.guid != row.guid.to_string() || Path::new(&scene.source_path) != Path::new(&row.path)
            || Path::new(&scene.bundle_path) != web_bundle::scene_archive(Path::new(&row.path)) || scene.bytes <= 8
        { return Err(format!("Packaged scene {index} differs from the saved build list.")); }
    }
    for required in [WEB_BINDINGS, WEB_WASM] {
        if !manifest.file(required).is_some_and(|file| file.required && !file.vfs && file.bytes > 8) {
            return Err(format!("Missing Web module file: {required}"));
        }
    }
    if manifest.script_entry.as_deref().is_some_and(|path| !path.ends_with(".js") && !path.ends_with(".mjs")) { return Err("Invalid Web script entry.".into()); }
    if single {
        verify_module(&path, &manifest)?;
        return Ok(path);
    }
    for file in &manifest.files {
        let entry = contained_file(root, Path::new(&file.path), "BuildArtifactMissing").map_err(|e| e.to_string())?;
        verify_bytes(file, File::open(entry).map_err(|e| e.to_string())?)?;
    }
    let index = artifact(root, "index.html")?;
    for (file, source) in [(&index, host::directory_html()), (&artifact(root, "mengine-web-host.js")?, host::SCRIPT.to_owned())] {
        if fs::read(file).map_err(|e| e.to_string())? != source.as_bytes() { return Err(format!("Incorrect Web template: {}", file.display())); }
    }
    Ok(index)
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Codec<'a> { Gzip(bool), Transform(&'a str) }

fn verify_module(path: &Path, manifest: &WebManifest) -> Result<(), String> {
    let mut rows = Rows { source: BufReader::new(File::open(path).map_err(|e| e.to_string())?), line: String::new() };
    rows.next(256)?;
    rows.next(64 * 1024 * 1024)?;
    for expected in host::single_preamble(serde_json::to_string).map_err(|e| e.to_string())?.split_inclusive('\n') {
        if rows.next(expected.len() as u64)? != expected { return Err("Incorrect Single JS host.".into()); }
    }
    for file in &manifest.files {
        // Compressed entries are always smaller. Borrow the base64 text, then stream decoded bytes into the digest.
        let limit = file.bytes.saturating_mul(2).saturating_add(6 * file.path.len() as u64 + 64);
        let row = rows.next(limit)?.strip_suffix(",\n").ok_or("Missing Single JS file entry.")?;
        let (path, (codec, data)): (String, (Codec, &str)) = serde_json::from_str(row).map_err(|e| format!("{}: {e}", file.path))?;
        if path != file.path { return Err(format!("Expected Web module file: {}", file.path)); }
        let decoded = DecoderReader::new(data.as_bytes(), &STANDARD);
        match codec {
            Codec::Gzip(false) => verify_bytes(file, decoded)?,
            Codec::Gzip(true) => verify_bytes(file, flate2::read::MultiGzDecoder::new(decoded))?,
            Codec::Transform(hdr::CODEC) if hdr::is_entry(&path) && file.bytes == me_render::prepared_env_hdr_byte_len() as u64 => {
                let mut bytes = Vec::with_capacity(file.bytes as usize + 1);
                flate2::read::MultiGzDecoder::new(decoded).take(file.bytes + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                if !hdr::decode_in_place(&mut bytes) { return Err(format!("Invalid HDR entry: {path}")); }
                verify_bytes(file, bytes.as_slice())?;
            }
            _ => return Err(format!("Unsupported Single JS encoding: {path}")),
        }
    }
    if rows.next(64)? != "]);\n" { return Err("Unexpected Single JS file entry.".into()); }
    let mut loader = String::new();
    rows.source.take(host::LOADER.len() as u64 + 1).read_to_string(&mut loader).map_err(|e| e.to_string())?;
    if loader != host::LOADER { return Err("Incorrect Single JS loader.".into()); }
    Ok(())
}

fn verify_bytes(file: &WebFileEntry, input: impl Read) -> Result<(), String> {
    if valid_bytes(file, input).map_err(|e| format!("{}: {e}", file.path))? { Ok(()) } else { Err(format!("Invalid Web asset: {}", file.path)) }
}

fn valid_bytes(file: &WebFileEntry, mut input: impl Read) -> io::Result<bool> {
    let mut hash = blake3::Hasher::new();
    let mut remaining = file.bytes;
    if file.path == WEB_WASM || file.path.ends_with(".mscene.bin") {
        let mut header = [0; 8];
        input.read_exact(&mut header)?;
        let valid = if file.path == WEB_WASM { &header == b"\0asm\x01\0\0\0" } else { header.starts_with(b"MSCENE") };
        if !valid || remaining <= 8 { return Ok(false); }
        hash.update(&header);
        remaining -= 8;
    }
    if file.path == WEB_BINDINGS {
        let mut bindings = String::new();
        input.take(remaining + 1).read_to_string(&mut bindings)?;
        return Ok(bindings.len() as u64 == remaining && bindings.contains("export function boot_web_player(")
            && bindings.contains("export class WebBundleBuilder") && blake3::hash(bindings.as_bytes()).to_hex().as_str() == file.blake3);
    }
    let bytes = io::copy(&mut input.take(remaining + 1), &mut hash)?;
    Ok(bytes == remaining && hash.finalize().to_hex().as_str() == file.blake3)
}

struct Rows { source: BufReader<File>, line: String }

impl Rows {
    fn next(&mut self, limit: u64) -> Result<&str, String> {
        self.line.clear();
        self.source.by_ref().take(limit).read_line(&mut self.line).map_err(|e| e.to_string())?;
        if !self.line.ends_with('\n') { return Err("Incomplete Single JS package.".into()); }
        Ok(&self.line)
    }
}
