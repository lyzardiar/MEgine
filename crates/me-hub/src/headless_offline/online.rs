use super::{NARROW, SIZE, click, focus, label, layout, node, press, wait, wait_flag};
use crate::{catalog::{Entry, Store}, input, offline_install as transaction, online::Progress,
    state::{Page, State, offline::Outcome, online::{Backend, Review, Stage, Status}}};
use me_distribution::Release;
use me_project::{ProjectError, Result, unique_id};
use std::{fs, path::PathBuf, sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}}};
use winit::keyboard::NamedKey;

const PRERELEASE: &str = "v2.1.0-alpha.0";
const PRERELEASE_ACTION: &str = "HubOnlineRelease_v2.1.0-alpha.0";

#[derive(Default)]
struct Script {
    queried: AtomicUsize,
    release_query: AtomicBool,
    previewed: AtomicUsize,
    attempts: Arc<AtomicUsize>,
    finish: Arc<AtomicBool>,
}

impl Backend for Script {
    fn discover(&self, _cancel: &AtomicBool) -> Result<Vec<Release>> {
        self.queried.fetch_add(1, Ordering::AcqRel);
        if !wait_flag(&self.release_query) { return Err(ProjectError::new("TestTimeout", "release discovery")); }
        Ok([PRERELEASE, "v2.0.4", "v2.0.3", "v2.0.2", "v2.0.1"].into_iter().map(|tag| Release {
            tag: tag.into(), version: tag[1..].into(), prerelease: tag == PRERELEASE,
        }).collect())
    }

    fn preview(&self, store: &Store, tag: &str, _cancel: &AtomicBool) -> Result<Review> {
        assert_eq!(tag, PRERELEASE);
        if self.previewed.fetch_add(1, Ordering::AcqRel) == 0 {
            return Err(ProjectError::new("EngineReleaseSignatureInvalid", "invalid test signature"));
        }
        let (attempts, finish) = (self.attempts.clone(), self.finish.clone());
        let destination = store.dir.join("engines").join("2.1.0-alpha.0-build-b");
        let installed_path = destination.clone();
        Ok(Review { tag: tag.into(), version: tag[1..].into(), build: "build-b".into(), bytes: 128, sha256: "a1".repeat(32), destination,
            install: Arc::new(move |store, cancel, progress| {
                match attempts.fetch_add(1, Ordering::AcqRel) {
                    0 => {
                        progress(Progress::Download { done: 32, total: 128 });
                        return Err(if wait_flag(cancel) { ProjectError::new("EngineInstallCancelled", "cancelled during download") }
                            else { ProjectError::new("TestTimeout", "download cancellation") });
                    }
                    1 => return Err(ProjectError::new("EngineDownloadIntegrityMismatch", "test checksum mismatch")),
                    _ => {}
                }
                progress(Progress::Download { done: 128, total: 128 });
                progress(Progress::Install(transaction::Event { phase: transaction::Phase::Publishing, bytes_read: 128, total_bytes: 128, cancellable: false, checkpoint: None }));
                if !wait_flag(&finish) { return Err(ProjectError::new("TestTimeout", "install publication")); }
                store.update(|catalog| { catalog.engines.push(installed_path.clone()); Ok(()) })?;
                Ok(transaction::Report { attempt_id: "test-online".into(), identity: None, package_fingerprint: None, payload_fingerprint: None,
                    phase: transaction::Phase::Registered, status: transaction::Status::Installed, error: None, path: Some(installed_path.clone()), recovery: Vec::new() })
            }),
        })
    }
}

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn online_installs_ui_requires_review_and_confirmation() {
    let root = Fixture(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/online-ui").join(unique_id().unwrap()));
    let store = Store::new(root.0.join("hub"));
    let existing = root.0.join("engine-a");
    store.update(|catalog| {
        catalog.engines.push(existing.clone());
        catalog.entries.push(Entry { root: root.0.join("project"), name: "Pinned project".into(), version: "2.0.4".into(), template: None,
            registered_at: 0, last_opened_at: None, engine: Some(existing.clone()), pinned: true, binding: None });
        Ok(())
    }).unwrap();
    let mut state = State::new(store.clone(), true);
    let script = Arc::new(Script::default());
    click(&mut state, "Nav_Installs").unwrap();
    assert!(state.page == Page::Installs);
    assert_eq!(layout(&state, SIZE).actionable("HubOnlineQuery"), cfg!(all(windows, target_arch = "x86_64")));
    state.online.backend = script.clone();
    assert_eq!(script.queried.load(Ordering::Acquire), 0);
    focus(&mut state, "HubOnlineQuery").unwrap();
    press(&mut state, NamedKey::Enter);
    assert!(matches!(&state.online.status, Status::Working(job) if job.stage == Stage::Query));
    assert!(!layout(&state, SIZE).actionable("HubImportOfflinePackage"));
    input::activate(&mut state, "HubImportOfflinePackage");
    assert!(state.modal.is_none());
    script.release_query.store(true, Ordering::Release);
    wait(&mut state, |state| matches!(state.online.status, Status::Releases), "online releases").unwrap();
    assert_eq!(script.queried.load(Ordering::Acquire), 1);
    assert!(!layout(&state, SIZE).actionable(PRERELEASE_ACTION));
    click(&mut state, "HubOnlineNext").unwrap();
    assert_eq!(label(&layout(&state, SIZE), "HubOnlinePage").unwrap(), "4–4 of 4");
    click(&mut state, "HubOnlinePrerelease").unwrap();
    assert!(layout(&state, SIZE).actionable(PRERELEASE_ACTION));
    click(&mut state, PRERELEASE_ACTION).unwrap();
    wait(&mut state, |state| matches!(&state.online.status, Status::Failed(_, Stage::Verify, failure) if failure.error.code == "EngineReleaseSignatureInvalid"), "signature failure").unwrap();
    assert!(!layout(&state, SIZE).actionable("HubOnlineConfirm"));
    input::activate(&mut state, "HubOnlineConfirm");
    assert_eq!(script.attempts.load(Ordering::Acquire), 0);
    click(&mut state, "HubOnlineRetry").unwrap();
    wait(&mut state, |state| matches!(state.online.status, Status::Review(_)), "verified release").unwrap();
    assert_eq!(state.focus, "HubOnlineBack");
    let review = layout(&state, SIZE);
    assert!(label(&review, "HubOnlineIdentity").unwrap().contains("build-b"));
    assert!(label(&review, "HubOnlineSize").unwrap().contains("128 B"));
    assert_eq!(label(&review, "HubOnlineHash").unwrap(), "a1".repeat(32));
    for size in [SIZE, [640, 480], NARROW] {
        let review = layout(&state, size);
        assert!(review.actionable("HubOnlineBack") && review.actionable("HubOnlineConfirm"), "review actions clipped at {size:?}");
    }
    click(&mut state, "HubOnlineConfirm").unwrap();
    wait(&mut state, |state| matches!(&state.online.status, Status::Working(job) if job.bytes == Some((32, 128))), "download progress").unwrap();
    let downloading = layout(&state, SIZE);
    assert_eq!(label(&downloading, "HubOnlineBytes").unwrap(), "32 B / 128 B");
    let width = |id| node(&downloading, id).unwrap().computed_rect.width;
    assert!((width("HubOnlineProgressFill") - width("HubOnlineProgress") * 0.25).abs() < 1.0);
    assert!(!downloading.actionable("HubAddEngineBtn") && !downloading.actionable("HubImportOfflinePackage"));
    press(&mut state, NamedKey::Escape);
    wait(&mut state, |state| matches!(state.online.status, Status::Done(Outcome::Cancelled)), "download cancellation").unwrap();
    click(&mut state, "HubOnlineBack").unwrap();
    click(&mut state, PRERELEASE_ACTION).unwrap();
    wait(&mut state, |state| matches!(state.online.status, Status::Review(_)), "preview after cancellation").unwrap();
    click(&mut state, "HubOnlineConfirm").unwrap();
    wait(&mut state, |state| matches!(&state.online.status, Status::Failed(_, Stage::Download, failure) if failure.error.code == "EngineDownloadIntegrityMismatch"), "failed download").unwrap();
    click(&mut state, "HubOnlineRetry").unwrap();
    wait(&mut state, |state| matches!(state.online.status, Status::Review(_)), "reverified retry").unwrap();
    assert_eq!(script.previewed.load(Ordering::Acquire), 4);
    assert_eq!(script.attempts.load(Ordering::Acquire), 2);
    click(&mut state, "HubOnlineConfirm").unwrap();
    let publishing = wait(&mut state, |state| matches!(&state.online.status, Status::Working(job) if job.stage == Stage::Install(crate::state::offline::Phase::Publishing)), "non-cancellable publication");
    let cancellable = layout(&state, SIZE).actionable("HubOnlineCancel");
    script.finish.store(true, Ordering::Release);
    publishing.unwrap();
    assert!(!cancellable);
    wait(&mut state, |state| matches!(state.online.status, Status::Done(Outcome::Installed { .. })) && state.snapshot.catalog.engines.len() == 2, "registered engine snapshot").unwrap();
    let catalog = store.load().unwrap();
    assert_eq!(catalog.engines, [existing.clone(), store.dir.join("engines/2.1.0-alpha.0-build-b")]);
    assert!(catalog.entries[0].pinned && catalog.entries[0].engine.as_ref() == Some(&existing));
    click(&mut state, "HubOnlineClose").unwrap();
    assert!(layout(&state, SIZE).actionable("HubImportOfflinePackage"));
}
