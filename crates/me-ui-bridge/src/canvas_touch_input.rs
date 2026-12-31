//! Touch identities and edges shared by the Canvas hosts and headless replay.

use crate::{CanvasPointerSample, PointerAction};
use bevy_ecs::prelude::{Resource, World};
use me_platform::MouseButton::Left;
use me_script::{ScriptTouch, ScriptTouchInput, ScriptTouchPhase};
mod gestures;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_SCRIPT_POINTER_ID: u64 = (1 << 53) - 1;
static NEXT_TOUCH_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_TOUCH_SEQUENCE: AtomicU64 = AtomicU64::new(1);

fn next_sequence() -> u64 { NEXT_TOUCH_SEQUENCE.fetch_add(1, Ordering::Relaxed) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CanvasTouchKey<D> {
    pub window: u64,
    pub device: D,
    pub raw_id: i128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasTouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasTouchEvent {
    pub window: u64,
    pub device_id: u64,
    pub raw_id: i128,
    pub generation: u64,
    pub sequence: u64,
    pub phase: CanvasTouchPhase,
    pub view_id: Option<u64>,
    pub sample: CanvasPointerSample,
}

impl CanvasTouchEvent {
    fn cancelled(self, time: u64) -> Self {
        let sample = CanvasPointerSample { action: PointerAction::Cancel, time, ..self.sample };
        Self { phase: CanvasTouchPhase::Cancel, sequence: next_sequence(), sample, ..self }
    }
}

struct Contact {
    down_sequence: u64,
    latest: CanvasTouchEvent,
}

/// One adapter owns each physical touch stream. Resolve raw IDs at ingestion, before queueing the returned edge.
pub struct CanvasTouchInput<D> {
    contacts: HashMap<CanvasTouchKey<D>, Contact>,
    devices: HashMap<D, u64>,
}

impl<D> Default for CanvasTouchInput<D> {
    fn default() -> Self { Self { contacts: HashMap::new(), devices: HashMap::new() } }
}

impl<D: Copy + Eq + Hash> CanvasTouchInput<D> {
    pub fn active_count(&self) -> usize { self.contacts.len() }
    pub fn contains(&self, key: &CanvasTouchKey<D>) -> bool { self.contacts.contains_key(key) }

    /// `down_view` records the view that admits the contact, including blank space within its slot.
    /// A missing view keeps the physical contact on the original host path for its lifetime.
    pub fn ingest(&mut self, key: CanvasTouchKey<D>, phase: CanvasTouchPhase, position: Option<[f32; 2]>, time: u64, down_view: Option<u64>) -> Option<CanvasTouchEvent> {
        self.ingest_edge(key, None, phase, position, time, down_view)
    }

    /// Replay can supply the generation from the original event, including stale generations.
    pub fn ingest_tagged(&mut self, key: CanvasTouchKey<D>, generation: u64, phase: CanvasTouchPhase, position: Option<[f32; 2]>, time: u64, down_view: Option<u64>) -> Option<CanvasTouchEvent> {
        self.ingest_edge(key, Some(generation), phase, position, time, down_view)
    }

    fn ingest_edge(&mut self, key: CanvasTouchKey<D>, generation: Option<u64>, phase: CanvasTouchPhase, position: Option<[f32; 2]>, time: u64, down_view: Option<u64>) -> Option<CanvasTouchEvent> {
        let position = position.filter(|point| point.iter().all(|coordinate| coordinate.is_finite()));
        let action = match phase {
            CanvasTouchPhase::Down => PointerAction::Press(Left),
            CanvasTouchPhase::Move => { position?; PointerAction::Move }
            CanvasTouchPhase::Up => PointerAction::Release(Left),
            CanvasTouchPhase::Cancel => PointerAction::Cancel,
        };
        let (pointer_id, generation, device_id, view_id, down_sequence) = if phase == CanvasTouchPhase::Down {
            if self.contacts.contains_key(&key) { return None; }
            let pointer_id = NEXT_TOUCH_ID.try_update(Ordering::Relaxed, Ordering::Relaxed, |id| (id <= MAX_SCRIPT_POINTER_ID).then(|| id + 1)).ok().or_else(|| {
                tracing::error!("Canvas touch pointer IDs exhausted");
                None
            })?;
            let next_device_id = self.devices.len() as u64 + 1;
            let device_id = *self.devices.entry(key.device).or_insert(next_device_id);
            (pointer_id, generation.unwrap_or(pointer_id), device_id, position.and(down_view), None)
        } else {
            let contact = self.contacts.get(&key)?;
            let latest = contact.latest;
            if generation.is_some_and(|tag| tag != latest.generation) { return None; }
            (latest.sample.pointer_id, latest.generation, latest.device_id, latest.view_id, Some(contact.down_sequence))
        };
        let sequence = next_sequence();
        let sample = CanvasPointerSample { pointer_id, action, position, time };
        let event = CanvasTouchEvent { window: key.window, device_id, raw_id: key.raw_id, generation, sequence, phase, view_id, sample };
        match phase {
            CanvasTouchPhase::Down | CanvasTouchPhase::Move => { self.contacts.insert(key, Contact { down_sequence: down_sequence.unwrap_or(sequence), latest: event }); }
            CanvasTouchPhase::Up | CanvasTouchPhase::Cancel => { self.contacts.remove(&key); }
        }
        Some(event)
    }

    /// Drop physical contacts at a host boundary and return their cancel edges in Down order.
    pub fn cancel_window(&mut self, window: u64, time: u64) -> Vec<CanvasTouchEvent> {
        let mut active: Vec<_> = self.contacts.iter().filter(|(key, _)| key.window == window).map(|(&key, contact)| (contact.down_sequence, key)).collect();
        me_base::sort::sort_unstable_by_key(&mut active, |&(sequence, _)| sequence);
        active.into_iter().filter_map(|(_, key)| {
            let position = self.contacts.get(&key)?.latest.sample.position;
            self.ingest(key, CanvasTouchPhase::Cancel, position, time, None)
        }).collect()
    }
}

/// Frame edges and held contacts assigned to game input by the Down edge.
#[derive(Default, Resource)]
pub struct CanvasGameTouches {
    active: HashMap<u64, Contact>,
    edges: Vec<CanvasTouchEvent>,
    gestures: gestures::Gestures,
    script_cursor: (usize, usize),
}

impl CanvasGameTouches {
    pub fn edges(&self) -> &[CanvasTouchEvent] { &self.edges }
    pub fn held(&self) -> impl Iterator<Item = &CanvasTouchEvent> { self.active.values().map(|contact| &contact.latest) }

    pub(crate) fn script_snapshot(&self) -> ScriptTouchInput {
        let mut touches: Vec<_> = self.held().filter_map(script_touch).collect();
        touches.sort_unstable_by_key(|touch| touch.id);
        ScriptTouchInput { touches, touch_events: self.edges[self.script_cursor.0..].iter().filter_map(script_touch).collect(),
            gestures: self.gestures.events[self.script_cursor.1..].to_vec() }
    }
}

fn script_touch(event: &CanvasTouchEvent) -> Option<ScriptTouch> {
    let phase = match event.phase {
        CanvasTouchPhase::Down => ScriptTouchPhase::Down,
        CanvasTouchPhase::Move => ScriptTouchPhase::Move,
        CanvasTouchPhase::Up => ScriptTouchPhase::Up,
        CanvasTouchPhase::Cancel => ScriptTouchPhase::Cancel,
    };
    Some(ScriptTouch { id: event.sample.pointer_id, position: event.sample.position?, phase })
}

pub fn submit_game_touch_input(world: &mut World) {
    let touch = take_script_touches(world);
    if let Some(mut input) = world.get_resource_mut::<me_script::ScriptGameInput>() {
        input.submit(me_script::ScriptInputSample { touch: Some(touch), ..Default::default() });
    }
}

pub(crate) fn take_script_touches(world: &mut World) -> ScriptTouchInput {
    world.get_resource_mut::<CanvasGameTouches>().map_or_else(ScriptTouchInput::default, |mut input| {
        let snapshot = input.script_snapshot();
        input.script_cursor = (input.edges.len(), input.gestures.events.len());
        snapshot
    })
}

pub fn begin_game_touches(world: &mut World) {
    if let Some(mut input) = world.get_resource_mut::<CanvasGameTouches>() {
        input.edges.clear();
        input.gestures.events.clear();
        input.script_cursor = (0, 0);
    }
}

pub fn publish_game_touch(world: &mut World, mut event: CanvasTouchEvent, down_consumed: bool) {
    let id = event.sample.pointer_id;
    if event.phase == CanvasTouchPhase::Down {
        if down_consumed || event.sample.position.is_none() { return; }
        let mut input = world.get_resource_or_insert_with(CanvasGameTouches::default);
        input.active.insert(id, Contact { down_sequence: event.sequence, latest: event });
        if let Some(touch) = script_touch(&event) { input.gestures.apply(id, touch.phase, touch.position); }
        input.edges.push(event);
        return;
    }
    let Some(mut input) = world.get_resource_mut::<CanvasGameTouches>() else { return; };
    let Some(contact) = input.active.get_mut(&id) else { return; };
    event.sample.position = event.sample.position.or(contact.latest.sample.position);
    match event.phase {
        CanvasTouchPhase::Move => contact.latest = event,
        CanvasTouchPhase::Up | CanvasTouchPhase::Cancel => { input.active.remove(&id); }
        CanvasTouchPhase::Down => unreachable!(),
    }
    if let Some(touch) = script_touch(&event) { input.gestures.apply(id, touch.phase, touch.position); }
    input.edges.push(event);
}

pub fn cancel_game_touches(world: &mut World, time: u64) {
    let Some(mut input) = world.get_resource_mut::<CanvasGameTouches>() else { return; };
    let mut active: Vec<_> = input.active.drain().map(|(_, contact)| contact).collect();
    me_base::sort::sort_unstable_by_key(&mut active, |contact| contact.down_sequence);
    for contact in active {
        let event = contact.latest.cancelled(time);
        if let Some(touch) = script_touch(&event) { input.gestures.apply(touch.id, touch.phase, touch.position); }
        input.edges.push(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CanvasTouchPhase::{Cancel, Down, Move, Up};

    #[test]
    fn touch_ingress_keeps_window_device_generation_and_down_order() {
        let mut input = CanvasTouchInput::default();
        let first = CanvasTouchKey { window: 1, device: 0, raw_id: -3 };
        let second = CanvasTouchKey { device: 1, ..first };
        let other_window = CanvasTouchKey { window: 2, ..first };
        let point = Some([12.0, 12.0]);
        let a = input.ingest_tagged(first, 1, Down, point, 4, Some(5)).unwrap();
        let outside = input.ingest(second, Down, point, 4, None).unwrap();
        let b = input.ingest(other_window, Down, point, 4, Some(7)).unwrap();
        assert!(a.sample.pointer_id < outside.sample.pointer_id && outside.sample.pointer_id < b.sample.pointer_id);
        assert_eq!(a.device_id, b.device_id);
        assert_ne!(a.device_id, outside.device_id);
        assert_eq!(input.ingest(second, Move, point, 4, Some(5)).unwrap().view_id, None);
        assert!(input.ingest(first, Move, Some([f32::NAN, 12.0]), 4, None).is_none());
        assert_eq!(input.ingest(first, Up, None, 4, None).unwrap().sample.position, None);

        let new_a = input.ingest_tagged(first, 2, Down, point, 4, Some(5)).unwrap();
        assert_ne!(new_a.sample.pointer_id, a.sample.pointer_id);
        for phase in [Move, Up, Cancel, Down] {
            assert!(input.ingest_tagged(first, 1, phase, point, 4, Some(5)).is_none());
        }
        let cancelled = input.cancel_window(1, 4);
        assert_eq!(cancelled.iter().map(|event| event.sample.pointer_id).collect::<Vec<_>>(), [outside.sample.pointer_id, new_a.sample.pointer_id]);
        assert!(cancelled[0].sequence < cancelled[1].sequence);
        assert!(input.ingest(first, Up, point, 4, Some(5)).is_none());
        assert_eq!(input.active_count(), 1);
        assert_eq!(input.ingest(other_window, Up, point, 4, None).unwrap().sample.pointer_id, b.sample.pointer_id);
        assert_eq!(input.active_count(), 0);
    }

    #[test]
    fn game_touch_ownership_is_decided_once_without_mouse_edges() {
        let mut world = World::new();
        let mut input = CanvasTouchInput::default();
        let game = CanvasTouchKey { window: 1, device: (), raw_id: 0 };
        let ui = CanvasTouchKey { raw_id: 1, ..game };
        let point = Some([10.0, 20.0]);
        publish_game_touch(&mut world, input.ingest(game, Down, point, 1, Some(1)).unwrap(), false);
        publish_game_touch(&mut world, input.ingest(ui, Down, point, 1, Some(1)).unwrap(), true);
        assert_eq!(world.resource::<CanvasGameTouches>().edges()[0].phase, Down);
        begin_game_touches(&mut world);
        publish_game_touch(&mut world, input.ingest(game, Move, point, 2, None).unwrap(), true);
        publish_game_touch(&mut world, input.ingest(ui, Move, point, 2, None).unwrap(), false);
        for edge in input.cancel_window(1, 3) { publish_game_touch(&mut world, edge, false); }
        let game_input = world.resource::<CanvasGameTouches>();
        assert_eq!(game_input.edges().iter().map(|event| event.phase).collect::<Vec<_>>(), [Move, Cancel]);
        assert!(game_input.held().next().is_none());
    }
}
