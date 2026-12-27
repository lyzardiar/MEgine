//! Pack the same indexed assets as a directory build into an importable ES module.
use super::{Profile, WebBuildError};
use crate::toolchain_check::BINDINGS_WASM;
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::GzEncoder};
use me_project::{ProjectError, StagingDir, web_bundle};
use serde::Deserialize;
use std::{fs, io::{self, Write}, path::{Path, PathBuf}};

#[derive(Deserialize)]
struct Index { files: Vec<Entry> }

#[derive(Deserialize)]
struct Entry { path: String, bytes: u64, blake3: String }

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
    let index: Index = serde_json::from_str(manifest).map_err(WebBuildError::io)?;
    let quote = |s: &str| serde_json::to_string(s).map_err(WebBuildError::io);
    let mut js = web_bundle::begin(&quote(manifest)?);
    let html = include_str!("../web_host/index.html");
    let (head, _) = html.split_once("<script>").expect("Web report bootstrap");
    let runtime = concat!(include_str!("../web_host/report.js"), "\nif (window.__MENGINE_LAUNCH_REPORT__.status === 'Booting') {\n", include_str!("../web_host/host.js"), "\n}\n");
    js.push_str(&format!("const html = {};\nconst runtime = {};\nconst files = new Map([\n", quote(&format!("{head}</body></html>"))?, quote(runtime)?));
    for file in index.files {
        let relative = me_project::relative_path(Path::new(&file.path)).map_err(WebBuildError::io)?;
        let path = crate::font_pack::regular_source(stage, &relative)?.ok_or_else(|| WebBuildError::io(format!("missing staged asset {}", file.path)))?;
        let raw = fs::read(path).map_err(WebBuildError::io)?;
        if raw.len() as u64 != file.bytes || blake3::hash(&raw).to_hex().as_str() != file.blake3 {
            return Err(WebBuildError::io(format!("staged asset changed: {}", file.path)));
        }
        // Independent streams keep deferred scenes compressed until the player asks for them.
        let mut gzip = Vec::new();
        if raw.len() >= 512 {
            let compression = if profile == Profile::Release && file.path == BINDINGS_WASM { Compression::default() } else { Compression::fast() };
            let mut encoder = GzEncoder::new(&mut gzip, compression);
            encoder.write_all(&raw).map_err(WebBuildError::io)?;
            encoder.finish().map_err(WebBuildError::io)?;
        }
        let compressed = !gzip.is_empty() && gzip.len() < raw.len();
        js.push_str(&format!("[{},[{},\"", quote(&file.path)?, compressed));
        STANDARD.encode_string(if compressed { &gzip } else { &raw }, &mut js);
        js.push_str("\"]],\n");
    }
    js.push_str("]);\n");
    js.push_str(include_str!("../web_host/single.js"));
    web_bundle::seal(&mut js);
    Ok(js)
}
