//! Asynchronous asset preloading and scene loading backed by `me-jobs`.

pub(crate) mod bridge;
mod preload;
mod scene_queue;

pub use scene_queue::{AsyncSceneLoadQueue, AsyncSceneProgressEvent, AsyncSceneRequest};

use crate::lifecycle::SlotKey;
use std::collections::BTreeMap;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) type Callback = rquickjs::Persistent<rquickjs::Function<'static>>;
#[cfg(target_arch = "wasm32")]
pub(crate) type Callback = js_sys::Function;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PreloadItemResult {
    pub(crate) reference: String,
    pub(crate) ok: bool,
    pub(crate) path: Option<String>,
    pub(crate) bytes: usize,
    pub(crate) from_cache: bool,
    pub(crate) error_code: Option<&'static str>,
    pub(crate) error_message: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) enum LoadEventKind {
    Progress {
        progress: f32,
        phase: &'static str,
        completed: usize,
        total: usize,
        failed: usize,
        current: Option<String>,
    },
    PreloadDone {
        items: Vec<PreloadItemResult>,
        failed: usize,
        total: usize,
    },
    SceneDone {
        scene: crate::ActiveRuntimeScene,
    },
    Failed {
        code: String,
        message: String,
        items: Option<Vec<PreloadItemResult>>,
        failed: usize,
        total: usize,
    },
    Canceled,
}

pub(crate) struct Delivery {
    pub(crate) owner: Option<SlotKey>,
    pub(crate) callback: Callback,
    pub(crate) event: LoadEventKind,
}

struct SceneListener {
    owner: Option<SlotKey>,
    callback: Callback,
    canceled: bool,
}

#[derive(Default)]
pub(crate) struct Queue {
    next_id: u64,
    preloads: BTreeMap<u64, preload::PreloadJob>,
    scenes: BTreeMap<u64, SceneListener>,
    cache: preload::PreloadCache,
    pending_canceled_scenes: Vec<(Option<SlotKey>, Callback)>,
}

impl Queue {
    pub(crate) fn has_pending(&self) -> bool {
        !self.preloads.is_empty() || !self.scenes.is_empty() || !self.pending_canceled_scenes.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.preloads.clear();
        self.scenes.clear();
        self.pending_canceled_scenes.clear();
        self.cache.clear();
    }

    pub(crate) fn revoke_slot(&mut self, key: SlotKey) {
        self.preloads.retain(|_, job| job.owner != Some(key));
        self.scenes.retain(|_, listener| listener.owner != Some(key));
        self.pending_canceled_scenes.retain(|(owner, _)| *owner != Some(key));
    }

    pub(crate) fn start_preload(
        &mut self,
        owner: Option<SlotKey>,
        references: Vec<String>,
        sources: Option<crate::ScriptAssetSources>,
        project_root: Option<std::path::PathBuf>,
        callback: Callback,
    ) -> Result<u64, &'static str> {
        if references.len() > preload::MAX_PRELOAD_ITEMS {
            return Err("Too many assets in preload batch (max 64)");
        }
        if self.preloads.len() >= preload::MAX_ACTIVE_PRELOADS {
            return Err("Too many active preload requests");
        }
        let id = self.next_id.checked_add(1).ok_or("Async load request ID exhausted")?;
        self.next_id = id;
        let job = preload::PreloadJob::start(owner, references, sources, project_root, &self.cache, callback);
        self.preloads.insert(id, job);
        Ok(id)
    }

    pub(crate) fn register_scene(&mut self, scene_id: u64, owner: Option<SlotKey>, callback: Callback) {
        self.scenes.insert(scene_id, SceneListener { owner, callback, canceled: false });
    }

    pub(crate) fn has_scene(&self, id: u64) -> bool {
        self.scenes.contains_key(&id)
    }

    pub(crate) fn cancel_preload(&mut self, id: u64) -> bool {
        self.preloads.get_mut(&id).is_some_and(preload::PreloadJob::request_cancel)
    }

    pub(crate) fn cancel_scene(&mut self, id: u64) -> bool {
        let Some(listener) = self.scenes.get_mut(&id) else {
            return false;
        };
        if listener.canceled {
            return false;
        }
        listener.canceled = true;
        if let Some(listener) = self.scenes.remove(&id) {
            self.pending_canceled_scenes.push((listener.owner, listener.callback));
        }
        true
    }

    pub(crate) fn drain_deliveries(&mut self, scene_queue: Option<&mut AsyncSceneLoadQueue>) -> Vec<Delivery> {
        let mut out = Vec::new();
        for (owner, callback) in std::mem::take(&mut self.pending_canceled_scenes) {
            out.push(Delivery { owner, callback, event: LoadEventKind::Canceled });
        }

        let preload_ids: Vec<u64> = self.preloads.keys().copied().collect();
        for id in preload_ids {
            let mut remove = false;
            if let Some(job) = self.preloads.get_mut(&id) {
                let (events, finished) = job.poll(&mut self.cache);
                for event in events {
                    out.push(Delivery {
                        owner: job.owner,
                        callback: job.callback.clone(),
                        event,
                    });
                }
                remove = finished;
            }
            if remove {
                self.preloads.remove(&id);
            }
        }

        if let Some(queue) = scene_queue {
            for event in queue.drain_events() {
                let Some(listener) = self.scenes.get(&event.id) else { continue; };
                let kind = if let Some((code, message)) = event.error {
                    LoadEventKind::Failed { code, message, items: None, failed: 1, total: 1 }
                } else if event.canceled {
                    LoadEventKind::Canceled
                } else if event.done {
                    match event.scene {
                        Some(scene) => LoadEventKind::SceneDone { scene },
                        None => LoadEventKind::Failed {
                            code: "SceneLoadFailed".into(),
                            message: "Scene load completed without active scene metadata".into(),
                            items: None,
                            failed: 1,
                            total: 1,
                        },
                    }
                } else {
                    LoadEventKind::Progress {
                        progress: event.progress.clamp(0.0, 1.0),
                        phase: event.phase,
                        completed: (event.progress.clamp(0.0, 1.0) * 100.0).round() as usize,
                        total: 100,
                        failed: 0,
                        current: None,
                    }
                };
                out.push(Delivery {
                    owner: listener.owner,
                    callback: listener.callback.clone(),
                    event: kind,
                });
                if event.done {
                    self.scenes.remove(&event.id);
                }
            }
        }
        out
    }

    #[allow(dead_code)]
    pub(crate) fn cached_bytes(&self) -> usize {
        self.cache.total_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_queue_tracks_cancel_activate_and_events() {
        let mut queue = AsyncSceneLoadQueue::default();
        let id = queue.enqueue(crate::SceneSwitchTarget::PathOrName("Sanctum".into()), false, false).unwrap();
        let req = queue.take_next().unwrap();
        assert_eq!(req.id, id);
        assert!(!req.activate_on_ready);
        assert!(!queue.is_activated(id));
        assert!(queue.activate(id));
        assert!(queue.is_activated(id));
        queue.push_progress(id, 0.5, "decoded");
        queue.push_progress(id, 0.85, "preflight");
        let events = queue.drain_events();
        assert_eq!(events.len(), 2);
        assert!((events[0].progress - 0.5).abs() < 1e-6);
        assert!((events[1].progress - 0.85).abs() < 1e-6);
        assert!(queue.cancel(id));
        assert!(queue.is_canceled(id));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn preload_cache_respects_budget_and_evicts_oldest() {
        let mut cache = preload::PreloadCache::with_limit(10);
        cache.insert("a".into(), vec![1; 6]);
        cache.insert("b".into(), vec![2; 6]);
        assert_eq!(cache.get("a"), None);
        assert_eq!(cache.get("b").map(|b| b.len()), Some(6));
        assert_eq!(cache.total_bytes(), 6);
    }
}
