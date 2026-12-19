mod prefab_audit;

use super::{JobResult, Registry, Scene, source};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::BufWriter,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, String>;
const ADAPTER: &str = "cocos.creator";

#[derive(Default)]
pub(crate) struct Options {
    pub root: PathBuf,
    pub scenes: Vec<String>,
    pub engine: Option<PathBuf>,
    pub creator_link: bool,
    pub creator_play: bool,
    pub creator_start_scene: Option<String>,
    pub out: Option<PathBuf>,
    pub audit_prefabs: bool,
}

fn options(args: &[OsString]) -> Result<Option<Options>> {
    if !args
        .iter()
        .any(|arg| arg == "--nographics" || arg == "-nographics")
        || !args.iter().any(|arg| arg == "--external-project")
    {
        return Ok(None);
    }
    parse(args).map(Some)
}

pub(crate) fn parse(args: &[OsString]) -> Result<Options> {
    let mut opts = Options::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--creator-play" {
            if std::mem::replace(&mut opts.creator_play, true) {
                return Err("Duplicate --creator-play".into());
            }
            continue;
        }
        if arg == "--creator-link" {
            if std::mem::replace(&mut opts.creator_link, true) {
                return Err("Duplicate --creator-link".into());
            }
            continue;
        }
        if arg == "--external-audit-prefabs" {
            if std::mem::replace(&mut opts.audit_prefabs, true) {
                return Err("Duplicate --external-audit-prefabs".into());
            }
            continue;
        }
        let Some(
            flag @ ("--external-project" | "--external-out" | "--external-scene"
            | "--creator-engine" | "--creator-start-scene"),
        ) = arg.to_str()
        else {
            continue;
        };
        let value = iter
            .next()
            .filter(|v| {
                !v.is_empty()
                    && v.as_os_str() != "-nographics"
                    && !v.to_string_lossy().starts_with("--")
            })
            .ok_or_else(|| format!("Missing value for {flag}"))?;
        match flag {
            "--external-project" if opts.root.as_os_str().is_empty() => {
                opts.root = PathBuf::from(value)
            }
            "--external-out" if opts.out.is_none() => opts.out = Some(PathBuf::from(value)),
            "--creator-engine" if opts.engine.is_none() => opts.engine = Some(PathBuf::from(value)),
            "--external-scene" | "--creator-start-scene" => {
                let path = value
                    .to_str()
                    .ok_or("Document path must be UTF-8")?
                    .replace('\\', "/");
                if !path.starts_with("assets/")
                    || path
                        .split('/')
                        .any(|part| matches!(part, "" | "." | "..") || part.contains(':'))
                    || !(path.ends_with(".scene") || path.ends_with(".prefab"))
                {
                    return Err(format!(
                        "Expected a project-relative .scene or .prefab under assets/: {path}"
                    ));
                }
                if flag == "--creator-start-scene" {
                    if !path.ends_with(".scene") || opts.creator_start_scene.replace(path).is_some() {
                        return Err("Specify one .scene for --creator-start-scene".into());
                    }
                } else {
                    opts.scenes.push(path);
                }
            }
            _ => return Err(format!("Duplicate {flag}")),
        }
    }
    if opts.root.as_os_str().is_empty() {
        return Err("Missing --external-project".into());
    }
    if opts.creator_start_scene.is_some() != opts.creator_link {
        return Err("Use --creator-link and --creator-start-scene together.".into());
    }
    if opts.creator_play && !opts.creator_link {
        return Err("--creator-play requires an explicit Creator Link session.".into());
    }
    if opts.creator_link {
        if opts.engine.is_none() || args.iter().any(|arg| arg == "--nographics" || arg == "-nographics") {
            return Err("Creator Link requires the graphical editor and --creator-engine.".into());
        }
        if opts.scenes.is_empty() {
            opts.scenes.extend(opts.creator_start_scene.iter().cloned());
        }
    }
    Ok(opts)
}

pub(crate) fn run_if_requested(args: &[OsString]) -> bool {
    let result = options(args).and_then(|opts| opts.map(inspect).transpose());
    match result {
        Ok(None) => false,
        Ok(Some(summary)) => {
            println!("{summary}");
            true
        }
        Err(error) => {
            println!("{}", json!({"status":"Failed", "error":error}));
            std::process::exit(1)
        }
    }
}

fn wait(registry: &mut Registry, refresh: bool) -> Result<()> {
    let start = Instant::now();
    loop {
        if let Some(result) = registry.poll() {
            return match result {
                JobResult::Opened if !refresh => Ok(()),
                JobResult::Refreshed if refresh => Ok(()),
                JobResult::Rejected(probe) => {
                    Err(format!("Adapter rejected request: {}", probe.status))
                }
                _ => Err("Unexpected adapter result".into()),
            };
        }
        if start.elapsed() >= Duration::from_secs(600) {
            registry.cancel();
            return Err("External project adapter timed out after 600 seconds".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn output_path(root: &Path, dest: &Path) -> Result<PathBuf> {
    let dest = std::path::absolute(dest).map_err(err)?;
    let parent = dest.parent().ok_or("Missing output parent")?;
    source::check_chain(parent).map_err(|_| "Choose an existing output parent without links")?;
    let parent = fs::canonicalize(parent).map_err(err)?;
    let root = fs::canonicalize(root).map_err(err)?;
    if parent.starts_with(&root) {
        return Err("Output must be outside the source project".into());
    }
    let name = dest.file_name().ok_or("Missing output directory name")?;
    if name.to_string_lossy().contains(':') {
        return Err("Invalid output directory name".into());
    }
    let target = parent.join(name);
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(target),
        Err(e) => Err(err(e)),
        Ok(_) => Err("Output destination already exists".into()),
    }
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(super) fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut writer = BufWriter::new(fs::File::create_new(path).map_err(err)?);
    serde_json::to_writer(&mut writer, value).map_err(err)?;
    writer
        .write_all(b"\n")
        .and_then(|_| writer.flush())
        .map_err(err)
}

fn counts<'a>(keys: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, usize> {
    let mut counts = BTreeMap::new();
    for key in keys {
        *counts.entry(key).or_default() += 1;
    }
    counts
}

fn inspect(opts: Options) -> Result<Value> {
    let target = opts
        .out
        .as_deref()
        .map(|dest| output_path(&opts.root, dest))
        .transpose()?;
    if let (Some(engine), Some(dest)) = (&opts.engine, &opts.out) {
        output_path(engine, dest)?;
    }
    let parent = target.as_deref().and_then(Path::parent);
    #[cfg(windows)]
    let _pins = parent
        .into_iter()
        .flat_map(Path::ancestors)
        .map(me_project::pin_plain_directory)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    let stage = parent
        .map(me_project::StagingDir::new)
        .transpose()
        .map_err(err)?;
    let dir = stage.as_ref().map(me_project::StagingDir::path);
    let mut registry = Registry::memory();
    if let Some(engine) = &opts.engine {
        registry.set_creator_engine(engine)?;
    }
    registry.set_enabled(ADAPTER, true)?;
    let start = Instant::now();
    registry.start_with(opts.root, ADAPTER);
    wait(&mut registry, false)?;
    let open_ms = start.elapsed().as_millis();
    let session = registry.session().ok_or("Missing external session")?;
    let report = session.report();
    let asset_count = session.data.assets.entries().len();
    let scene_count = session.data.scenes.len();
    let paths = if opts.scenes.is_empty() {
        session.data.scenes.iter().map(|s| s.path.clone()).collect()
    } else {
        opts.scenes
    };
    if let Some(dir) = dir {
        session.export_report(&dir.join("compatibility.json"))?;
    }
    let mut documents = vec![];
    for (index, path) in paths.iter().enumerate() {
        let start = Instant::now();
        let before_reads = registry
            .session()
            .ok_or("Missing external session")?
            .probe()
            .source_reads;
        if path.ends_with(".prefab") {
            registry
                .start_prefab(path)
                .and_then(|_| wait(&mut registry, true))
                .map_err(|e| format!("{path}: {e}"))?;
        }
        let viewport = registry.take_viewport();
        let session = registry.session().ok_or("Missing external session")?;
        let scene = session
            .data
            .scenes
            .iter()
            .find(|s| s.path == *path)
            .ok_or_else(|| format!("Document missing or unreadable: {path}"))?;
        let load_ms = start.elapsed().as_millis();
        let frame = viewport.and_then(|(id, frame)| (id == scene.id).then_some(frame));
        let mut doc = document(scene, index, dir, frame)?;
        doc["loadMs"] = json!(load_ms);
        doc["loadAndPreviewMs"] = json!(start.elapsed().as_millis());
        doc["additionalSourceReads"] =
            json!(session.probe().source_reads.saturating_sub(before_reads));
        documents.push(doc);
    }
    let audit = opts
        .audit_prefabs
        .then(|| prefab_audit::run(registry.session().ok_or("Missing external session")?, dir))
        .transpose()?;
    let partial = audit.as_ref().is_some_and(|a| a["status"] == "Partial")
        || report.status == "Partial"
        || documents.iter().any(|doc| doc["status"] == "Partial");
    let mut summary = json!({"schemaVersion":1,"status":if partial { "Partial" } else { report.status },"adapter":ADAPTER,"openMs":open_ms,"version":report.version,
        "openStatus":report.status,"sourceReads":report.source_reads,"assets":asset_count,"indexedScenes":scene_count,
        "diagnostics":report.counts,"diagnosticCodes":counts(report.issues.iter().map(|i| i.code)), "documents":documents});
    if let Some(audit) = audit {
        summary["prefabAudit"] = audit;
    }
    if let (Some(stage), Some(target)) = (stage, target) {
        write_json(&stage.path().join("summary.json"), &summary)?;
        stage.publish(&target).map_err(err)?;
    }
    Ok(summary)
}

// A flat opaque field (e.g. a black backdrop with only scripted content) does
// not demonstrate a successful preview. Ignore RGB differences under zero alpha.
fn visible_content(pixels: &image::RgbaImage, clear: [u8; 4]) -> bool {
    let mut first = None;
    let mut visible = false;
    let mut different = false;
    for pixel in pixels.pixels() {
        let rgba = if pixel.0[3] == 0 { [0; 4] } else { pixel.0 };
        visible |= rgba[3] > 0 && rgba != clear;
        different |= *first.get_or_insert(rgba) != rgba;
        if visible && different {
            return true;
        }
    }
    false
}

fn document(
    scene: &Scene,
    index: usize,
    dir: Option<&Path>,
    viewport: Option<super::cocos::Preview>,
) -> Result<Value> {
    let prefix = format!("document-{index:04}");
    let mut preview_status = "UNAVAILABLE";
    let mut sprite_count = 0;
    let mut label_count = 0;
    let mut spine_layers = 0;
    let mut png = None;
    let mut content = if dir.is_none() {
        "notRequested"
    } else {
        "unavailable"
    };
    let mut preview_issues = BTreeMap::new();
    if let Some(prepared) = &scene.preview {
        preview_status = prepared.status.label();
        sprite_count = prepared.sprite_count;
        label_count = prepared.label_count;
        spine_layers = prepared.spine_layers;
        preview_issues = counts(prepared.issues.iter().map(|i| i.code));
        if let Some(dir) = dir
            && sprite_count + label_count + spine_layers > 0
        {
            let [width, height] = prepared.preview_dimensions();
            let frame = match viewport {
                Some(frame) => frame,
                None => prepared.render(width, height, 1.).map_err(err)?,
            };
            content = "emptyOrUniform";
            if let Some(camera) = frame.camera {
                preview_status = frame.status.label();
                sprite_count = frame.sprite_count;
                label_count = frame.label_count;
                spine_layers = frame.spine_layers;
                preview_issues = counts(frame.issues.iter().map(|i| i.code));
                if let Some(pixels) = frame.pixels
                    && visible_content(&pixels, camera.clear)
                {
                    let name = format!("{prefix}.png");
                    pixels.save(dir.join(&name)).map_err(err)?;
                    content = "visible";
                    png = Some(name);
                }
            }
        }
    }
    let source = scene.serialized.as_deref().unwrap_or(scene);
    if let Some(dir) = dir {
        // Keep the source table stable for comparison with Creator. A derived
        // instance table uses its own object indices and reference owners.
        let export = |name: &str, document: &Scene| -> Result<()> {
            write_json(
                &dir.join(format!("{name}.hierarchy.json")),
                &json!({"path":document.path,"root":document.root,"nodes":document.nodes,"components":document.components}),
            )?;
            write_json(
                &dir.join(format!("{name}.references.json")),
                &document.references,
            )
        };
        export(&prefix, source)?;
        if scene.serialized.is_some() {
            export(&format!("{prefix}.expanded"), scene)?;
            write_json(
                &dir.join(format!("{prefix}.source.issues.json")),
                &source.issues,
            )?;
        }
        write_json(&dir.join(format!("{prefix}.issues.json")), &scene.issues)?;
    }
    let partial = preview_status != "READY"
        || content == "emptyOrUniform"
        || scene
            .issues
            .iter()
            .any(|i| matches!(i.severity, "warning" | "error"));
    Ok(
        json!({"status": if partial { "Partial" } else { "Complete" }, "path":source.path,"nodes":source.nodes.len(),"components":source.components.len(),
        "componentTypes":counts(source.components.iter().map(|c| c.raw_type.as_str())),
        "scripts":source.components.iter().filter(|c| c.script_path.is_some()).count(),"references":source.references.len(),
        "referenceStatus":counts(source.references.iter().map(|r| r.status)),
        "hasExpandedInstances":scene.serialized.is_some(),"previewNodes":scene.nodes.len(),"previewComponents":scene.components.len(),
        "previewReferenceStatus":counts(scene.references.iter().map(|r| r.status)),
        "diagnosticCodes":counts(scene.issues.iter().map(|i| i.code)),
        "diagnosticSeverities":counts(scene.issues.iter().map(|i| i.severity)),
        "previewStatus":preview_status,"previewDiagnostics":preview_issues,"spriteCount":sprite_count,"labelCount":label_count,"spineLayers":spine_layers,"previewPng":png,"previewContent":content,
        "exportPrefix":dir.map(|_| prefix)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_requires_visible_nonuniform_pixels() {
        let clear = [0, 0, 0, 0];
        let mut image = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 255]));
        assert!(!visible_content(&image, clear));
        image.put_pixel(0, 0, image::Rgba([255; 4]));
        assert!(visible_content(&image, clear));
        let mut hidden = image::RgbaImage::new(2, 2);
        hidden.put_pixel(1, 1, image::Rgba([255, 0, 0, 0]));
        assert!(!visible_content(&hidden, clear));
    }

    fn parse(args: &[&str]) -> Result<Option<Options>> {
        options(&args.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn requires_headless_project_and_relative_documents() {
        assert!(parse(&["--external-project", "project"]).unwrap().is_none());
        assert!(parse(&["--nographics", "--external-project"]).is_err());
        assert!(
            parse(&[
                "--nographics",
                "--external-project",
                "p",
                "--external-scene",
                "assets/../secret.scene"
            ])
            .is_err()
        );
        let opts = parse(&[
            "--nographics",
            "--external-project",
            "p",
            "--external-scene",
            "assets/a.scene",
            "--external-scene",
            "assets/b.prefab",
            "--external-audit-prefabs",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(opts.scenes.len(), 2);
        assert!(opts.audit_prefabs);
        assert!(
            parse(&[
                "--nographics",
                "--external-project",
                "p",
                "--external-audit-prefabs",
                "--external-audit-prefabs"
            ])
            .is_err()
        );
        let opts = parse(&[
            "-nographics",
            "--external-project",
            "p",
            "--creator-engine",
            "creator",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(opts.engine.as_deref(), Some(Path::new("creator")));
    }

    #[test]
    fn creator_link_needs_explicit_graphical_project_engine_and_entry() {
        let mut args: Vec<OsString> = ["--creator-link","--creator-engine","engine","--external-project","project",
            "--creator-start-scene","assets/Start.scene"].iter().map(OsString::from).collect();
        let opts = super::parse(&args).unwrap();
        assert!(opts.creator_link);
        assert!(!opts.creator_play);
        args.push("--creator-play".into());
        assert!(super::parse(&args).unwrap().creator_play);
        assert!(super::parse(&args[2..]).is_err());
        args.push("--creator-play".into());
        assert!(super::parse(&args).is_err());
        args.pop();
        args.pop();
        assert!(super::parse(&["--external-project".into(), "project".into(), "--creator-play".into()]).is_err());
        assert_eq!(opts.scenes, ["assets/Start.scene"]);
        assert!(super::parse(&args[1..]).is_err());
        assert!(super::parse(&args[..5]).is_err());
        args.push("--nographics".into());
        assert!(super::parse(&args).is_err());
        args.pop();
        args[6] = "assets/Scene.prefab".into();
        assert!(super::parse(&args).is_err());
        args[6] = "assets/../wrong.scene".into();
        assert!(super::parse(&args).is_err());
    }

    #[test]
    fn rejects_source_and_existing_outputs() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = stage.path().join("source");
        fs::create_dir(&root).unwrap();
        assert!(output_path(&root, &root.join("output")).is_err());
        assert!(output_path(&root, &root).is_err());
        assert!(output_path(&root, &stage.path().join("new")).is_ok());
    }
}
