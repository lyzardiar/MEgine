//! Explicit, user-selected Windows release installation. No automatic launch or project migration.
use crate::{catalog::Store, engine_package::OpenPackage, install::ROLES, offline_install::{self as txn, Identity}};
use me_distribution::{Error, Plan, Release};
use me_project::{ProjectError, Result, cache_paths::to_verbatim_fs_path, same_absolute_path, unique_id};
use std::{fs::File, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}};

#[derive(Clone, Debug, serde::Serialize)]
pub struct Preview { pub destination: PathBuf, pub plan: Plan }

pub enum Progress {
    Download { done: u64, total: u64 },
    Install(txn::Event),
}

fn supported() -> Result<()> {
    if cfg!(all(windows, target_arch = "x86_64")) { Ok(()) }
    else { Err(ProjectError::new("EngineReleaseUnsupported", "published engine packages require Windows x64")) }
}

fn failure(error: Error) -> ProjectError {
    let code = match error {
        Error::Cancelled => "EngineInstallCancelled",
        Error::Invalid(_) => "EngineReleaseInvalid",
        Error::Network(_) | Error::Io(_) => "EngineDownloadFailed",
    };
    ProjectError::new(code, error.to_string())
}

fn identity(plan: &Plan) -> Identity {
    Identity { host_os: "windows".into(), host_arch: "x86_64".into(),
        engine_version: plan.version().into(), build_id: plan.build_id().into() }
}

pub fn discover(cancel: &AtomicBool) -> Result<Vec<Release>> {
    supported()?;
    me_distribution::discover(cancel).map_err(failure)
}

pub fn preview(store: &Store, tag: &str, cancel: &AtomicBool) -> Result<Preview> {
    supported()?;
    let plan = me_distribution::resolve(tag, cancel).map_err(failure)?;
    Ok(Preview { destination: txn::destination(store, &identity(&plan))?, plan })
}

#[cfg(windows)]
fn create_download(path: &Path) -> Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_OPEN_REPARSE_POINT};
    // No second handle can replace, write, or execute the partial package. A crash also closes the handle.
    File::options().read(true).write(true).create_new(true).share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path).map_err(|error| ProjectError::at("EngineDownloadFailed", path, error))
}

#[cfg(not(windows))]
fn create_download(_: &Path) -> Result<File> {
    Err(ProjectError::new("EngineReleaseUnsupported", "Windows is required for exclusive download staging"))
}

pub fn install(store: &Store, preview: &Preview, cancel: &AtomicBool, mut progress: impl FnMut(Progress)) -> Result<txn::Report> {
    supported()?;
    let plan = &preview.plan;
    let expected = identity(plan);
    if !same_absolute_path(&txn::destination(store, &expected)?, &preview.destination) {
        return Err(ProjectError::new("EngineIdentityMismatch", "installation destination changed after preview"));
    }
    if cancel.load(Ordering::Acquire) { return Err(failure(Error::Cancelled)); }
    let _pins = txn::pin_store(store)?;
    let root = to_verbatim_fs_path(&store.dir).map_err(|error| ProjectError::at("EngineDownloadFailed", &store.dir, error))?;
    let path = root.join(format!(".mengine-download-{}.partial", unique_id()?));
    let total = plan.bytes();
    progress(Progress::Download { done: 0, total });
    let file = plan.download(create_download(&path)?, cancel, |done| progress(Progress::Download { done, total })).map_err(failure)?;
    let package = OpenPackage::from_file(&path, file)?;
    if package.preview().identity != expected || package.preview().roles != ROLES {
        return Err(ProjectError::new("EngineIdentityMismatch", "signed package must contain the selected Editor, CLI and Player build"));
    }
    Ok(txn::import_verified(store, &path, package, cancel, |event| progress(Progress::Install(event))))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use me_project::StagingDir;
    use std::{fs, io::Write};

    #[test]
    fn online_download_is_exclusive_and_removed_on_every_close() {
        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let store = Store::new(temp.path().join("private"));
        let _pins = txn::pin_store(&store).unwrap();
        let path = store.dir.join("exclusive.partial");
        let mut file = create_download(&path).unwrap();
        file.write_all(b"untouched").unwrap();
        assert!(create_download(&path).is_err());
        assert!(fs::write(&path, b"replaced").is_err());
        assert!(fs::rename(&path, temp.path().join("other")).is_err());
        assert!(fs::remove_file(&path).is_err());
        assert_eq!(file.metadata().unwrap().len(), 9);
        drop(file);
        assert!(!path.try_exists().unwrap());
        fs::write(&path, b"existing").unwrap();
        assert!(create_download(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"existing");
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn online_preview_cannot_change_store_and_cancellation_creates_no_state() {
        let plan = me_distribution::verify("mengine-v2.0.0-alpha.0",
            include_bytes!("../../../releases/windows/mengine-v2.0.0-alpha.0/SHA256SUMS.txt"),
            include_bytes!("../../../releases/windows/mengine-v2.0.0-alpha.0/SHA256SUMS.txt.p7s"),
            include_bytes!("../../me-distribution/tests/fixtures/release.json")).unwrap();
        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let store = Store::new(temp.path().join("private"));
        let mut review = Preview { destination: txn::destination(&store, &identity(&plan)).unwrap(), plan };
        let cancel = AtomicBool::new(true);
        let run = |review: &Preview| install(&store, review, &cancel, |_| panic!("unexpected download")).err().unwrap().code;
        assert_eq!(run(&review), "EngineInstallCancelled");
        cancel.store(false, Ordering::Release);
        review.destination = temp.path().to_owned();
        assert_eq!(run(&review), "EngineIdentityMismatch");
        assert!(!store.dir.exists());
    }
}
