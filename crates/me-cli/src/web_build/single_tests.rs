use super::*;
use crate::web_build::modules::WEB_SDK_PATH;

fn reject_before_compile(flags: &[String]) -> String {
    run_with_bindings(flags, |_| -> Result<fn(&Path) -> Result<(), WebBuildError>, _> {
        panic!("invalid Web export reached compilation")
    }).unwrap_err().code
}

#[test]
fn single_js_embeds_the_verified_vfs_and_relinks_only_staged_scripts() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::io::Read;
    let fixture = Fixture::new();
    let original = "export { default } from './helper.js';";
    fs::write(fixture.project.join(RECEIVER), original).unwrap();
    fixture.asset("assets/scripting/helper.js", "import { GameObject } from '@mengine/sdk'; export default { onIndirect() { return GameObject; } };", ImporterKind::Script);
    let output = fixture.stage.path().join("发布").join("game.mjs");
    let mut flags = args(&fixture, &output);
    flags.push("--single-js".into());
    run_with_bindings(&flags, |_| Ok(staged_bindings)).unwrap();
    assert_eq!(fs::read_dir(output.parent().unwrap()).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(fixture.project.join(RECEIVER)).unwrap(), original);
    let header = me_project::web_bundle::inspect(&output).unwrap();
    let manifest: String = serde_json::from_str(&header.manifest_literal).unwrap();
    let index: IndexedFiles = serde_json::from_str(&manifest).unwrap();
    let source = fs::read_to_string(&output).unwrap();
    assert!(source.contains("export function mount("));
    let mut files = BTreeMap::new();
    let mut streams = BTreeSet::new();
    for line in source.lines().filter(|line| line.starts_with("[\"")) {
        let (path, (compressed, data)): (String, (bool, String)) = serde_json::from_str(line.strip_suffix(',').unwrap()).unwrap();
        let bytes = STANDARD.decode(data).unwrap();
        streams.insert(compressed);
        let raw = if compressed {
            let mut raw = Vec::new();
            flate2::read::GzDecoder::new(bytes.as_slice()).read_to_end(&mut raw).unwrap();
            raw
        } else { bytes };
        assert!(files.insert(path, raw).is_none());
    }
    assert_eq!(streams.len(), 2);
    assert_eq!(files.len(), index.files.len());
    for file in &index.files {
        let bytes = &files[&file.path];
        assert_eq!(bytes.len() as u64, file.bytes);
        assert_eq!(blake3::hash(bytes).to_hex().as_str(), file.blake3);
    }
    assert!(files.contains_key(BINDINGS_JS) && files.contains_key(BINDINGS_WASM) && files.contains_key(&index.startup_scene));
    assert_eq!(std::str::from_utf8(&files[RECEIVER]).unwrap(), "export { default } from \"@mengine/assets/scripting/helper.js\";");
    assert!(std::str::from_utf8(&files["assets/scripting/helper.js"]).unwrap().contains(&format!("\"@mengine/{WEB_SDK_PATH}\"")));
    assert_eq!(files[WEB_SDK_PATH], me_script::BEHAVIOUR_SDK_JS.as_bytes());
    assert!(!files.contains_key(&format!("{WEB_SDK_PATH}.meta")));
    assert!(index.files.iter().any(|file| file.path == WEB_SDK_PATH && file.required && file.vfs));
    run_with_bindings(&flags, |_| Ok(staged_bindings)).unwrap();
    assert_eq!(me_project::web_bundle::inspect(&output).unwrap().digest, header.digest);
    fs::write(fixture.project.join(RECEIVER), "import('./absent.js');").unwrap();
    assert_eq!(reject_before_compile(&flags), "ScriptPreflightFailed");
    assert_eq!(me_project::web_bundle::inspect(&output).unwrap().digest, header.digest);
    assert_eq!(fs::read_dir(output.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn web_directory_links_builtin_sdk_and_preserves_project_script_identity() {
    let fixture = Fixture::new();
    let local = "assets/scripting/behaviour-sdk.js";
    fixture.asset(local, "export const marker = 'project';", ImporterKind::Script);
    let local_source = fs::read(fixture.project.join(local)).unwrap();
    let no_sdk = "import { marker } from './behaviour-sdk.js';\n// import '@mengine/sdk';\nexport const sdk = '@mengine/sdk';\nexport const external = () => import('https://example.invalid/module.js');";
    fs::write(fixture.project.join(RECEIVER), no_sdk).unwrap();
    let without_sdk = fixture.stage.path().join("without-sdk");
    run_with_bindings(&args(&fixture, &without_sdk), |_| Ok(staged_bindings)).unwrap();
    assert!(!without_sdk.join(WEB_SDK_PATH).exists());
    assert_eq!(fs::read_to_string(without_sdk.join(RECEIVER)).unwrap(), no_sdk);

    let source = "import { GameObject } from '@mengine/sdk';\nimport { marker } from './behaviour-sdk.js';\nexport const sdk = () => import('@mengine/sdk');";
    fs::write(fixture.project.join(RECEIVER), source).unwrap();
    let output = fixture.stage.path().join("with-sdk");
    run_with_bindings(&args(&fixture, &output), |_| Ok(staged_bindings)).unwrap();
    let script = fs::read_to_string(output.join(RECEIVER)).unwrap();
    assert_eq!(script.matches(&format!("\"../../{WEB_SDK_PATH}\"")).count(), 2, "{script}");
    assert!(script.contains("from './behaviour-sdk.js'"), "{script}");
    assert_eq!(fs::read(output.join(local)).unwrap(), local_source);
    assert_eq!(fs::read(fixture.project.join(local)).unwrap(), local_source);
    assert_eq!(fs::read(output.join(format!("{local}.meta"))).unwrap(), fs::read(fixture.project.join(format!("{local}.meta"))).unwrap());
    assert_eq!(fs::read(output.join(WEB_SDK_PATH)).unwrap(), me_script::BEHAVIOUR_SDK_JS.as_bytes());
    assert!(!output.join(format!("{WEB_SDK_PATH}.meta")).exists());
    let index: IndexedFiles = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    assert!(index.files.iter().any(|file| file.path == WEB_SDK_PATH && file.required && file.vfs));
}

#[test]
fn single_js_preserves_gzip_levels_for_small_wasm() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    let fixture = Fixture::new();
    // A valid Wasm header and a custom section with 1 KiB of payload.
    let mut wasm = b"\0asm\x01\0\0\0\0\x82\x08\x01p".to_vec();
    wasm.extend_from_slice(&[b'X'; 1024]);

    for (profile, compression) in [("--release", Compression::default()), ("--debug", Compression::fast())] {
        let output = fixture.stage.path().join(format!("{profile}.js"));
        let mut flags = args(&fixture, &output);
        *flags.last_mut().unwrap() = profile.into();
        flags.push("--single-js".into());
        run_with_bindings(&flags, |_| Ok(|stage: &Path| {
            staged_bindings(stage)?;
            fs::write(stage.join(BINDINGS_WASM), &wasm).map_err(WebBuildError::io)
        })).unwrap();

        let prefix = format!("[\"{BINDINGS_WASM}\",");
        let source = fs::read_to_string(output).unwrap();
        let entry = source.lines().find(|line| line.starts_with(&prefix)).unwrap();
        let (_, (compressed, data)): (String, (bool, String)) = serde_json::from_str(entry.strip_suffix(',').unwrap()).unwrap();
        let mut expected = GzEncoder::new(Vec::new(), compression);
        expected.write_all(&wasm).unwrap();
        assert!(compressed);
        assert_eq!(STANDARD.decode(data).unwrap(), expected.finish().unwrap());
    }
}

#[test]
fn wasm_release_compression_round_trips_and_preserves_fast_debug() {
    use crate::{toolchain_check::gzip_wasm, web_build::Profile};
    use flate2::{Compression, read::GzDecoder, write::GzEncoder};
    use std::io::{Read, Write};
    let wasm: Vec<u8> = (0..=255).cycle().take(128 * 1024).collect();
    let mut fast = GzEncoder::new(Vec::new(), Compression::fast());
    fast.write_all(&wasm).unwrap();
    let debug = gzip_wasm(&wasm, Profile::Debug).unwrap();
    assert_eq!(debug, fast.finish().unwrap());
    let release = gzip_wasm(&wasm, Profile::Release).unwrap();
    assert!(release.len() < debug.len());
    let mut decoded = Vec::new();
    GzDecoder::new(release.as_slice()).read_to_end(&mut decoded).unwrap();
    assert_eq!(decoded, wasm);
}

#[test]
fn single_js_guards_output_paths_and_rechecks_before_publish() {
    let fixture = Fixture::new();
    let output = fixture.stage.path().join("game.js");
    let build_args = |path: &Path| { let mut flags = args(&fixture, path); flags.push("--single-js".into()); flags };
    let reject = reject_before_compile;
    let mut duplicate = build_args(&output);
    duplicate.push("--single-js".into());
    assert_eq!(reject(&duplicate), "InvalidCliArguments");
    assert_eq!(reject(&build_args(&output.with_extension("txt"))), "InvalidCliArguments");
    assert_eq!(reject(&build_args(&fixture.project.join("game.js"))), "UnsafeOutDirInsideProject");
    let flags = build_args(&output);
    fs::create_dir(&output).unwrap();
    assert_eq!(reject(&flags), "OutputPublishIoFailed");
    fs::remove_dir(&output).unwrap();
    run_with_bindings(&flags, |_| Ok(staged_bindings)).unwrap();
    let mut modified = fs::read(&output).unwrap();
    modified.extend_from_slice(b"// user changes");
    let error = run_with_bindings(&flags, |_| {
        fs::write(&output, &modified).unwrap();
        Ok(staged_bindings)
    }).unwrap_err();
    assert_eq!(error.code, "OutputPublishIoFailed");
    assert_eq!(reject(&flags), "OutputPublishIoFailed");
    assert_eq!(blake3::hash(&fs::read(&output).unwrap()), blake3::hash(&modified));
    fs::write(&output, "user source").unwrap();
    assert_eq!(reject(&flags), "OutputPublishIoFailed");
    assert_eq!(fs::read_to_string(&output).unwrap(), "user source");
}
