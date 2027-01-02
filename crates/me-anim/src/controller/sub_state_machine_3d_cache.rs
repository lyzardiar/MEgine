//! Structural fingerprinting and fixed-size LRU caching for `SubStateMachine3D`.

use super::{
    AnimatorParam, AnimatorParamValue, AnimatorStateNode, GraphEntry3D, GraphId3D, GraphScope3D, GraphSource3D,
    GraphTarget3D, ResolvedGraph3D, SubStateMachine3D,
};
use std::cell::RefCell;
use std::collections::{VecDeque, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

const TLS_LRU_CAPACITY: usize = 16;

/// Cached resolved 3D sub-state machine keyed by a 128-bit structural fingerprint.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedGraphCache3D {
    pub(crate) key: (u64, u64),
    pub(crate) resolved: ResolvedGraph3D,
    pub(crate) state_identities: Vec<Option<(GraphId3D, GraphScope3D)>>,
}

impl ResolvedGraphCache3D {
    #[inline]
    pub(crate) fn scope_of(&self, state_idx: usize) -> Option<GraphScope3D> {
        self.state_identities.get(state_idx).copied().flatten().map(|(_, scope)| scope)
    }

    pub(crate) fn build(
        ssm: &SubStateMachine3D,
        key: (u64, u64),
        states: &[AnimatorStateNode],
        parameters: &[AnimatorParam],
    ) -> Self {
        let resolved = ssm.resolve(states, parameters);
        let mut state_identities = vec![None; states.len()];
        for (&id, &(state_idx, scope)) in &resolved.leaves {
            if let Some(slot) = state_identities.get_mut(state_idx) {
                *slot = Some((id, scope));
            }
        }
        Self { key, resolved, state_identities }
    }
}

pub(crate) fn with_tls_lru_cached<R>(
    ssm: &SubStateMachine3D,
    states: &[AnimatorStateNode],
    parameters: &[AnimatorParam],
    f: impl FnOnce(&ResolvedGraphCache3D) -> R,
) -> R {
    thread_local! {
        static TLS_LRU: RefCell<VecDeque<ResolvedGraphCache3D>> = const { RefCell::new(VecDeque::new()) };
    }
    let key = structural_fingerprint_3d(ssm, states, parameters);
    TLS_LRU.with(|cell| {
        let mut lru = cell.borrow_mut();
        if let Some(pos) = lru.iter().position(|entry| entry.key == key) {
            if pos != 0 {
                let entry = lru.remove(pos).unwrap();
                lru.push_front(entry);
            }
            return f(lru.front().unwrap());
        }
        if lru.len() >= TLS_LRU_CAPACITY {
            lru.pop_back();
        }
        let entry = ResolvedGraphCache3D::build(ssm, key, states, parameters);
        lru.push_front(entry);
        f(lru.front().unwrap())
    })
}

struct Fnv1aHasher(u64);

impl Fnv1aHasher {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;

    fn new() -> Self { Self(Self::OFFSET) }
}

impl Hasher for Fnv1aHasher {
    #[inline]
    fn finish(&self) -> u64 { self.0 }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(Self::PRIME);
        }
        self.0 = h;
    }
}

fn feed_scope(h: &mut impl Hasher, scope: GraphScope3D) {
    match scope {
        GraphScope3D::Root => 0u8.hash(h),
        GraphScope3D::Group(id) => { 1u8.hash(h); id.hash(h); }
    }
}

fn feed_entry(h: &mut impl Hasher, entry: GraphEntry3D) {
    match entry {
        GraphEntry3D::Leaf(id) => { 0u8.hash(h); id.hash(h); }
        GraphEntry3D::GroupEntry(id) => { 1u8.hash(h); id.hash(h); }
    }
}

fn feed_source(h: &mut impl Hasher, source: GraphSource3D) {
    match source {
        GraphSource3D::Leaf(id) => { 0u8.hash(h); id.hash(h); }
        GraphSource3D::AnyState(scope) => { 1u8.hash(h); feed_scope(h, scope); }
    }
}

fn feed_target(h: &mut impl Hasher, target: GraphTarget3D) {
    match target {
        GraphTarget3D::Leaf(id) => { 0u8.hash(h); id.hash(h); }
        GraphTarget3D::GroupEntry(id) => { 1u8.hash(h); id.hash(h); }
        GraphTarget3D::ViaExit(entry) => { 2u8.hash(h); feed_entry(h, entry); }
    }
}

/// Hash structural fields only; editor visual positions (`position`, `entry_pos`, `exit_pos`, `any_state_pos`)
/// do not affect runtime transitions and are validated separately via `validate_asset` / `resolve`.
fn feed_structure(
    h: &mut impl Hasher,
    ssm: &SubStateMachine3D,
    states: &[AnimatorStateNode],
    parameters: &[AnimatorParam],
) {
    ssm.next_id.hash(h);
    match ssm.root_entry {
        None => 0u8.hash(h),
        Some(e) => { 1u8.hash(h); feed_entry(h, e); }
    }
    ssm.groups.len().hash(h);
    for g in &ssm.groups {
        g.id.hash(h);
        g.name.hash(h);
        feed_scope(h, g.parent);
        match g.default_entry {
            None => 0u8.hash(h),
            Some(e) => { 1u8.hash(h); feed_entry(h, e); }
        }
        g.position
            .into_iter()
            .chain(g.entry_pos)
            .chain(g.exit_pos)
            .chain(g.any_state_pos)
            .all(f32::is_finite)
            .hash(h);
    }
    ssm.leaves.len().hash(h);
    for l in &ssm.leaves {
        l.id.hash(h);
        l.state.hash(h);
        feed_scope(h, l.scope);
    }
    ssm.edges.len().hash(h);
    for e in &ssm.edges {
        e.id.hash(h);
        feed_source(h, e.source);
        feed_target(h, e.target);
        e.duration.to_bits().hash(h);
        e.has_exit_time.hash(h);
        e.exit_time.to_bits().hash(h);
        match &e.condition {
            None => 0u8.hash(h),
            Some(c) => {
                1u8.hash(h);
                c.param.hash(h);
                (c.op as u8).hash(h);
                c.threshold.to_bits().hash(h);
            }
        }
    }
    states.len().hash(h);
    for s in states {
        s.name.hash(h);
    }
    parameters.len().hash(h);
    for p in parameters {
        p.name.hash(h);
        let tag: u8 = match p.value {
            AnimatorParamValue::Float(_) => 0,
            AnimatorParamValue::Int(_) => 1,
            AnimatorParamValue::Bool(_) => 2,
            AnimatorParamValue::Trigger(_) => 3,
        };
        tag.hash(h);
    }
}

pub(crate) fn structural_fingerprint_3d(
    ssm: &SubStateMachine3D,
    states: &[AnimatorStateNode],
    parameters: &[AnimatorParam],
) -> (u64, u64) {
    let mut h1 = DefaultHasher::new();
    let mut h2 = Fnv1aHasher::new();
    feed_structure(&mut h1, ssm, states, parameters);
    feed_structure(&mut h2, ssm, states, parameters);
    (h1.finish(), h2.finish())
}
