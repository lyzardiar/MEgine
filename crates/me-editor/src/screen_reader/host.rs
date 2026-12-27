//! Select the branches belonging to one desktop window in the shared shell tree.

use accesskit::{NodeId, Rect, TreeUpdate};
use me_ui::{UiNodeId, UiRect, UiTree};
use std::collections::{HashMap, HashSet, VecDeque};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Host {
    #[default]
    Combined,
    Main,
    Native(u64),
}

pub(super) struct Scope {
    root: Option<UiNodeId>,
    branches: Vec<UiNodeId>,
    fallback: Option<UiNodeId>,
    region: Option<UiRect>,
}

impl Scope {
    pub(super) fn for_tree(tree: &UiTree, regions: &[(u64, UiRect)], host: Host) -> Option<Self> {
        if host == Host::Combined || (host == Host::Main && regions.is_empty()) {
            return None;
        }
        let root = tree.root();
        let region = match host {
            Host::Native(wid) => regions
                .iter()
                .find(|(id, _)| *id == wid)
                .map(|(_, rect)| *rect),
            _ => None,
        };
        let mut scope = Self {
            root,
            branches: Vec::new(),
            fallback: None,
            region: if matches!(host, Host::Native(_)) {
                Some(region.unwrap_or_default())
            } else {
                None
            },
        };
        for &child in root
            .and_then(|root| tree.get(root))
            .map(|node| node.children.as_slice())
            .unwrap_or(&[])
        {
            let Some(node) = tree.get(child) else {
                continue;
            };
            let native_host = node
                .name
                .strip_prefix("FloatWin_")
                .and_then(|id| id.parse::<u64>().ok())
                .filter(|wid| regions.iter().any(|(id, _)| id == wid));
            let owner = native_host.or_else(|| {
                if node.style.popup || node.style.overlay {
                    regions.iter().find_map(|(wid, rect)| {
                        let logical = crate::native_dock::logical_rect(*rect, tree.scale_factor);
                        contains_rect(logical, node.computed_rect).then_some(*wid)
                    })
                } else {
                    None
                }
            });
            let belongs = match host {
                Host::Native(wid) => region.is_some() && owner == Some(wid),
                Host::Main => owner.is_none(),
                Host::Combined => unreachable!(),
            };
            if belongs {
                scope.branches.push(child);
                if native_host.is_some() {
                    scope.fallback = Some(child);
                }
            }
        }
        Some(scope)
    }

    pub(super) fn contains(&self, tree: &UiTree, mut id: UiNodeId) -> bool {
        while let Some(parent) = tree.get(id).and_then(|node| node.parent) {
            if Some(parent) == self.root {
                return self.branches.contains(&id);
            }
            id = parent;
        }
        false
    }

    /// Scope the composed tree (including any Canvas graft), retaining only nodes reachable
    /// from the selected branches and converting their combined bounds to window-client ones.
    pub(super) fn apply(&self, update: &mut TreeUpdate) {
        let Some(root) = update.tree.as_ref().map(|info| info.root) else {
            return;
        };
        let indices: HashMap<_, _> = update
            .nodes
            .iter()
            .enumerate()
            .map(|(index, (id, _))| (*id, index))
            .collect();
        let Some(&root_index) = indices.get(&root) else {
            return;
        };
        let selected: HashSet<_> = self
            .branches
            .iter()
            .map(|id| NodeId(id.to_raw_u64()))
            .collect();
        let root_node = &mut update.nodes[root_index].1;
        root_node.set_children(
            root_node
                .children()
                .iter()
                .copied()
                .filter(|id| selected.contains(id))
                .collect::<Vec<_>>(),
        );
        if let Some(rect) = self.region {
            root_node.set_bounds(Rect::new(0.0, 0.0, rect.width.into(), rect.height.into()));
        }

        let mut reachable = HashSet::from([root]);
        let mut queue = VecDeque::from([root]);
        while let Some(id) = queue.pop_front() {
            let node = &mut update.nodes[indices[&id]].1;
            let children: Vec<_> = node
                .children()
                .iter()
                .copied()
                .filter(|child| indices.contains_key(child) && reachable.insert(*child))
                .collect();
            queue.extend(children.iter().copied());
            node.set_children(children);
            if id != root
                && let Some(rect) = self.region
                && let Some(bounds) = node.bounds()
            {
                let (x, y) = (f64::from(rect.x), f64::from(rect.y));
                node.set_bounds(Rect::new(
                    bounds.x0 - x,
                    bounds.y0 - y,
                    bounds.x1 - x,
                    bounds.y1 - y,
                ));
            }
        }
        update.nodes.retain(|(id, _)| reachable.contains(id));
        if !reachable.contains(&update.focus) {
            update.focus = self
                .fallback
                .map(|id| NodeId(id.to_raw_u64()))
                .filter(|id| reachable.contains(id))
                .unwrap_or(root);
        }
    }
}

fn contains_rect(outer: UiRect, inner: UiRect) -> bool {
    inner.width > 0.0
        && inner.height > 0.0
        && outer.contains(inner.x, inner.y)
        && outer.contains(inner.x + inner.width, inner.y + inner.height)
}
