//! The Editor owns the observation worker and gates. The script fixed system owns publication.

use crate::{script_debug_ui::DebugAction, state::EditorState};
use me_app::App;
use me_script::{ScriptReloadGate, ScriptReloadPendingReason, ScriptReloadSessionId, ScriptReloadState, ScriptReloadWatch,
    poll_script_reload, script_reload_completion, script_reload_status, script_reload_watch, watcher::ScriptRevisionWatcher};
use parking_lot::{Condvar, Mutex};
use std::{sync::Arc, thread, time::Duration};

const POLL_INTERVAL: Duration = Duration::from_millis(250);

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct ScriptReloadEditorState {
    worker: Option<Worker>,
    stale: bool,
    failed_worker: Option<ScriptReloadSessionId>,
    console_completion: Option<(ScriptReloadSessionId, u64)>,
    console_checkpoint: Option<u64>,
}

impl ScriptReloadEditorState {
    pub(crate) fn has_queued_observation(&self) -> bool {
        self.worker.as_ref().is_some_and(|worker| worker.watch.has_queued_observation())
    }

    pub(crate) fn pause_watch(&self) -> Option<Arc<ScriptReloadWatch>> {
        self.worker.as_ref().map(|worker| worker.watch.clone())
    }

    pub(crate) fn stop(&mut self) { *self = Self::default(); }

    fn sync(&mut self, watch: ScriptReloadWatch) -> std::io::Result<()> {
        if let Some(worker) = &mut self.worker && worker.watch.session == watch.session {
            if !same_topology(&worker.watch, &watch) { worker.replace(watch); }
            return Ok(());
        }
        self.worker = None;
        self.stale = false;
        if self.failed_worker == Some(watch.session) || watch.entries.is_empty() { return Ok(()); }
        let session = watch.session;
        match Worker::start(watch) {
            Ok(worker) => { self.worker = Some(worker); self.failed_worker = None; Ok(()) }
            Err(error) => { self.failed_worker = Some(session); Err(error) }
        }
    }
}

#[derive(Clone, Copy)]
enum Request { Recheck, Reconcile, Retry }

struct Worker {
    watch: Arc<ScriptReloadWatch>,
    mailbox: Arc<Mailbox>,
}

struct Mailbox {
    state: Mutex<Requests>,
    wake: Condvar,
}

struct Requests {
    watch: Arc<ScriptReloadWatch>,
    pending: bool,
    reconcile: bool,
    retry: bool,
    closed: bool,
}

impl Worker {
    fn start(watch: ScriptReloadWatch) -> std::io::Result<Self> {
        let watch = Arc::new(watch);
        let mailbox = Arc::new(Mailbox {
            state: Mutex::new(Requests { watch: watch.clone(), pending: true, reconcile: false, retry: false, closed: false }),
            wake: Condvar::new(),
        });
        let inbox = mailbox.clone();
        let root = watch.project_root.clone();
        thread::Builder::new().name("script-reload-observer".into()).spawn(move || observe(inbox, root))?;
        Ok(Self { watch, mailbox })
    }

    fn replace(&mut self, watch: ScriptReloadWatch) {
        self.watch = Arc::new(watch);
        let mut state = self.mailbox.state.lock();
        state.watch = self.watch.clone();
        state.pending = true;
        state.reconcile = true;
        self.mailbox.wake.notify_one();
    }

    fn request(&self, request: Request) {
        let mut state = self.mailbox.state.lock();
        state.pending = true;
        state.reconcile |= matches!(request, Request::Reconcile);
        state.retry |= matches!(request, Request::Retry);
        self.mailbox.wake.notify_one();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.mailbox.state.lock().closed = true;
        self.mailbox.wake.notify_one();
    }
}

fn same_topology(a: &ScriptReloadWatch, b: &ScriptReloadWatch) -> bool {
    a.project_root == b.project_root && a.entries == b.entries && a.global_entry == b.global_entry && a.active_graph == b.active_graph
}

fn observe(mailbox: Arc<Mailbox>, root: std::path::PathBuf) {
    let mut watcher = ScriptRevisionWatcher::new(root);
    let mut last_error = None;
    loop {
        let (watch, reconcile, retry) = {
            let mut state = mailbox.state.lock();
            if !state.pending && !state.closed { mailbox.wake.wait_for(&mut state, POLL_INTERVAL); }
            if state.closed { return; }
            state.pending = false;
            (state.watch.clone(), std::mem::take(&mut state.reconcile), std::mem::take(&mut state.retry))
        };
        let Some(ticket) = watch.next_observation() else { return };
        if reconcile { watcher.invalidate(); }
        let observed = watcher.poll(&ticket.entries, ticket.global_entry.as_deref(), &ticket.active_graph, retry);

        let mut state = mailbox.state.lock();
        if state.closed { return; }
        if !Arc::ptr_eq(&state.watch, &watch) {
            // The next pass captures the new topology and keeps any requested explicit retry.
            state.retry |= retry;
            continue;
        }
        let revision = match observed {
            Ok(Some(snapshot)) => { last_error = None; Ok(snapshot) }
            Ok(None) => continue,
            Err(error) => {
                let message = error.to_string();
                if !retry && !reconcile && last_error.as_ref() == Some(&message) { continue; }
                // Recovery might return to the last good bytes. Force the next capture to
                // report them so the source rejection can clear without a content change.
                watcher.invalidate();
                last_error = Some(message);
                Err(error)
            }
        };
        if retry { ticket.retry(revision); } else { ticket.observe(revision); }
    }
}

pub(crate) fn poll(state: &mut EditorState, app: &mut App) {
    let gate = if state.code.debugger.paused.is_some() || state.code.debugger.action == Some(DebugAction::Stop) {
        ScriptReloadGate::DebuggerPaused
    } else if state.tools.frame_dbg.frozen(state.tools.frame_dbg.target.id()) {
        ScriptReloadGate::FrameDebuggerFrozen
    } else if state.is_paused {
        ScriptReloadGate::EditorPaused
    } else {
        ScriptReloadGate::Running
    };
    poll_with_gate(state, app, gate);
}

pub(crate) fn before_manual_step(state: &mut EditorState, app: &mut App) {
    poll_with_gate(state, app, ScriptReloadGate::ManualStep);
}

fn poll_with_gate(state: &mut EditorState, app: &mut App, gate: ScriptReloadGate) {
    let Some(watch) = state.is_playing.then(|| script_reload_watch(&app.world)).flatten() else {
        state.code.hot_reload.stop();
        return;
    };
    watch.set_gate(gate);
    // Keep the checkpoint for an outcome which has not reached the Console yet.
    if script_reload_completion(&app.world) == state.code.hot_reload.console_completion {
        state.code.hot_reload.console_checkpoint = Some(state.console_checkpoint());
    }
    if let Err(error) = state.code.hot_reload.sync(watch) {
        state.log("ERR", format!("Cannot start script reload observer: {error}"));
    }
    poll_script_reload(&mut app.world);
    let stale = script_reload_status(&app.world).iter().any(|receipt|
        matches!(receipt.state, ScriptReloadState::Pending(ScriptReloadPendingReason::SourceChanged | ScriptReloadPendingReason::SlotsChanged)));
    if stale && !state.code.hot_reload.stale && let Some(worker) = &state.code.hot_reload.worker { worker.request(Request::Reconcile); }
    state.code.hot_reload.stale = stale;
}

pub(crate) fn before_console_diagnostics(state: &mut EditorState, app: &App) {
    let Some(completion) = script_reload_completion(&app.world) else { return; };
    if state.code.hot_reload.console_completion.replace(completion) == Some(completion) { return; }
    if state.console_auto_clear.reload && let Some(checkpoint) = state.code.hot_reload.console_checkpoint {
        state.clear_console_before(checkpoint);
    }
}

pub(crate) fn focus_changed(state: &mut EditorState) {
    if let Some(worker) = &state.code.hot_reload.worker { worker.request(Request::Recheck); }
}

pub(crate) fn retry(state: &mut EditorState, app: &mut App) {
    state.code.hot_reload.failed_worker = None;
    poll(state, app);
    if let Some(worker) = &state.code.hot_reload.worker { worker.request(Request::Retry); }
}
