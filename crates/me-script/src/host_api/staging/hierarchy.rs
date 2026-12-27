//! Derive child order and Canvas sibling positions on the first hierarchy read.
use super::{Entity, HashMap, SiblingPosition};
use std::cell::{OnceCell, RefCell};

#[derive(Clone, Copy)]
struct Order {
    entity: Entity,
    parent: Option<Entity>,
    key: (u32, usize, u32),
    canvas: bool,
    has_transform: bool,
}

#[derive(Default)]
#[cfg_attr(not(target_arch = "wasm32"), derive(PartialEq))]
pub(super) struct HierarchyIndex {
    pub children: HashMap<Entity, Vec<Entity>>,
    pub siblings: HashMap<Entity, SiblingPosition>,
}

#[derive(Default)]
struct HierarchyScratch {
    keys: HashMap<Entity, Order>,
    pending: Vec<(Entity, bool)>,
    child_vecs: Vec<Vec<Entity>>,
    index: HierarchyIndex,
}

#[derive(Default)]
pub(super) struct Hierarchy {
    order: Vec<Order>,
    index: OnceCell<HierarchyIndex>,
    scratch: RefCell<HierarchyScratch>,
}

#[cfg(not(target_arch = "wasm32"))]
impl PartialEq for Hierarchy {
    fn eq(&self, other: &Self) -> bool { self.index() == other.index() }
}

impl Hierarchy {
    pub(super) fn reserve(&mut self, count: usize) { self.order.reserve(count); }

    pub(super) fn record(&mut self, entity: Entity, parent: Option<Entity>, key: (u32, usize, u32), canvas: bool, has_transform: bool) {
        self.order.push(Order { entity, parent, key, canvas, has_transform });
    }

    pub(super) fn clear(&mut self) {
        self.order.clear();
        if let Some(mut index) = self.index.take() {
            let scratch = self.scratch.get_mut();
            for (_, mut list) in index.children.drain() {
                list.clear();
                if scratch.child_vecs.len() < 4096 { scratch.child_vecs.push(list); }
            }
            index.siblings.clear();
            scratch.index = index;
        }
    }

    #[cfg(test)]
    pub(super) fn is_materialized(&self) -> bool { self.index.get().is_some() }

    pub(super) fn index(&self) -> &HierarchyIndex {
        self.index.get_or_init(|| {
            let mut scratch = self.scratch.borrow_mut();
            let mut index = std::mem::take(&mut scratch.index);
            scratch.keys.reserve(self.order.len());
            for &order in &self.order {
                let entity = order.entity;
                scratch.keys.insert(entity, order);
                if let Some(parent) = order.parent {
                    index.children.entry(parent).or_insert_with(|| scratch.child_vecs.pop().unwrap_or_default()).push(entity);
                } else {
                    scratch.pending.push((entity, order.canvas));
                }
            }
            for children in index.children.values_mut() {
                if children.len() > 8 {
                    children.sort_by_cached_key(|entity| scratch.keys[entity].key);
                } else {
                    children.sort_unstable_by_key(|entity| scratch.keys[entity].key);
                }
            }

            // Only branches connected to an actual root can authorize Canvas moves.
            while let Some((entity, under_canvas)) = scratch.pending.pop() {
                let Some(children) = index.children.get(&entity) else { continue; };
                let mut position = 0;
                for &child in children {
                    let order = scratch.keys[&child];
                    scratch.pending.push((child, under_canvas || order.canvas));
                    if under_canvas && order.has_transform {
                        // Nested Canvases count as siblings but cannot move.
                        if !order.canvas { index.siblings.insert(child, SiblingPosition { parent: entity, index: position }); }
                        position += 1;
                    }
                }
            }
            scratch.keys.clear();
            index
        })
    }
}
