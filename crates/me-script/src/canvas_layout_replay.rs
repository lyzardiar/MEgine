//! Opt-in Canvas layout replay receipts and continuation into the active script invocation.

use crate::CanvasLayoutRects;
use me_base::canvas_layout_probe::{Counts, Window};
use me_ecs::Entity;
use serde::Serialize;
use std::cell::{Cell, RefCell};

scoped_tls_hkt::scoped_thread_local!(static PROBE: for<'a> &'a (dyn Fn() -> bool + 'a));
scoped_tls_hkt::scoped_thread_local!(static RECEIPT: for<'a> &'a Receipt<'a>);

pub(crate) const PROBE_GLOBAL: &str = "__meCanvasLayoutReplayProbe";

struct Receipt<'a> {
    targets: &'a [(&'static str, Entity)],
    events: RefCell<Vec<Event>>,
    depth: Cell<usize>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    FlushBegin { depth: usize },
    FlushEnd { depth: usize, status: Option<&'static str>, rects: Vec<ObservedRect>, side_effects: Window },
    MeasurementProbe { depth: usize },
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ObservedRect {
    pub target: &'static str,
    pub local: Option<[f32; 4]>,
    pub parent: Option<[f32; 4]>,
}

/// Capture SDK flushes during one synchronous replay step. The labels belong to the fixture.
pub fn capture<T>(targets: &[(&'static str, Entity)], step: impl FnOnce() -> T) -> (T, Vec<Event>) {
    let receipt = Receipt { targets, events: RefCell::default(), depth: Cell::new(0) };
    let result = RECEIPT.set(&receipt, step);
    (result, receipt.events.into_inner())
}

pub(crate) fn record_flush(flush: impl FnOnce() -> Option<&'static str>, rect: impl Fn(Entity) -> Option<CanvasLayoutRects>) -> Option<&'static str> {
    if !RECEIPT.is_set() { return flush(); }
    RECEIPT.with(|receipt| {
        let depth = receipt.depth.get();
        receipt.depth.set(depth + 1);
        receipt.events.borrow_mut().push(Event::FlushBegin { depth });
        let before = Counts::snapshot();
        let status = flush();
        let side_effects = Window::since(before);
        let rects = receipt.targets.iter().map(|&(target, entity)| {
            let rect = rect(entity);
            ObservedRect { target, local: rect.map(|rect| rect.local), parent: rect.map(|rect| rect.parent) }
        }).collect();
        receipt.events.borrow_mut().push(Event::FlushEnd { depth, status, rects, side_effects });
        receipt.depth.set(depth);
        status
    })
}

pub(crate) fn with_probe<T, E>(call: impl FnOnce() -> Result<(), E>, flush: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let call = Cell::new(Some(call));
    let result = Cell::new(Ok(()));
    let probe = || {
        let Some(call) = call.take() else { return false; };
        if RECEIPT.is_set() {
            RECEIPT.with(|receipt| receipt.events.borrow_mut().push(Event::MeasurementProbe { depth: receipt.depth.get().saturating_sub(1) }));
        }
        result.set(call());
        true
    };
    let status = PROBE.set(&probe, flush);
    result.into_inner()?;
    status
}

/// Execute the armed continuation once, on the same thread as the outer flush.
pub fn run_probe() -> bool { PROBE.is_set() && PROBE.with(|probe| probe()) }

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{LoadedScriptModule, ScriptCanvasCoordinates, ScriptCanvasLayoutSource, ScriptComponents, ScriptError, ScriptHost,
        ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session, call_canvas_entity_click};
    use me_base::AssetGuid;
    use me_ecs::World;

    struct Source;

    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            let executable_js = r#"export default {
                onCanvasClick(ctx) {
                    globalThis.__meCanvasLayoutReplayProbe = () => {
                        delete globalThis.__meCanvasLayoutReplayProbe;
                        if (ctx.forceUpdateCanvases() !== 'reentrant') throw Error('nested status');
                        if (ctx.getCanvasLayoutRect(ctx.entity).parent[3] !== 20) throw Error('nested geometry');
                    };
                    if (ME.forceUpdateCanvases() !== 'fresh') throw Error('outer status');
                    if (ME.getCanvasLayoutRect(ctx.entity).parent[3] !== 60) throw Error('outer geometry');
                    if (ctx.forceUpdateCanvases() !== 'unchanged') throw Error('next status');
                },
            };"#.to_owned();
            Ok(LoadedScriptModule { module_specifier: path.into(), content_blake3: *blake3::hash(executable_js.as_bytes()).as_bytes(), executable_js, source_map_v3: None })
        }
    }

    #[test]
    fn canvas_layout_replay_records_nested_flush_in_solver() {
        let mut world = World::new();
        let entity = world.spawn(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "replay.js".into(), ..Default::default() }], 2)).id();
        let rect = |height| CanvasLayoutRects { local: [-19.0, -0.75 * height, 76.0, height], parent: [20.0, -height - 4.0, 76.0, height] };
        let geometry = move |height| ScriptCanvasCoordinates::with_layout(|_, _| None, move |target| (target == entity).then(|| rect(height)));
        world.insert_resource(ScriptCanvasLayoutSource::new(move |_, _, previous| {
            if previous.and_then(|geometry| geometry.rect(entity)) == Some(rect(60.0)) { return Ok(None); }
            assert!(run_probe(), "the solver must invoke the synchronous continuation");
            Ok(Some(geometry(60.0)))
        }));
        let mut options = ScriptSessionOptions::editor(".", None);
        options.loader = Some(std::sync::Arc::new(Source));
        begin_play_session(&mut world, options).unwrap();
        world.insert_resource(geometry(20.0));

        let (_, events) = capture(&[("T", entity)], || call_canvas_entity_click(&mut world, entity, 50));
        assert!(world.non_send_mut::<ScriptHost>().drain_logs().is_empty());
        let observed = |height| vec![ObservedRect { target: "T", local: Some(rect(height).local), parent: Some(rect(height).parent) }];
        let side_effects = Window::since(Counts::snapshot());
        assert_eq!(events, [
            Event::FlushBegin { depth: 0 },
            Event::MeasurementProbe { depth: 0 },
            Event::FlushBegin { depth: 1 },
            Event::FlushEnd { depth: 1, status: Some("reentrant"), rects: observed(20.0), side_effects },
            Event::FlushEnd { depth: 0, status: Some("fresh"), rects: observed(60.0), side_effects },
            Event::FlushBegin { depth: 0 },
            Event::FlushEnd { depth: 0, status: Some("unchanged"), rects: observed(60.0), side_effects },
        ]);
        assert_eq!(world.resource::<ScriptCanvasCoordinates>().rect(entity), Some(rect(20.0)));
        for event in events { println!("{event:?}"); }
    }
}
