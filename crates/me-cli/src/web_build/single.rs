//! Pack the same indexed assets as a directory build into an importable ES module.
use super::{Profile, WebBuildError};
use crate::toolchain_check::{BINDINGS_WASM, gzip_wasm};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::GzEncoder};
use me_project::{ProjectError, StagingDir, web_bundle};
use std::{collections::HashMap, fs, io::{self, Write}, path::{Path, PathBuf}};

pub(super) fn revision(path: &Path) -> io::Result<Option<blake3::Hash>> {
    match web_bundle::inspect(path) {
        Ok(header) => Ok(Some(header.digest)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io::Error::new(error.kind(), format!("{}: refusing to overwrite an unrelated or changed file ({error})", path.display()))),
    }
}

pub(super) fn publish<T>(output: &Path, previous: Option<blake3::Hash>, profile: Profile, assemble: impl FnOnce(&Path) -> Result<(T, PathBuf), WebBuildError>) -> Result<(T, usize), WebBuildError> {
    let parent = output.parent().ok_or_else(|| WebBuildError::io("missing output parent"))?;
    fs::create_dir_all(parent).map_err(WebBuildError::io)?;
    let stage = StagingDir::new(parent).map_err(WebBuildError::io)?;
    let (summary, manifest) = assemble(stage.path())?;
    crate::physics_material_pack::reject_loose_sources(stage.path())?;
    let text = fs::read_to_string(manifest).map_err(WebBuildError::io)?;
    let module = encode(stage.path(), &text, profile)?;
    me_project::atomic_bytes_checked(output, stage.path(), module.as_bytes(), previous.is_some(), || {
        let changed = || ProjectError::at("OutputChanged", output, "Web module changed during export");
        if revision(output).map_err(|_| changed())? != previous { return Err(changed()); }
        Ok(())
    }).map_err(WebBuildError::io)?;
    Ok((summary, module.len()))
}

fn encode(stage: &Path, manifest: &str, profile: Profile) -> Result<String, WebBuildError> {
    let index = web_bundle::manifest::WebManifest::checked(serde_json::from_str(manifest)).map_err(WebBuildError::io)?;
    let quote = |s: &str| serde_json::to_string(s).map_err(WebBuildError::io);
    let mut js = web_bundle::begin(&quote(manifest)?);
    js.push_str(&web_bundle::host::single_preamble(quote)?);
    let mut entities: HashMap<_, (&str, usize)> = HashMap::new();
    for file in &index.files {
        let relative = me_project::relative_path(Path::new(&file.path)).map_err(WebBuildError::io)?;
        let path = crate::font_pack::regular_source(stage, &relative)?.ok_or_else(|| WebBuildError::io(format!("missing staged asset {}", file.path)))?;
        let raw = fs::read(path).map_err(WebBuildError::io)?;
        if raw.len() as u64 != file.bytes || blake3::hash(&raw).to_hex().as_str() != file.blake3 {
            return Err(WebBuildError::io(format!("staged asset changed: {}", file.path)));
        }
        let key = web_bundle::single_ref_kind(file).map(|kind| (file.blake3.as_str(), file.bytes, kind));
        let path = quote(&file.path)?;
        if let Some(&(source, inline_len)) = key.and_then(|key| entities.get(&key)) {
            let reference = format!(r#"["{}",{}]"#, web_bundle::SINGLE_REF_CODEC, quote(source)?);
            if reference.len() + 64 <= inline_len {
                js.push_str(&format!("[{path},{reference}],\n"));
                continue;
            }
        }
        // Independent streams keep deferred scenes compressed until the player asks for them.
        let gzip = if raw.len() < 512 { Vec::new() } else if file.path == BINDINGS_WASM {
            gzip_wasm(&raw, profile)?
        } else {
            gzip_bytes(&raw, compression(profile, &file.path))?
        };
        let (codec, bytes) = if !gzip.is_empty() && gzip.len() < raw.len() { ("true", gzip.as_slice()) } else { ("false", raw.as_slice()) };
        let hdr_gzip = if profile == Profile::Release && web_bundle::hdr::is_entry(&file.path) && raw.len() == me_render::prepared_env_hdr_byte_len()
            && let Some(encoded) = web_bundle::hdr::encode(&raw) {
            Some(gzip_bytes(&encoded, Compression::fast())?)
        } else { None };
        let (codec, bytes) = match hdr_gzip.as_deref() {
            Some(encoded) if encoded.len().div_ceil(3) * 4 + web_bundle::hdr::CODEC.len() + 2 < bytes.len().div_ceil(3) * 4 + codec.len() =>
                (quote(web_bundle::hdr::CODEC)?, encoded),
            _ => (codec.to_owned(), bytes),
        };
        if let Some(key) = key {
            let inline_len = codec.len() + bytes.len().div_ceil(3) * 4 + 5;
            entities.entry(key).or_insert((file.path.as_str(), inline_len));
        }
        js.push_str(&format!("[{path},[{codec},\""));
        STANDARD.encode_string(bytes, &mut js);
        js.push_str("\"]],\n");
    }
    js.push_str("]);\n");
    js.push_str(web_bundle::host::LOADER);
    web_bundle::seal(&mut js);
    Ok(js)
}

fn compression(profile: Profile, path: &str) -> Compression {
    let geometry = path.ends_with(".mcook") || path.ends_with(".mscene.bin")
        || Path::new(path).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb"));
    if profile == Profile::Release && geometry { Compression::default() } else { Compression::fast() }
}

fn gzip_bytes(bytes: &[u8], compression: Compression) -> Result<Vec<u8>, WebBuildError> {
    let mut encoder = GzEncoder::new(Vec::new(), compression);
    encoder.write_all(bytes).map_err(WebBuildError::io)?;
    encoder.finish().map_err(WebBuildError::io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn single_js_compression_tracks_profile_and_payload_type() {
        for path in ["assets/level.mscene.bin", "cache/mesh.mcook", "assets/Robot.GLB"] {
            assert_eq!(compression(Profile::Release, path), Compression::default());
            assert_eq!(compression(Profile::Debug, path), Compression::fast());
        }
        for path in ["assets/body.glb.meta", "assets/map.bin", "cache/sky.environment.rgba16f", "cache/image.albedo"] {
            assert_eq!(compression(Profile::Release, path), Compression::fast());
        }
    }

    #[test]
    fn single_js_reuses_large_entities_and_checks_every_staged_copy() {
        let stage = StagingDir::new(&std::env::temp_dir()).unwrap();
        fs::create_dir(stage.path().join("assets")).unwrap();
        let paths = [
            "assets/a.albedo", "assets/b.albedo", "assets/c.environment.rgba16f", "assets/d.environment.rgba16f",
            "assets/e.albedo", "assets/f.albedo",
        ];
        let large: Vec<u8> = (0..=255).cycle().take(4096).collect();
        let small = [0; 512];
        let mut files = Vec::new();
        let mut total = 0;
        for (index, path) in paths.iter().enumerate() {
            let bytes = if index < 4 { &large[..] } else { &small[..] };
            fs::write(stage.path().join(path), bytes).unwrap();
            files.push(json!({"path": path, "bytes": bytes.len(), "blake3": blake3::hash(bytes).to_hex().as_str(), "required": index != 0, "vfs": true}));
            total += bytes.len();
        }
        let manifest = json!({
            "schema_version": 1, "project_name": "Duplicate assets", "engine_version": "test", "build_id": "test",
            "target": "web-wasm", "graphics_api": "webgpu", "startup_scene": paths[1],
            "total_bytes": total, "required_bytes": total - large.len(), "scenes": [], "files": files,
        }).to_string();
        let js = encode(stage.path(), &manifest, Profile::Debug).unwrap();
        assert!(js.contains(r#"["assets/b.albedo",["ref","assets/a.albedo"]],"#));
        assert!(js.contains(r#"["assets/d.environment.rgba16f",["ref","assets/c.environment.rgba16f"]],"#));
        assert_eq!(js.lines().filter(|line| line.contains(r#",["ref","#)).count(), 2);

        fs::write(stage.path().join(paths[1]), vec![0; large.len()]).unwrap();
        assert!(encode(stage.path(), &manifest, Profile::Debug).is_err());
    }
}
