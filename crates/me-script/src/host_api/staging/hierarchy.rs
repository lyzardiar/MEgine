//! Resolve inherited flags and Canvas sibling positions from one immutable
//! capture. No hierarchy state survives a frame or a scene switch.
use super::{Entity, HashMap, SiblingPosition, Snapshot};

pub(super) struct Order {
    pub key: (u32, usize, u32),
    pub canvas: bool,
}

impl Snapshot {
    pub(super) fn resolve_hierarchy(&mut self, order: &HashMap<Entity, Order>, pending: &mut Vec<(Entity, bool, bool, bool)>) {
        for siblings in self.children.values_mut() {
            // A comparison must never issue new component queries. Large
            // sibling lists also avoid re-hashing each key per comparison.
            if siblings.len() > 8 {
                siblings.sort_by_cached_key(|entity| order[entity].key);
            } else {
                siblings.sort_unstable_by_key(|entity| order[entity].key);
            }
        }

        pending.clear();
        self.siblings.reserve(self.entities.len());
        for (&entity, item) in &self.entities {
            // SceneHierarchy treats a dangling parent like a missing ancestor
            // for active state. Such a branch cannot authorize Canvas moves.
            if item
                .parent
                .is_none_or(|parent| !self.entities.contains_key(&parent))
            {
                pending.push((entity, true, item.parent.is_none(), false));
            }
        }
        // Each node has at most one parent. Cycles have no root, so neither
        // they nor their descendants acquire active state or Canvas positions.
        while let Some((entity, inherited_active, valid, inherited_canvas)) = pending.pop() {
            let item = self.entities.get_mut(&entity).expect("captured node");
            item.active = inherited_active && item.active_self;
            let Some(children) = self.children.get(&entity) else {
                continue;
            };
            let under_canvas = inherited_canvas || order[&entity].canvas;
            let active = item.active;
            let mut index = 0;
            for &child in children {
                pending.push((child, active, valid, under_canvas));
                if valid && under_canvas && self.entities[&child].transform.is_some() {
                    // Nested canvases count for indexing but cannot move.
                    if !order[&child].canvas {
                        self.siblings.insert(
                            child,
                            SiblingPosition {
                                parent: entity,
                                index,
                            },
                        );
                    }
                    index += 1;
                }
            }
        }
    }
}
