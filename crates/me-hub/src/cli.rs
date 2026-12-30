use crate::{catalog::{Entry, Store, import_project}, install::{Install, scaffold}, launch_runner::{Attempt, Failure, Poll, Request, WAIT}};
use me_project::{EngineInfo, EngineManifest, Project, ProjectError, ProjectTemplate, Role, same_directory};
use me_project::active_lock::{CacheLockConflict, ConflictReason, probe_active_sessions};
use serde::Serialize;
use std::{ffi::OsString, path::{Path, PathBuf}, process::ExitCode, thread, time::Duration};

mod cache;
mod offline;

pub const USAGE: &str = "\
me-hub [--state-dir DIR] [--verify-hub-ui [--output-dir] DIR]
me-hub [--state-dir DIR] ui-selfcheck --out-dir DIR
me-hub [--state-dir DIR] --verify-hub-pinning-ui DIR
me-hub --state-dir DIR --verify-hub-binding-ui FROM-INSTALL TO-INSTALL OUTPUT-DIR
me-hub [--state-dir DIR] --verify-hub-cache-ui DIR
me-hub [--state-dir DIR] --verify-hub-offline-ui PACKAGE OUTPUT-DIR
me-hub [--state-dir DIR] engine add DIR | engine describe
me-hub [--state-dir DIR] engine releases | engine preview TAG | engine install TAG
me-hub [--state-dir DIR] engine import PACKAGE [--phase-control DIR [--pause-at Extracting|Verified|Renamed|Registered]]
me-hub [--state-dir DIR] engine recover
me-hub [--state-dir DIR] project list | scan DIR | add DIR-OR-MANIFEST | relocate OLD NEW
me-hub [--state-dir DIR] project new DIR --template 2d|pixel-2d|3d|empty|cavern-lantern --name NAME --engine DIR
me-hub [--state-dir DIR] project switch-engine DIR --engine DIR
me-hub [--state-dir DIR] project rollback-engine DIR
me-hub [--state-dir DIR] project open DIR --target editor|player [--engine DIR] [--scene RELATIVE] [--headless]
me-hub [--state-dir DIR] project cache-inspect DIR
me-hub [--state-dir DIR] project cache-clean DIR [--clear-readonly]
me-hub [--state-dir DIR] project cache-rebuild DIR [--engine DIR] [--clear-readonly] [--timeout-ms MS]
me-hub [--state-dir DIR] project cache-recover DIR --action rollback|purge [--clear-readonly]";

#[derive(Serialize)]
struct Listing {
    recent: Vec<Row>,
    discovered: Vec<ListedEntry>,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct Row {
    entry: ListedEntry,
    status: String,
}

// Keep the established CLI output independent of fields added to the persisted UI state.
#[derive(Serialize)]
#[serde(remote = "Entry")]
struct EntryOutput {
    root: PathBuf,
    name: String,
    version: String,
    template: Option<ProjectTemplate>,
    registered_at: u64,
    last_opened_at: Option<u64>,
    engine: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(transparent)]
struct ListedEntry(#[serde(with = "EntryOutput")] Entry);

pub fn error(message: impl Into<String>) -> ProjectError { ProjectError::new("InvalidArgument", message) }

pub fn execute(store: &Store, args: &[OsString]) -> Result<ExitCode, Failure> {
    let name = |i: usize| args.get(i).and_then(|arg| arg.to_str()).unwrap_or_default();
    let path = |i: usize| args.get(i).map(PathBuf::from).ok_or_else(|| error("missing path"));
    match (name(0), name(1), args.len()) {
        ("project", command @ ("cache-inspect" | "cache-clean" | "cache-rebuild" | "cache-recover"), _) => cache::execute(store, command, &args[2..])?,
        ("engine", "import", _) => return offline::import(store, &args[2..]),
        ("engine", "releases", 2) => return offline::release(store, None, false),
        ("engine", command @ ("preview" | "install"), 3) => return offline::release(store, Some(name(2)), command == "install"),
        ("engine", "recover", 2) => return Ok(offline::recover(store)),
        ("engine", "describe", 2) => {
            let info = EngineInfo::current(Role::Cli);
            let binary = |role: Role| PathBuf::from(format!("me-{}{}", role.flag(), std::env::consts::EXE_SUFFIX));
            emit(&EngineManifest { schema_version: info.schema_version, engine_version: info.engine_version, build_id: info.build_id,
                host_os: info.host_os, host_arch: info.host_arch, editor: binary(Role::Editor), cli: binary(Role::Cli), player: Some(binary(Role::Player)) });
        }
        ("engine", "add", 3) => {
            let install = add_engine(store, &path(2)?)?;
            emit(&install.manifest);
        }
        ("project", "scan", 3) => {
            add_scan(store, &path(2)?)?;
            emit(&listing(store)?);
        }
        ("project", "list", 2) => emit(&listing(store)?),
        ("project", "switch-engine", 5) | ("project", "rollback-engine", 3) => {
            let engine = if name(1) == "switch-engine" {
                let options = Options::parse(&args[3..], &["--engine"], &[])?;
                Some(PathBuf::from(options.required("--engine")?))
            } else { None };
            if args[2].is_empty() || engine.as_ref().is_some_and(|p| p.as_os_str().is_empty()) { return Err(error("missing path").into()); }
            let draft = crate::binding::prepare(store, &path(2)?, engine.as_deref())?;
            emit(&crate::binding::commit(store, draft, &std::sync::atomic::AtomicBool::new(false))?);
        }
        ("project", "add", 3) => {
            let project = import_project(&path(2)?)?;
            let (entry, duplicate) = store.update(|catalog| Ok(catalog.register(&project)))?;
            emit(&(ListedEntry(entry), duplicate));
        }
        ("project", "relocate", 4) => {
            let project = import_project(&path(3)?)?;
            emit(&ListedEntry(store.relocate(&path(2)?.absolute_from_cwd()?, &project, false)?));
        }
        ("project", "new", _) if args.len() >= 3 => {
            let options = Options::parse(&args[3..], &["--engine", "--name", "--template"], &[])?;
            let engine = options.required("--engine")?;
            let name = options.required("--name")?.to_str().ok_or_else(|| error("name must be UTF-8"))?;
            if name.trim().is_empty() { return Err(error("--name must not be blank").into()); }
            let template = ProjectTemplate::parse(options.required("--template")?.to_str().unwrap_or_default())?;
            let project = scaffold(store, &path(2)?.absolute_from_cwd()?, name, template, Path::new(engine))?;
            emit(&project.manifest);
        }
        ("project", "open", _) if args.len() >= 3 => {
            let options = Options::parse(&args[3..], &["--engine", "--scene", "--target", "--timeout-ms"], &["--headless"])?;
            let role = match options.required("--target")?.to_str() {
                Some("editor") => Role::Editor,
                Some("player") => Role::Player,
                _ => return Err(error("--target requires editor or player").into()),
            };
            let headless = options.present("--headless");
            let timeout = options.get("--timeout-ms").map(|value| {
                if !headless { return Err(error("--timeout-ms requires --headless")); }
                value.to_str().and_then(|value| value.parse::<u64>().ok()).filter(|value| (1..=30000).contains(value))
                    .map(Duration::from_millis).ok_or_else(|| error("--timeout-ms requires 1..30000"))
            }).transpose()?.unwrap_or(WAIT);
            let request = Request { root: path(2)?, role, engine: options.get("--engine").map(PathBuf::from), scene: options.get("--scene").map(PathBuf::from), headless };
            let mut attempt = Attempt::start(store.clone(), request, timeout)?;
            loop {
                match attempt.poll() {
                    Poll::Pending => thread::sleep(Duration::from_millis(20)),
                    Poll::Timeout => return Err(attempt.failure("StartupTimeout", "child did not report Ready before the deadline")),
                    Poll::Finished(result) => { emit(&(result?, me_project::cache_paths::to_display_path(&attempt.dir))); break; }
                }
            }
        }
        _ => return Err(error(USAGE).into()),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn add_scan(store: &Store, path: &Path) -> me_project::Result<()> {
    let root = path.canonicalize().map_err(|err| ProjectError::at("ScanFolderUnreadable", path, err))?;
    if !root.is_dir() { return Err(ProjectError::at("ScanFolderUnreadable", path, "expected a folder")); }
    store.update(|catalog| {
        if !catalog.scan_dirs.iter().any(|known| same_directory(known, &root)) {
            catalog.scan_dirs.push(root);
        }
        Ok(())
    })
}

pub fn add_engine(store: &Store, path: &Path) -> me_project::Result<Install> {
    let install = Install::load(path)?;
    install.verify_registration()?;
    store.update(|catalog| {
        if !catalog.engines.iter().any(|known| same_directory(known, &install.root)) {
            crate::offline_install::check_manual_registration(catalog, &install)?;
            catalog.engines.push(install.root.clone());
        }
        Ok(())
    })?;
    Ok(install)
}

fn listing(store: &Store) -> me_project::Result<Listing> {
    let mut catalog = store.load()?;
    let (discovered, warnings) = catalog.discover();
    catalog.sorted();
    let recent = catalog.entries.into_iter().map(|mut entry| {
        let status = match Project::open(&entry.root) {
            Ok(project) => {
                entry.name = project.manifest.name.clone();
                entry.version = project.manifest.engine_version.clone();
                project.scene(None, Role::Editor, false).map_or_else(|err| err.code, |_| "Available".into())
            }
            Err(error) => error.code,
        };
        Row { entry: ListedEntry(entry), status }
    }).collect();
    Ok(Listing { recent, discovered: discovered.into_iter().map(ListedEntry).collect(), warnings })
}

pub fn emit(value: &impl Serialize) {
    println!("{}", ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default()).expect("Hub result serializable"));
}

#[test]
fn hpin_cli_preserves_the_listing_entry_shape() {
    let entry = Entry { root: "project".into(), name: "中文".into(), version: "1.2.3".into(), template: None,
        registered_at: 4, last_opened_at: Some(7), engine: None, pinned: true, binding: None };
    let listing = Listing { recent: vec![Row { entry: ListedEntry(entry.clone()), status: "Available".into() }],
        discovered: vec![ListedEntry(entry)], warnings: vec![] };
    assert_eq!(ron::to_string(&listing).unwrap(), concat!(
        "(recent:[(entry:(root:\"project\",name:\"中文\",version:\"1.2.3\",template:None,registered_at:4,last_opened_at:Some(7),engine:None),status:\"Available\")],",
        "discovered:[(root:\"project\",name:\"中文\",version:\"1.2.3\",template:None,registered_at:4,last_opened_at:Some(7),engine:None)],warnings:[])"));
}

pub fn failure_exit(failure: &Failure) -> u8 {
    if failure.attempt_dir.is_some() { return 5; }
    match failure.error.code.as_str() {
        "InvalidArgument" => 2,
        "EngineInstallCancelled" => 6,
        "EngineReleaseInvalid" | "EngineDownloadFailed" | "EngineReleaseUnsupported" => 4,
        "EngineUnavailable" | "EngineIdentityMismatch" | "EnginePackageConflict" | "EngineInstallControlFailed" | "EngineInstallRecoveryRequired" |
        "VersionMismatch" | "SelectEngine" | "UnsupportedTemplate" => 4,
        "LaunchInProgress" | "LaunchLogFailed" | "CacheInUse" | "CacheMaintenanceInProgress" | "RebuildFailedRestored" |
        "RebuildCancelled" | "RebuildFailedEmpty" | "RebuildRollbackFailed" | "CacheLogFailed" | "CacheIoFailed" => 5,
        _ => 3,
    }
}

pub(crate) fn cache_failure(root: &Path, mut error: ProjectError) -> Failure {
    let conflict = match error.code.as_str() {
        "CacheInUse" if error.message.contains("OsHandleSharingViolation") =>
            Some(CacheLockConflict { reason: ConflictReason::OsHandleSharingViolation, active_holders: Vec::new() }),
        "CacheInUse" | "CacheMaintenanceInProgress" => {
            let active_holders = Project::open(root).and_then(|project| probe_active_sessions(&project.root))
                .map(|(_, holders)| holders).unwrap_or_default();
            Some(CacheLockConflict { reason: ConflictReason::ActiveLockHeld, active_holders })
        }
        _ => None,
    };
    error.message = crate::path_fmt::clean_error_text(&error.message);
    Failure { error, attempt_dir: None, lock_conflict: conflict }
}

struct Options<'a>(Vec<(&'a str, Option<&'a std::ffi::OsStr>)>);

impl<'a> Options<'a> {
    fn parse(args: &'a [OsString], valued: &[&str], switches: &[&str]) -> me_project::Result<Self> {
        let mut output = Self(Vec::new());
        let mut args = args.iter().peekable();
        while let Some(flag) = args.next() {
            let flag = flag.to_str().ok_or_else(|| error("invalid option"))?;
            if output.present(flag) { return Err(error(format!("duplicate {flag}"))); }
            let value = if valued.contains(&flag) {
                Some(args.next_if(|value| !value.to_string_lossy().starts_with("--")).ok_or_else(|| error(format!("{flag} requires a value")))?.as_os_str())
            } else if switches.contains(&flag) {
                None
            } else { return Err(error(format!("unknown option {flag}"))); };
            output.0.push((flag, value));
        }
        Ok(output)
    }

    fn present(&self, name: &str) -> bool { self.0.iter().any(|(flag, _)| *flag == name) }
    fn get(&self, name: &str) -> Option<&'a std::ffi::OsStr> { self.0.iter().find(|(flag, _)| *flag == name).and_then(|(_, value)| *value) }
    fn required(&self, name: &str) -> me_project::Result<&'a std::ffi::OsStr> { self.get(name).ok_or_else(|| error(format!("{name} is required"))) }
}

trait AbsolutePath {
    fn absolute_from_cwd(&self) -> me_project::Result<PathBuf>;
}

impl AbsolutePath for Path {
    fn absolute_from_cwd(&self) -> me_project::Result<PathBuf> {
        std::path::absolute(self).map_err(|err| ProjectError::at("InvalidPath", self, err))
    }
}
