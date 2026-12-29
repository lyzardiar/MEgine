use super::{Effect, Page, State, Update};
use crate::catalog::Store;
use me_project::{ProjectError, Role};
use std::{path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}}, thread, time::{Duration, Instant}};

#[derive(Clone, Debug)]
pub struct Preview {
    pub package: PathBuf,
    pub destination: PathBuf,
    pub engine_version: String,
    pub build_id: String,
    pub host_os: String,
    pub host_arch: String,
    pub roles: Vec<Role>,
    pub fingerprint: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Extracting, Verified, Publishing, Registered }

impl Phase {
    pub fn label(self) -> &'static str {
        match self { Self::Extracting => "Extracting and verifying", Self::Verified => "Verified", Self::Publishing => "Publishing", Self::Registered => "Registered" }
    }

    fn cancellable(self) -> bool { matches!(self, Self::Extracting | Self::Verified) }
}

#[derive(Clone, Debug)]
pub enum Event { Phase { phase: Phase, cancellable: bool }, Bytes { done: u64, total: u64 } }

#[derive(Clone, Debug)]
pub enum Outcome { Installed { recovery: Option<Failure> }, AlreadyInstalled { recovery: Option<Failure> }, Recovered(String), Cancelled }

impl Outcome {
    pub fn recovery(&self) -> Option<&Failure> {
        match self { Self::Installed { recovery } | Self::AlreadyInstalled { recovery } => recovery.as_ref(), _ => None }
    }
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub error: ProjectError,
    pub path: Option<PathBuf>,
    pub phase: Option<Phase>,
}

impl Failure {
    pub fn new(error: ProjectError, path: Option<PathBuf>) -> Self { Self { path: error.path.clone().or(path), error, phase: None } }
}

pub type Report = std::result::Result<Outcome, Failure>;
pub type PreviewResult = std::result::Result<Preview, Failure>;

pub trait Backend: Send + Sync {
    fn preview(&self, store: &Store, path: &Path) -> PreviewResult;
    fn import(&self, store: &Store, confirmed: &Preview, cancel: &AtomicBool, publish: &mut dyn FnMut(Event)) -> Report;
    fn recover(&self, store: &Store) -> Report;
}

pub enum Status {
    Idle,
    Reading(PathBuf),
    Review(Preview),
    Running(Job),
    Recovering,
    Done(Report),
}

pub struct Job {
    pub phase: Phase,
    pub bytes: Option<(u64, u64)>,
    pub cancellable: bool,
    pub cancel: Arc<AtomicBool>,
}

impl Job {
    pub fn can_cancel(&self) -> bool { self.cancellable && self.phase.cancellable() && !self.cancel.load(Ordering::Acquire) }
}

pub struct Offline {
    pub backend: Arc<dyn Backend>,
    pub status: Status,
    pub last_package: Option<PathBuf>,
    pub recovery_required: bool,
}

impl Default for Offline {
    fn default() -> Self { Self { backend: Arc::new(super::offline_tx::Transaction), status: Status::Idle, last_package: None, recovery_required: false } }
}

impl Offline {
    pub fn busy(&self) -> bool { matches!(self.status, Status::Reading(_) | Status::Running(_) | Status::Recovering) }
    pub fn working(&self) -> bool { matches!(self.status, Status::Running(_) | Status::Recovering) }
    pub fn may_choose(&self) -> bool { !self.busy() && !self.recovery_required }
}

pub(super) enum Message { Preview(PreviewResult), Event(Event), Done(Report) }

impl State {
    pub fn preview_offline(&mut self, path: PathBuf) {
        if !self.may_choose_offline() { return; }
        self.online.status = super::online::Status::Idle;
        let backend = self.offline.backend.clone();
        self.offline.last_package = Some(path.clone());
        self.offline.status = Status::Reading(path.clone());
        self.modal = None;
        self.modal_error = None;
        self.offline_focus("HubImportOfflinePackage");
        let (store, tx) = (self.store.clone(), self.tx.clone());
        thread::spawn(move || {
            let result = backend.preview(&store, &path);
            let _ = tx.send(Update::Offline(Box::new(Message::Preview(result))));
        });
    }

    pub fn recover_offline(&mut self) {
        if self.offline.busy() || self.engine_change_busy() || self.state_error.is_some() { return; }
        self.online.status = super::online::Status::Idle;
        let backend = self.offline.backend.clone();
        self.offline.status = Status::Recovering;
        let (store, tx) = (self.store.clone(), self.tx.clone());
        thread::spawn(move || { let _ = tx.send(Update::Offline(Box::new(Message::Done(backend.recover(&store))))); });
    }

    fn import_offline(&mut self) {
        if !self.may_choose_offline() || self.online.active() { return; }
        let Status::Review(preview) = &self.offline.status else { return; };
        let backend = self.offline.backend.clone();
        let preview = preview.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.offline.status = Status::Running(Job { phase: Phase::Extracting, bytes: None, cancellable: true, cancel: cancel.clone() });
        self.offline_focus("HubOfflineCancel");
        let (store, tx) = (self.store.clone(), self.tx.clone());
        thread::spawn(move || {
            let mut sent = Instant::now() - Duration::from_millis(50);
            let mut publish = |event| {
                if let Event::Bytes { done, total } = event {
                    if done != total && sent.elapsed() < Duration::from_millis(50) { return; }
                    sent = Instant::now();
                }
                let _ = tx.send(Update::Offline(Box::new(Message::Event(event))));
            };
            let result = backend.import(&store, &preview, &cancel, &mut publish);
            let _ = tx.send(Update::Offline(Box::new(Message::Done(result))));
        });
    }

    pub fn offline_action(&mut self, id: &str) -> Option<Effect> {
        if self.page != Page::Installs || self.modal.is_some() { return None; }
        match id {
            "HubOfflineInstall" => self.import_offline(),
            "HubOfflineCancel" => self.cancel_offline(),
            "HubOfflineDismiss" if matches!(self.offline.status, Status::Review(_) | Status::Done(_)) => {
                self.offline.status = Status::Idle;
                self.set_focus("HubImportOfflinePackage");
            }
            "HubOfflineRetry" if self.offline.may_choose() => {
                if let Some(path) = self.offline.last_package.clone() { self.preview_offline(path); }
            }
            "HubOfflineRecover" => self.recover_offline(),
            _ => {}
        }
        None
    }

    pub fn cancel_offline(&mut self) {
        if let Status::Running(job) = &self.offline.status && job.can_cancel() {
            job.cancel.store(true, Ordering::Release);
        }
    }

    pub fn offline_escape(&mut self) -> bool {
        if self.page != Page::Installs || !self.focus.starts_with("HubOffline") { return false; }
        match self.offline.status {
            Status::Review(_) => { self.offline_action("HubOfflineDismiss"); true }
            Status::Running(_) => { self.cancel_offline(); true }
            _ => false,
        }
    }

    fn offline_focus(&mut self, id: &str) {
        if self.page == Page::Installs && self.modal.is_none() && (self.focus.starts_with("HubOffline") || matches!(self.focus.as_str(), "HubImportOfflinePackage" | "ConfirmPath" | "HubPathInput" | "HubPathBrowse")) {
            self.set_focus(id);
        }
    }

    pub(super) fn accept_offline(&mut self, message: Message) {
        match message {
            Message::Preview(result) => {
                self.offline.status = match result {
                    Ok(preview) => Status::Review(preview),
                    Err(mut failure) => {
                        if failure.path.is_none() { failure.path.clone_from(&self.offline.last_package); }
                        Status::Done(Err(failure))
                    }
                };
                self.offline_focus(if matches!(self.offline.status, Status::Review(_)) { "HubOfflineDismiss" } else { "HubOfflineRetry" });
            }
            Message::Event(event) => if let Status::Running(job) = &mut self.offline.status {
                match event {
                    Event::Phase { phase, cancellable } => { job.phase = phase; job.cancellable = cancellable; }
                    Event::Bytes { done, total } => job.bytes = Some((done, total)),
                }
                if !job.can_cancel() && self.focus == "HubOfflineCancel" { self.offline_focus("HubReverifyEnginesBtn"); }
            },
            Message::Done(mut result) => {
                let recovering = matches!(self.offline.status, Status::Recovering);
                if let Err(failure) = &mut result && failure.phase.is_none() && let Status::Running(job) = &self.offline.status { failure.phase = Some(job.phase); }
                self.offline.recovery_required = result.as_ref().err().is_some_and(|failure| recovering || failure.error.code == "EngineInstallRecoveryRequired")
                    || result.as_ref().is_ok_and(|outcome| outcome.recovery().is_some());
                if self.offline.recovery_required && self.page != Page::Installs { self.notice = "Offline installation recovery required · Installs".into(); }
                if result.is_ok() { self.refresh_snapshot(); }
                self.offline.status = if matches!(&result, Ok(Outcome::Recovered(summary)) if summary.is_empty()) && self.offline.last_package.is_none() {
                    Status::Idle
                } else { Status::Done(result) };
                let target = if self.offline.recovery_required { "HubOfflineRecover" }
                    else if matches!(self.offline.status, Status::Done(Err(_) | Ok(Outcome::Cancelled | Outcome::Recovered(_)))) && self.offline.last_package.is_some() { "HubOfflineRetry" }
                    else { "HubImportOfflinePackage" };
                self.offline_focus(target);
            }
        }
    }
}
