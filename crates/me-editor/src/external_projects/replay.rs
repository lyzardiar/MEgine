use super::{JobResult, Registry, Session};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, time::{Duration, Instant}};

const FIXTURE: &str = "fixtures/external-projects/Cocos385ReadOnlyDemo";
const NATIVE: &str = "assets/canvas-image-alpha-hit";
const BASELINE: &str = "1c9a60d24233c0477feaedf30cb9f83b48bd1ab45967f98bd64ca37abcad7784";
const MISSING_SOURCE: &str = "caf334f3dee71cc153ea2bd0080a4099f091ff8a47574eee0ad084978f98e7c7";
const MISSING_UUID: &str = "00000000-0000-4000-8000-000000000001@f9941";

pub(crate) fn run_if_requested(args: &[OsString]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-external-project-adapters") else { return false; };
    let result = if !args.iter().any(|arg| arg == "--nographics") {
        Err("--verify-external-project-adapters requires --nographics".to_owned())
    } else {
        let out = args.get(index + 1).filter(|arg| !arg.to_string_lossy().starts_with("--")).map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("tmp/docs-artifacts/task_17d9e638"));
        run(Path::new(FIXTURE), Path::new(NATIVE), &out)
    };
    match result {
        Ok(out) => println!("external adapter replay passed: {}", out.display()),
        Err(error) => { eprintln!("external adapter replay failed: {error}"); std::process::exit(1); }
    }
    true
}

pub(super) fn wait(registry: &mut Registry) -> Result<JobResult, String> {
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        if let Some(result) = registry.poll() { return Ok(result); }
        require(Instant::now() < deadline, "the external adapter request timed out")?;
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn run(fixture: &Path, native: &Path, out: &Path) -> Result<PathBuf, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new().name("external-adapter-replay".into()).stack_size(16 * 1024 * 1024)
            .spawn_scoped(scope, || verify(fixture, native, out)).map_err(err)?
            .join().map_err(|_| "external adapter replay thread panicked".to_owned())?
    })
}

fn verify(fixture: &Path, native: &Path, out: &Path) -> Result<PathBuf, String> {
    let fixture = fs::canonicalize(fixture).map_err(err)?;
    let absolute = std::path::absolute(out).map_err(err)?;
    require(!absolute.components().any(|part| part == std::path::Component::ParentDir), "choose a canonical replay output path")?;
    let ancestor = absolute.ancestors().find(|path| path.exists()).ok_or("missing output parent")?;
    let parent = fs::canonicalize(ancestor).map_err(err)?;
    require(!parent.starts_with(&fixture), "choose a replay output outside the source fixture")?;
    fs::create_dir_all(&absolute).map_err(err)?;
    let out = fs::canonicalize(absolute).map_err(err)?.join(format!("external-{}", me_project::unique_id().map_err(err)?));
    fs::create_dir(&out).map_err(err)?;
    let variant = out.join("只读 项目副本");
    copy_fixture(&fixture, &variant)?;
    let baseline_before = tree_hashes(&fixture)?;
    let mut registry = Registry::memory();
    registry.start_open(out.join("no-such-directory"));
    let disabled = rejected(&mut registry, "ADAPTER_DISABLED")?;
    require(disabled.report().source_reads == 0, "disabled probe read source content")?;
    disabled.export_report(&out.join("disabled.json"))?;
    registry.set_enabled("cocos.creator", true)?;
    registry.start_open(fixture.clone());
    registry.cancel();
    require(!registry.busy() && registry.poll().is_none() && registry.session().is_none(), "cancelled open published a session")?;
    registry.start_open(fixture.clone());
    opened(&mut registry)?;
    let baseline = registry.session().ok_or("baseline session missing")?;
    require(baseline.report().source_fingerprint.as_deref() == Some(BASELINE), "Creator source fingerprint differs")?;
    let source_handle = (baseline.id, baseline.generation);
    let scene = baseline.data.scenes.first().ok_or("Main.scene did not load")?;
    let scene_id = scene.id.clone();
    let stable = scene.nodes.iter().find(|node| node.name == "ChildSprite").ok_or("ChildSprite missing")?.id.clone();
    check_structure(baseline)?;
    let baseline_rgba = check_pixels(baseline, false)?;
    baseline.export_report(&out.join("baseline.json"))?;
    require(baseline.export_report(&fixture.join("compatibility-report.json")).is_err(), "report export accepted a source destination")?;
    registry.start_refresh(Some(scene_id.clone()));
    require(matches!(wait(&mut registry)?, JobResult::Refreshed), "baseline refresh failed")?;
    require(registry.take_viewport().is_some_and(|(id, frame)| id == scene_id && frame.pixels.is_some()), "refreshed viewport was not published with its data")?;
    require(registry.checked_session(source_handle.0, source_handle.1).err() == Some("STALE_GENERATION"), "refresh did not invalidate old generation")?;
    require(registry.session().is_some_and(|session| session.data.scenes.iter().flat_map(|scene| &scene.nodes).any(|node| node.id == stable)), "stable ID changed at refresh")?;
    registry.close();
    require(registry.checked_session(source_handle.0, source_handle.1).err() == Some("SESSION_CLOSED"), "closed handle remains valid")?;

    let manifest_path = variant.join("package.json");
    let package = fs::read(&manifest_path).map_err(err)?;
    for (index, (value, status)) in [
        (None, "VERSION_UNKNOWN"), (Some(json!("")), "VERSION_UNKNOWN"), (Some(json!(385)), "VERSION_UNKNOWN"),
        (Some(json!("unknown")), "VERSION_UNKNOWN"), (Some(json!("3.8.6")), "VERSION_UNSUPPORTED"),
        (Some(json!("3.8.5-beta.1")), "VERSION_UNSUPPORTED"), (Some(json!("3.8.5+test")), "VERSION_UNSUPPORTED"),
    ].into_iter().enumerate() {
        let mut manifest: Value = serde_json::from_slice(&package).map_err(err)?;
        if let Some(value) = &value { manifest["creator"]["version"] = value.clone(); }
        else { manifest["creator"].as_object_mut().ok_or("invalid fixture package")?.remove("version"); }
        write_json(&manifest_path, &manifest)?;
        let before = tree_hashes(&variant)?;
        registry.start_open(variant.clone());
        let probe = rejected(&mut registry, status)?;
        require(probe.version == value && probe.report().versions == ["3.8.5"] && registry.session().is_none(), "version rejection lost evidence or yielded a session")?;
        probe.export_report(&out.join(format!("version-{index}.json")))?;
        require(tree_hashes(&variant)? == before, "version probe modified source files")?;
    }
    fs::write(manifest_path, package).map_err(err)?;

    let scene_path = variant.join("assets/Main.scene");
    let original = fs::read(&scene_path).map_err(err)?;
    let mut objects: Value = serde_json::from_slice(&original).map_err(err)?;
    let objects = objects.as_array_mut().ok_or("fixture scene is not an object array")?;
    let child = objects.iter().find(|item| item["_name"] == "ChildSprite").ok_or("fixture child missing")?;
    let sprite = child["_components"].as_array().ok_or("fixture child components missing")?.iter()
        .filter_map(|reference| reference["__id__"].as_u64())
        .find(|index| objects.get(*index as usize).is_some_and(|item| item["__type__"] == "cc.Sprite")).ok_or("fixture child sprite missing")?;
    let frame_uuid = objects[sprite as usize]["_spriteFrame"]["__uuid__"].as_str().ok_or("fixture SpriteFrame UUID missing")?;
    let modified = std::str::from_utf8(&original).map_err(err)?.replacen(frame_uuid, MISSING_UUID, 1);
    objects[sprite as usize]["_spriteFrame"]["__uuid__"] = json!(MISSING_UUID);
    let written: Vec<Value> = serde_json::from_str(&modified).map_err(err)?;
    require(written.as_slice() == objects.as_slice(), "missing variant must change only the child SpriteFrame UUID")?;
    fs::write(&scene_path, modified).map_err(err)?;
    let missing_before = tree_hashes(&variant)?;
    registry.start_open(variant.clone());
    opened(&mut registry)?;
    let missing = registry.session().ok_or("missing-reference session absent")?;
    let report = missing.report();
    require(report.source_fingerprint.as_deref() == Some(MISSING_SOURCE), "Creator missing variant source fingerprint differs")?;
    let missing_issues: Vec<_> = report.issues.iter().filter(|issue| issue.code == "ASSET_MISSING").collect();
    require(missing_issues.len() == 1 && missing_issues[0].raw_token.as_ref() == Some(&json!(MISSING_UUID)), "the report must identify only the missing child SpriteFrame")?;
    let missing_rgba = check_pixels(missing, true)?;
    missing.export_report(&out.join("missing.json"))?;
    registry.start_refresh(None);
    require(matches!(wait(&mut registry)?, JobResult::Refreshed), "missing variant refresh failed")?;
    registry.close();
    require(tree_hashes(&variant)? == missing_before, "missing variant changed during replay")?;
    fs::write(&scene_path, &original).map_err(err)?;
    let script_path = variant.join("assets/DemoMarker.ts");
    let marker = out.join("script-ran.txt");
    let marker_literal = serde_json::to_string(&marker.to_string_lossy()).map_err(err)?;
    let original_script = fs::read_to_string(&script_path).map_err(err)?;
    fs::write(script_path, format!("{original_script}\nrequire('node:fs').writeFileSync({marker_literal}, 'project script ran');\n")).map_err(err)?;
    registry.start_open(variant.clone());
    opened(&mut registry)?;
    require(!marker.exists(), "the project script executed")?;
    require(check_pixels(registry.session().ok_or("restored session absent")?, false)? == baseline_rgba, "repair did not restore the baseline frame")?;
    let generation = registry.session().ok_or("restored session absent")?.generation;
    fs::write(variant.join("package.json"), b"{}").map_err(err)?;
    registry.start_refresh(None);
    rejected(&mut registry, "INVALID_PROJECT")?;
    require(registry.session().is_some_and(|session| session.stale && session.generation == generation), "failed refresh replaced the previous snapshot")?;
    fs::copy(fixture.join("package.json"), variant.join("package.json")).map_err(err)?;
    fs::remove_file(&scene_path).map_err(err)?;
    registry.start_refresh(None);
    require(matches!(wait(&mut registry)?, JobResult::Refreshed), "removing a scene did not produce a fresh generation")?;
    require(registry.session().is_some_and(|session| session.generation > generation && session.data.scenes.is_empty()), "removed scene remained in the next generation")?;
    fs::write(&scene_path, &original).map_err(err)?;
    registry.start_refresh(None);
    registry.set_enabled("cocos.creator", false)?;
    require(registry.session().is_none() && registry.poll().is_none(), "disable did not close and cancel")?;
    registry.start_open(variant);
    rejected(&mut registry, "ADAPTER_DISABLED")?;
    let native_copy = out.join("native");
    copy_fixture(native, &native_copy)?;
    let project = me_project::Project::open(&native_copy).map_err(err)?;
    let scene = project.scene(None, me_project::Role::Editor, true).map_err(err)?;
    require(scene.absolute.is_file(), "MEgine native startup did not resolve a scene")?;
    let args = [OsString::from("--project"), native_copy.as_os_str().to_owned(), OsString::from("--nographics")];
    let startup = crate::project_startup::Startup::parse(&args).map_err(err)?;
    let state = crate::state::EditorState::for_project(project.root, project.assets);
    crate::project_startup::run_headless(state, startup.scene, startup.reporter, None).map_err(err)?;
    crate::external_project_ui::verify(&fixture, &native_copy)?;
    require(tree_hashes(&fixture)? == baseline_before, "Creator baseline file list or content changed")?;
    write_json(&out.join("summary.json"), &json!({
        "schemaVersion":1, "sourceWrites":0, "fixtureFiles":baseline_before.len(),
        "sourceFingerprint":BASELINE, "missingSourceFingerprint":MISSING_SOURCE, "previewBackend":"MEgine CPU RGBA8 sRGB offscreen",
        "baselineRgbaSha256":baseline_rgba, "missingRgbaSha256":missing_rgba,
        "versionCases":7, "uiReplay":"passed", "nativeProject":NATIVE, "nativeStartupScene":scene.relative,
    }))?;
    Ok(out)
}

fn opened(registry: &mut Registry) -> Result<(), String> {
    match wait(registry)? {
        JobResult::Opened => Ok(()),
        JobResult::Rejected(probe) => Err(format!("open returned {}: {:?}", probe.status, probe.issues)),
        _ => Err("expected an opened session".into()),
    }
}

fn rejected(registry: &mut Registry, expected: &str) -> Result<super::Probe, String> {
    match wait(registry)? {
        JobResult::Rejected(probe) if probe.status == expected => Ok(probe),
        JobResult::Rejected(probe) => Err(format!("expected {expected}, got {}: {:?}", probe.status, probe.issues)),
        _ => Err(format!("expected {expected} before publishing a session")),
    }
}

fn check_structure(session: &Session) -> Result<(), String> {
    let assets = session.list_tree("assets", 0);
    require(["assets/Main.scene", "assets/Tile.png", "assets/DemoMarker.ts"].iter()
        .all(|path| assets.items.iter().any(|asset| asset.path == *path)), "scene, image or script missing from project tree")?;
    let scene = &session.data.scenes[0];
    let parent = scene.nodes.iter().find(|node| node.name == "ParentSprite").ok_or("ParentSprite missing")?;
    let child = scene.nodes.iter().find(|node| node.name == "ChildSprite").ok_or("ChildSprite missing")?;
    require(parent.position == [-64.0, 32.0, 0.0] && child.position == [128.0, -64.0, 0.0] &&
        child.world.w_axis.truncate().to_array() == [224.0, 88.0, 0.0] && child.parent == Some(parent.object_index), "node hierarchy or transforms differ")?;
    let children = session.read_hierarchy(&scene.id, Some(&parent.id), 0);
    require(children.items.iter().any(|node| node.id == child.id), "hierarchy interface omitted ChildSprite")?;
    let script = scene.components.iter().find(|component| component.script_path.as_deref() == Some("assets/DemoMarker.ts")).ok_or("DemoMarker missing")?;
    let refs = session.list_references(&script.id, 0);
    require(refs.items.iter().any(|reference| reference.property_path == "target" && reference.status == "resolved" && reference.target_id.as_deref() == Some(&child.id)), "static script target was not resolved")?;
    let report = session.report();
    for code in ["SCRIPT_UNSUPPORTED", "COMPONENT_UNSUPPORTED"] {
        require(report.issues.iter().filter(|issue| issue.code == code).count() == 1, "unsupported behavior diagnostics missing or duplicated")?;
    }
    Ok(())
}

fn check_pixels(session: &Session, missing: bool) -> Result<String, String> {
    let scene = session.data.scenes.first().ok_or("scene missing")?;
    let preview = scene.preview.as_ref().ok_or("preview missing")?.render(320, 240, 1.0).map_err(err)?;
    require(preview.status.label() == "PARTIAL", "unsupported behaviors should mark the preview partial")?;
    let pixels = preview.pixels.ok_or("preview returned no pixels")?;
    let clear = [16, 24, 40, 255];
    let parent = [224, 80, 48, 255];
    let child = [48, 208, 112, 255];
    for (x, y, expected) in [(16, 16, clear), (96, 88, parent), (224, 152, if missing { clear } else { child })] {
        let actual = pixels.get_pixel(x, y).0;
        require(actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2), &format!("pixel ({x},{y}) expected {expected:?}, got {actual:?}"))?;
    }
    for (color, expected) in [(parent, Some([60, 64, 131, 111])), (child, (!missing).then_some([200, 136, 247, 167]))] {
        let bbox = pixels.enumerate_pixels().filter(|(_, _, pixel)| pixel.0.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 2))
            .fold(None::<[u32; 4]>, |bounds, (x, y, _)| Some(match bounds {
                None => [x, y, x, y],
                Some([left, top, right, bottom]) => [left.min(x), top.min(y), right.max(x), bottom.max(y)],
            }));
        require(match (bbox, expected) {
            (None, None) => true,
            (Some(actual), Some(expected)) => actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            _ => false,
        }, &format!("sprite bounds expected {expected:?}, got {bbox:?}"))?;
    }
    Ok(format!("{:x}", Sha256::digest(pixels.as_raw())))
}

fn copy_fixture(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir(destination).map_err(err)?;
    for entry in fs::read_dir(source).map_err(err)? {
        let entry = entry.map_err(err)?;
        let kind = entry.file_type().map_err(err)?;
        let path = destination.join(entry.file_name());
        if super::source::check_chain(&entry.path()).is_err() { continue; }
        if kind.is_dir() { copy_fixture(&entry.path(), &path)?; }
        if kind.is_file() { fs::copy(entry.path(), path).map_err(err)?; }
    }
    Ok(())
}

fn tree_hashes(path: &Path) -> Result<std::collections::BTreeMap<String, String>, String> {
    fn collect(root: &Path, dir: &Path, result: &mut std::collections::BTreeMap<String, String>) -> Result<(), String> {
        for entry in fs::read_dir(dir).map_err(err)? {
            let entry = entry.map_err(err)?;
            let kind = entry.file_type().map_err(err)?;
            let path = entry.path();
            if kind.is_dir() { collect(root, &path, result)?; }
            if kind.is_file() {
                let relative = path.strip_prefix(root).map_err(err)?.to_string_lossy().replace('\\', "/");
                result.insert(relative, format!("{:x}", Sha256::digest(fs::read(path).map_err(err)?)));
            }
        }
        Ok(())
    }
    let mut files = std::collections::BTreeMap::new();
    collect(path, path, &mut files)?;
    Ok(files)
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    fs::write(path, serde_json::to_vec_pretty(value).map_err(err)?).map_err(err)
}

fn err(error: impl std::fmt::Display) -> String { error.to_string() }
fn require(condition: bool, message: &str) -> Result<(), String> { if condition { Ok(()) } else { Err(message.to_owned()) } }

#[cfg(test)]
#[test]
fn external_acceptance_replay() {
    let root = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    let output = run(&root.join(FIXTURE), &root.join(NATIVE), &root.join("tmp/docs-artifacts/task_17d9e638")).unwrap();
    println!("external adapter replay passed: {}", output.display());
}
