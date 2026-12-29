use super::{Effect, Page, State, Update, offline::{Failure, Outcome, Phase}, offline_tx};
use crate::{catalog::Store, offline_install as transaction, online as service};
use me_distribution::Release;
use me_project::Result;
use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, Ordering}}, thread, time::{Duration, Instant}};

pub const RELEASES_PER_PAGE: usize = 3;
pub const RELEASE_PREFIX: &str = "HubOnlineRelease_";

type Install = dyn Fn(&Store, &AtomicBool, &mut dyn FnMut(service::Progress)) -> Result<transaction::Report> + Send + Sync;

pub struct Review {
    pub tag: String,
    pub version: String,
    pub build: String,
    pub bytes: u64,
    pub sha256: String,
    pub destination: PathBuf,
    pub install: Arc<Install>,
}

pub trait Backend: Send + Sync {
    fn supported(&self) -> bool { true }
    fn discover(&self, cancel: &AtomicBool) -> Result<Vec<Release>>;
    fn preview(&self, store: &Store, tag: &str, cancel: &AtomicBool) -> Result<Review>;
}

struct Network;

impl Backend for Network {
    fn supported(&self) -> bool { cfg!(all(windows, target_arch = "x86_64")) }

    fn discover(&self, cancel: &AtomicBool) -> Result<Vec<Release>> { service::discover(cancel) }

    fn preview(&self, store: &Store, tag: &str, cancel: &AtomicBool) -> Result<Review> {
        let preview = service::preview(store, tag, cancel)?;
        let plan = &preview.plan;
        Ok(Review { tag: plan.tag().into(), version: plan.version().into(), build: plan.build_id().into(),
            bytes: plan.bytes(), sha256: plan.sha256().into(), destination: preview.destination.clone(),
            install: Arc::new(move |store, cancel, publish| service::install(store, &preview, cancel, publish)) })
    }
}

#[derive(Clone)]
pub enum Retry { Query, Verify(String) }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stage { Query, Verify, Download, Install(Phase) }

pub struct Job {
    pub stage: Stage,
    pub bytes: Option<(u64, u64)>,
    pub cancellable: bool,
    pub cancel: Arc<AtomicBool>,
}

impl Job {
    pub fn can_cancel(&self) -> bool { self.cancellable && !self.cancel.load(Ordering::Acquire) }
}

pub enum Status { Idle, Releases, Review(Review), Working(Job), Failed(Retry, Stage, Failure), Done(Outcome) }

pub struct Online {
    pub backend: Arc<dyn Backend>,
    pub status: Status,
    pub releases: Vec<Release>,
    pub show_prereleases: bool,
    pub page: usize,
}

impl Default for Online {
    fn default() -> Self { Self { backend: Arc::new(Network), status: Status::Idle, releases: Vec::new(), show_prereleases: false, page: 0 } }
}

impl Online {
    pub fn active(&self) -> bool { !matches!(self.status, Status::Idle) }
    pub fn busy(&self) -> bool { matches!(self.status, Status::Working(_)) }
    pub fn filtered(&self) -> impl Iterator<Item = &Release> {
        self.releases.iter().filter(|release| self.show_prereleases || !release.prerelease)
    }
    pub fn page_count(&self) -> usize { self.filtered().count().div_ceil(RELEASES_PER_PAGE) }
    pub fn visible(&self) -> impl Iterator<Item = &Release> { self.filtered().skip(self.page * RELEASES_PER_PAGE).take(RELEASES_PER_PAGE) }
}

pub(super) enum Message {
    Releases(Result<Vec<Release>>),
    Review(String, Result<Review>),
    Progress(service::Progress),
    Installed(String, Result<transaction::Report>),
}

impl State {
    pub fn may_query_online(&self) -> bool {
        self.online.backend.supported() && self.state_error.is_none() && self.offline.may_choose() && !self.online.busy() && !self.engine_registration_running
    }

    fn online_job(&mut self, stage: Stage, bytes: Option<(u64, u64)>) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.online.status = Status::Working(Job { stage, bytes, cancellable: true, cancel: cancel.clone() });
        self.online_focus("HubOnlineCancel");
        cancel
    }

    fn lookup_online(&mut self, retry: Retry) {
        if !self.may_query_online() { return; }
        let stage = match retry { Retry::Query => Stage::Query, Retry::Verify(_) => Stage::Verify };
        let cancel = self.online_job(stage, None);
        let (backend, store, tx) = (self.online.backend.clone(), self.store.clone(), self.tx.clone());
        thread::spawn(move || {
            let message = match retry {
                Retry::Query => Message::Releases(backend.discover(&cancel)),
                Retry::Verify(tag) => { let result = backend.preview(&store, &tag, &cancel); Message::Review(tag, result) }
            };
            let _ = tx.send(Update::Online(Box::new(message)));
        });
    }

    fn install_online(&mut self) {
        if !self.may_query_online() { return; }
        let Status::Review(review) = &self.online.status else { return; };
        let (tag, install, total) = (review.tag.clone(), review.install.clone(), review.bytes);
        let cancel = self.online_job(Stage::Download, Some((0, total)));
        let (store, tx) = (self.store.clone(), self.tx.clone());
        thread::spawn(move || {
            let mut stamp = Instant::now() - Duration::from_millis(50);
            let mut previous = None;
            let result = install(&store, &cancel, &mut |progress| {
                let (state, bytes) = match &progress {
                    service::Progress::Download { done, total } => ((Stage::Download, true), Some((*done, *total))),
                    service::Progress::Install(event) => ((Stage::Install(offline_tx::phase(event.phase)), event.cancellable), Some((event.bytes_read, event.total_bytes))),
                };
                if previous == Some(state) && bytes.is_some_and(|(done, total)| done != total) && stamp.elapsed() < Duration::from_millis(50) { return; }
                previous = Some(state);
                stamp = Instant::now();
                let _ = tx.send(Update::Online(Box::new(Message::Progress(progress))));
            });
            let _ = tx.send(Update::Online(Box::new(Message::Installed(tag, result))));
        });
    }

    pub fn online_action(&mut self, id: &str) -> Option<Effect> {
        if self.page != Page::Installs || self.modal.is_some() || !self.online.backend.supported() { return None; }
        match id {
            "HubOnlineQuery" if matches!(self.online.status, Status::Idle | Status::Releases) => self.lookup_online(Retry::Query),
            "HubOnlineConfirm" => self.install_online(),
            "HubOnlineCancel" => self.cancel_online(),
            "HubOnlineClose" if !self.online.busy() => { self.online.status = Status::Idle; self.online_focus("HubOnlineQuery"); }
            "HubOnlineBack" if matches!(self.online.status, Status::Review(_) | Status::Done(_) | Status::Failed(..)) => {
                self.online.status = if self.online.releases.is_empty() { Status::Idle } else { Status::Releases };
                self.online_focus(if self.online.active() { "HubOnlinePrerelease" } else { "HubOnlineQuery" });
            }
            "HubOnlineRetry" => if let Status::Failed(retry, ..) = &self.online.status { self.lookup_online(retry.clone()); },
            "HubOnlinePrerelease" if matches!(self.online.status, Status::Releases) => { self.online.show_prereleases = !self.online.show_prereleases; self.online.page = 0; }
            "HubOnlinePrevious" if matches!(self.online.status, Status::Releases) => { self.online.page = self.online.page.saturating_sub(1); self.keep_online_page_focus(); }
            "HubOnlineNext" if matches!(self.online.status, Status::Releases) && self.online.page + 1 < self.online.page_count() => {
                self.online.page += 1;
                self.keep_online_page_focus();
            }
            _ if matches!(self.online.status, Status::Releases) => {
                let tag = id.strip_prefix(RELEASE_PREFIX).filter(|tag| self.online.visible().any(|release| release.tag == *tag))?;
                self.lookup_online(Retry::Verify(tag.into()));
            }
            _ => {}
        }
        None
    }

    pub fn cancel_online(&mut self) {
        if let Status::Working(job) = &self.online.status && job.can_cancel() { job.cancel.store(true, Ordering::Release); }
    }

    pub fn online_escape(&mut self) -> bool {
        if self.page != Page::Installs || !self.focus.starts_with("HubOnline") { return false; }
        let action = match self.online.status {
            Status::Idle => return false,
            Status::Working(_) => "HubOnlineCancel",
            Status::Releases => "HubOnlineClose",
            _ => "HubOnlineBack",
        };
        self.online_action(action);
        true
    }

    fn online_focus(&mut self, id: &str) {
        if self.page == Page::Installs && self.modal.is_none() && self.focus.starts_with("HubOnline") { self.set_focus(id); }
    }

    fn keep_online_page_focus(&mut self) {
        if (self.focus == "HubOnlinePrevious" && self.online.page == 0) || (self.focus == "HubOnlineNext" && self.online.page + 1 >= self.online.page_count()) {
            self.online_focus("HubOnlinePrerelease");
        }
    }

    pub(super) fn accept_online(&mut self, message: Message) {
        match message {
            Message::Releases(result) => match result {
                Ok(releases) => {
                    self.online.releases = releases;
                    self.online.page = 0;
                    self.online.status = Status::Releases;
                    self.online_focus("HubOnlinePrerelease");
                }
                Err(error) => self.online_error(Retry::Query, Failure::new(error, None)),
            },
            Message::Review(tag, result) => match result {
                Ok(review) => { self.online.status = Status::Review(review); self.online_focus("HubOnlineBack"); }
                Err(error) => self.online_error(Retry::Verify(tag), Failure::new(error, None)),
            },
            Message::Progress(progress) => if let Status::Working(job) = &mut self.online.status {
                match progress {
                    service::Progress::Download { done, total } => job.bytes = Some((done, total)),
                    service::Progress::Install(event) => {
                        job.stage = Stage::Install(offline_tx::phase(event.phase));
                        job.cancellable = event.cancellable;
                        job.bytes = (event.phase == transaction::Phase::Extracting && event.total_bytes > 0).then_some((event.bytes_read, event.total_bytes));
                    }
                }
                if !job.can_cancel() && self.focus == "HubOnlineCancel" { self.online_focus("HubReverifyEnginesBtn"); }
            },
            Message::Installed(tag, result) => match result.map_err(|error| Failure::new(error, None)).and_then(offline_tx::report) {
                Ok(outcome) => {
                    if outcome.recovery().is_some() { self.online_recover(Ok(outcome)); }
                    else {
                        if matches!(outcome, Outcome::Installed { .. } | Outcome::AlreadyInstalled { .. }) { self.refresh_snapshot(); }
                        self.online.status = Status::Done(outcome);
                        self.online_focus("HubOnlineBack");
                    }
                }
                Err(failure) => self.online_error(Retry::Verify(tag), failure),
            },
        }
    }

    fn online_error(&mut self, retry: Retry, failure: Failure) {
        match failure.error.code.as_str() {
            "EngineInstallCancelled" => { self.online.status = Status::Done(Outcome::Cancelled); self.online_focus("HubOnlineBack"); }
            "EngineInstallRecoveryRequired" => self.online_recover(Err(failure)),
            _ => if let Status::Working(job) = &self.online.status {
                self.online.status = Status::Failed(retry, job.stage, failure);
                self.online_focus("HubOnlineRetry");
            },
        }
    }

    fn online_recover(&mut self, result: super::offline::Report) {
        self.online.status = Status::Idle;
        self.accept_offline(super::offline::Message::Done(result));
        self.online_focus("HubOfflineRecover");
    }
}
