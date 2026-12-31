mod source;
pub use source::{ScriptAssetReadError, ScriptAssetSources};

use crate::lifecycle::SlotKey;
use me_asset::project_data::MAX_PATH_BYTES;
pub(crate) use source::AssetReadKind;
use std::{cell::RefCell, collections::BTreeMap, rc::{Rc, Weak}};

const MAX_PENDING: usize = 64;
const MAX_PENDING_PER_SLOT: usize = 8;
pub(crate) const COMPLETIONS_PER_UPDATE: usize = 4;

#[derive(Default)]
pub(crate) struct CompletionPlan {
    slots: [Option<SlotKey>; COMPLETIONS_PER_UPDATE],
    remaining: usize,
}

impl CompletionPlan {
    pub(crate) fn new(order: &[SlotKey], cursor: Option<SlotKey>, mut ready: impl FnMut(SlotKey, usize) -> bool) -> Self {
        let start = cursor.and_then(|cursor| order.iter().position(|&key| key == cursor)).map_or(0, |index| index + 1);
        let mut plan = Self::default();
        for &key in order[start..].iter().chain(&order[..start]) {
            if ready(key, 0) {
                plan.push(key);
                if plan.remaining == COMPLETIONS_PER_UPDATE { return plan; }
            }
        }
        let first_round = plan.remaining;
        loop {
            let previous = plan.remaining;
            for index in 0..first_round {
                let key = plan.slots[index].unwrap();
                let reserved = plan.slots[..plan.remaining].iter().filter(|&&slot| slot == Some(key)).count();
                if ready(key, reserved) {
                    plan.push(key);
                    if plan.remaining == COMPLETIONS_PER_UPDATE { return plan; }
                }
            }
            if plan.remaining == previous { return plan; }
        }
    }

    fn push(&mut self, key: SlotKey) {
        self.slots[self.remaining] = Some(key);
        self.remaining += 1;
    }

    pub(crate) fn last(&self) -> Option<SlotKey> { self.slots.iter().rev().find_map(|slot| *slot) }
    pub(crate) fn remaining(&self) -> usize { self.remaining }

    pub(crate) fn release(&mut self, key: SlotKey) {
        for slot in &mut self.slots {
            if *slot == Some(key) {
                *slot = None;
                self.remaining -= 1;
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) type Callback = rquickjs::Persistent<rquickjs::Function<'static>>;
#[cfg(target_arch = "wasm32")]
pub(crate) type Callback = js_sys::Function;
type ReadResult = Result<String, ScriptAssetReadError>;

pub(crate) struct Completion {
    pub(crate) callback: Callback,
    result: ReadResult,
}

impl Completion {
    pub(crate) fn arguments(&self) -> (&str, String, &str) {
        match &self.result {
            Ok(text) => ("", String::new(), text),
            Err(error) => (error.code(), error.to_string(), ""),
        }
    }
}


struct Read {
    sources: Option<ScriptAssetSources>,
    reference: String,
    kind: AssetReadKind,
}

impl Read {
    fn read(self) -> ReadResult {
        self.sources.ok_or(ScriptAssetReadError::Unavailable)?.read(&self.reference, self.kind)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod background {
    use super::{Read, ReadResult, ScriptAssetReadError};
    use std::sync::{Arc, OnceLock, atomic::{AtomicBool, Ordering}, mpsc};
    use mpsc::{Receiver, SyncSender, TryRecvError};

    struct Job(Read, SyncSender<ReadResult>, Arc<AtomicBool>);

    pub(super) struct Ticket {
        result: Receiver<ReadResult>,
        canceled: Arc<AtomicBool>,
        ready: Option<ReadResult>,
    }

    impl Ticket {
        pub(super) fn start(read: Read) -> Option<Self> {
            static WORKER: OnceLock<Option<SyncSender<Job>>> = OnceLock::new();
            let worker = WORKER.get_or_init(|| {
                let (input, jobs) = mpsc::sync_channel::<Job>(super::MAX_PENDING);
                std::thread::Builder::new().name("me-script-assets".into()).spawn(move || {
                    for Job(read, output, canceled) in jobs {
                        if !canceled.load(Ordering::Relaxed) { let _ = output.try_send(read.read()); }
                    }
                }).ok()?;
                Some(input)
            }).as_ref()?;
            let (output, result) = mpsc::sync_channel(1);
            let canceled = Arc::new(AtomicBool::new(false));
            worker.try_send(Job(read, output, canceled.clone())).ok()?;
            Some(Self { result, canceled, ready: None })
        }

        fn receive(&self) -> Option<ReadResult> {
            match self.result.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err(ScriptAssetReadError::Unavailable)),
                Err(TryRecvError::Empty) => None,
            }
        }

        pub(super) fn is_ready(&mut self) -> bool {
            if self.ready.is_none() { self.ready = self.receive(); }
            self.ready.is_some()
        }

        pub(super) fn poll(&mut self) -> Option<ReadResult> { self.ready.take().or_else(|| self.receive()) }
    }

    impl Drop for Ticket {
        fn drop(&mut self) { self.canceled.store(true, Ordering::Relaxed); }
    }
}

enum Work {
    #[cfg(not(target_arch = "wasm32"))]
    Background(background::Ticket),
    #[cfg(not(target_arch = "wasm32"))]
    Unavailable,
    #[cfg(target_arch = "wasm32")]
    Memory(Option<Read>),
}

impl Work {
    fn new(read: Read) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        return background::Ticket::start(read).map_or(Self::Unavailable, Self::Background);
        #[cfg(target_arch = "wasm32")]
        Self::Memory(Some(read))
    }

    fn poll(&mut self) -> Option<ReadResult> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Background(ticket) => ticket.poll(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Unavailable => Some(Err(ScriptAssetReadError::Unavailable)),
            #[cfg(target_arch = "wasm32")]
            Self::Memory(read) => read.take().map(Read::read),
        }
    }

    fn is_ready(&mut self) -> bool {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Background(ticket) => ticket.is_ready(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Unavailable => true,
            #[cfg(target_arch = "wasm32")]
            Self::Memory(read) => read.is_some(),
        }
    }
}

struct Pending {
    key: SlotKey,
    callback: Callback,
    work: Work,
    created: u64,
}

#[derive(Default)]
pub(crate) struct Queue {
    next_id: u32,
    pending: BTreeMap<u32, Pending>,
    reservations: BTreeMap<u32, SlotKey>,
}

impl Queue {
    pub(crate) fn has_pending(&self) -> bool { !self.pending.is_empty() }

    pub(crate) fn revoke(&mut self, key: SlotKey) {
        self.pending.retain(|_, request| request.key != key);
        self.reservations.retain(|_, reserved| *reserved != key);
    }

    pub(crate) fn has_ready(&mut self, key: SlotKey, update: u64, reserved: usize) -> bool {
        self.pending.values_mut().filter(|request| request.key == key && request.created < update)
            .filter_map(|request| request.work.is_ready().then_some(())).nth(reserved).is_some()
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn fail_pending_for_test(&mut self, key: SlotKey) {
        for request in self.pending.values_mut().filter(|request| request.key == key) { request.work = Work::Unavailable; }
    }

    pub(crate) fn take_ready(&mut self, key: SlotKey, update: u64) -> Option<Completion> {
        let (id, result) = self.pending.iter_mut().filter(|(_, request)| request.key == key && request.created < update)
            .find_map(|(&id, request)| request.work.poll().map(|result| (id, result)))?;
        let callback = self.pending.remove(&id)?.callback;
        Some(Completion { callback, result })
    }
}

enum Staged {
    Read(u32, Read, Callback),
    Cancel(u32),
}

struct Scope {
    queue: Weak<RefCell<Queue>>,
    key: SlotKey,
    sources: Option<ScriptAssetSources>,
    update: u64,
}

#[derive(Default)]
pub(crate) struct Transaction {
    scope: Option<Scope>,
    ops: Vec<Staged>,
}

impl Transaction {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn is_empty(&self) -> bool { self.ops.is_empty() }

    pub(crate) fn set_scope(&mut self, queue: &Rc<RefCell<Queue>>, key: SlotKey, sources: Option<ScriptAssetSources>, update: u64) {
        self.scope = Some(Scope { queue: Rc::downgrade(queue), key, sources, update });
    }

    fn read(&mut self, reference: String, kind: AssetReadKind, callback: Callback) -> Result<u32, &'static str> {
        if reference.len() > MAX_PATH_BYTES { return Err("script asset reference exceeds 1024 bytes"); }
        let scope = self.scope.as_ref().ok_or("script asset reads require an active slot callback")?;
        let queue = scope.queue.upgrade().ok_or("script asset source is unavailable")?;
        let mut queue = queue.borrow_mut();
        let slot_pending = queue.pending.values().filter(|request| request.key == scope.key).count();
        let slot_reserved = queue.reservations.values().filter(|&&key| key == scope.key).count();
        if queue.pending.len() + queue.reservations.len() >= MAX_PENDING || slot_pending + slot_reserved >= MAX_PENDING_PER_SLOT {
            return Err("too many pending script asset reads");
        }
        let id = queue.next_id.checked_add(1).ok_or("script asset request ID exhausted")?;
        queue.next_id = id;
        queue.reservations.insert(id, scope.key);
        self.ops.push(Staged::Read(id, Read { sources: scope.sources.clone(), reference, kind }, callback));
        Ok(id)
    }

    fn cancel(&mut self, id: u32, candidate: bool) -> bool {
        let Some(scope) = &self.scope else { return false; };
        let Some(queue) = scope.queue.upgrade() else { return false; };
        if let Some(index) = self.ops.iter().position(|op| matches!(op, Staged::Read(pending, ..) if *pending == id)) {
            self.ops.remove(index);
            queue.borrow_mut().reservations.remove(&id);
            return true;
        }
        // An earlier initialization hook in this private candidate VM may still own the read.
        // Removing only its reservation prevents publication from starting any I/O.
        if candidate && queue.borrow().reservations.get(&id) == Some(&scope.key) {
            queue.borrow_mut().reservations.remove(&id);
            return true;
        }
        if self.ops.iter().any(|op| matches!(op, Staged::Cancel(pending) if *pending == id)) { return false; }
        if !queue.borrow().pending.get(&id).is_some_and(|request| request.key == scope.key) { return false; }
        self.ops.push(Staged::Cancel(id));
        true
    }

    pub(crate) fn commit(mut self) {
        let Some(scope) = self.scope.take() else { return; };
        if self.ops.is_empty() { return; }
        let Some(queue) = scope.queue.upgrade() else { return; };
        let mut queue = queue.borrow_mut();
        for operation in std::mem::take(&mut self.ops) {
            match operation {
                Staged::Read(id, read, callback) => {
                    if queue.reservations.remove(&id).is_some() {
                        queue.pending.insert(id, Pending { key: scope.key, callback, work: Work::new(read), created: scope.update });
                    }
                }
                Staged::Cancel(id) => { queue.pending.remove(&id); }
            }
        }
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        if self.ops.is_empty() { return; }
        let Some(queue) = self.scope.as_ref().and_then(|scope| scope.queue.upgrade()) else { return; };
        let mut queue = queue.borrow_mut();
        for operation in &self.ops {
            if let Staged::Read(id, ..) = operation { queue.reservations.remove(id); }
        }
    }
}

pub(crate) fn handles(op: &str) -> bool { matches!(op, "asset.readJson" | "asset.readText" | "asset.cancel") }

fn kind(op: &str) -> AssetReadKind {
    if op == "asset.readJson" { AssetReadKind::Json } else { AssetReadKind::Text }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native<'js>(ctx: &rquickjs::Ctx<'js>, invocation: Option<&mut crate::host_api::Invocation>, op: &str, a: rquickjs::Value<'js>, b: rquickjs::Value<'js>) -> rquickjs::Result<rquickjs::Value<'js>> {
    use rquickjs::{Exception, FromJs, IntoJs, Persistent};
    if op == "asset.cancel" {
        let id = u32::from_js(ctx, a)?;
        return invocation.is_some_and(|invocation| invocation.assets.cancel(id, invocation.is_reload_candidate())).into_js(ctx);
    }
    let invocation = invocation.ok_or_else(|| Exception::throw_type(ctx, "script asset reads require an active slot callback"))?;
    let reference = String::from_js(ctx, a)?;
    let callback = b.into_function().ok_or_else(|| Exception::throw_type(ctx, "expected a script asset callback"))?;
    let id = invocation.assets.read(reference, kind(op), Persistent::save(ctx, callback))
        .map_err(|message| Exception::throw_type(ctx, message))?;
    id.into_js(ctx)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn web(invocation: Option<&mut crate::host_api::Invocation>, op: &str, a: wasm_bindgen::JsValue, b: wasm_bindgen::JsValue) -> crate::web_value::JsResult<wasm_bindgen::JsValue> {
    use crate::web_value::type_error;
    use wasm_bindgen::JsCast;
    if op == "asset.cancel" {
        let id = a.as_f64().filter(|id| id.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(id)).map(|id| id as u32).ok_or_else(|| type_error("expected a script asset request ID"))?;
        return Ok(invocation.is_some_and(|invocation| invocation.assets.cancel(id, false)).into());
    }
    let invocation = invocation.ok_or_else(|| type_error("script asset reads require an active slot callback"))?;
    let reference = a.as_string().ok_or_else(|| type_error("expected a script asset GUID or path"))?;
    let callback = b.dyn_into::<Callback>().map_err(|_| type_error("expected a script asset callback"))?;
    invocation.assets.read(reference, kind(op), callback).map(Into::into).map_err(type_error)
}
