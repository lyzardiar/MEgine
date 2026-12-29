use crate::lifecycle::SlotKey;
use me_ecs::Resource;
use std::{collections::{BTreeMap, HashMap}, sync::atomic::{AtomicU32, Ordering}};

pub(crate) const MAX_DATA_BYTES: usize = 4096;
pub(crate) const MAX_CALLBACK_OPS: usize = 32;
const MAX_EVENTS: usize = 256;
const MAX_TIMERS: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Route { pub(crate) key: SlotKey, revision: u64 }

pub(crate) struct Event {
    pub(crate) source: Route,
    pub(crate) target: Route,
    pub(crate) name: String,
    pub(crate) data: String,
}

pub(crate) struct Timer {
    pub(crate) owner: Route,
    pub(crate) id: u32,
    pub(crate) delay: f64,
    pub(crate) repeat: bool,
    pub(crate) data: String,
}

pub(crate) enum Command { Send(Event), Schedule(Timer), Cancel(Route, u32) }
pub(crate) enum Delivery { Event(Event), Timer(u32) }

#[derive(Default, Resource)]
pub(crate) struct Mailbox {
    routes: HashMap<SlotKey, u64>,
    next_route: u64,
    next_timer: AtomicU32,
    update: u64,
    now: f64,
    events: Vec<(u64, Event)>,
    timers: BTreeMap<u32, (u64, f64, Timer)>,
}

impl Mailbox {
    pub(crate) fn register(&mut self, key: SlotKey) {
        self.next_route += 1;
        self.routes.insert(key, self.next_route);
    }

    pub(crate) fn revoke(&mut self, key: SlotKey, keep: bool) {
        self.routes.remove(&key);
        self.events.retain(|(_, event)| event.source.key != key && event.target.key != key);
        self.timers.retain(|_, (_, _, timer)| timer.owner.key != key);
        if keep { self.register(key); }
    }

    pub(crate) fn route(&self, key: SlotKey) -> Option<Route> { Some(Route { key, revision: *self.routes.get(&key)? }) }

    pub(crate) fn valid(&self, route: Route) -> bool { self.route(route.key) == Some(route) }

    pub(crate) fn has_room_for_events(&self, staged: usize) -> bool { self.events.len() + staged < MAX_EVENTS }

    pub(crate) fn reserve_timer(&self, staged: usize) -> Option<u32> {
        if self.timers.len() + staged >= MAX_TIMERS { return None; }
        self.next_timer.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1)).ok().map(|id| id + 1)
    }

    pub(crate) fn owns_timer(&self, route: Route, id: u32) -> bool {
        self.timers.get(&id).is_some_and(|(_, _, timer)| timer.owner == route)
    }

    pub(crate) fn commit(&mut self, command: Command) {
        match command {
            Command::Send(event) if self.valid(event.source) && self.valid(event.target) && self.has_room_for_events(0) => {
                self.events.push((self.update + 1, event));
            }
            Command::Schedule(timer) if self.valid(timer.owner) && self.timers.len() < MAX_TIMERS => {
                self.timers.insert(timer.id, (self.update + 1, self.now + timer.delay, timer));
            }
            Command::Cancel(owner, id) if self.owns_timer(owner, id) => { self.timers.remove(&id); }
            _ => {}
        }
    }

    pub(crate) fn advance(&mut self, dt: f64) {
        self.update += 1;
        if dt.is_finite() && dt > 0.0 { self.now += dt; }
    }

    pub(crate) fn take_ready(&mut self, enabled: impl Fn(SlotKey) -> bool) -> HashMap<SlotKey, Vec<Delivery>> {
        let mut ready: HashMap<_, Vec<_>> = HashMap::new();
        let first_future = self.events.partition_point(|(update, _)| *update <= self.update);
        for (_, event) in self.events.drain(..first_future) {
            if enabled(event.source.key) && enabled(event.target.key) {
                ready.entry(event.target.key).or_default().push(Delivery::Event(event));
            }
        }
        self.timers.retain(|_, (_, _, timer)| enabled(timer.owner.key));
        for (&id, (update, deadline, timer)) in &self.timers {
            if *update <= self.update && *deadline <= self.now {
                ready.entry(timer.owner.key).or_default().push(Delivery::Timer(id));
            }
        }
        ready
    }

    pub(crate) fn take_timer(&mut self, id: u32) -> Option<(u32, String)> {
        let (update, deadline, timer) = self.timers.get_mut(&id)?;
        if timer.repeat {
            *update = self.update + 1;
            *deadline += timer.delay;
            if *deadline <= self.now { *deadline = self.now + timer.delay; }
            Some((id, timer.data.clone()))
        } else {
            self.timers.remove(&id).map(|(_, _, timer)| (id, timer.data))
        }
    }
}
