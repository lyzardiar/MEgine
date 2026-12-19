use super::*;

#[cfg(test)]
mod tests;

/// Main-dock neighbors survive split normalization, while structural paths do not.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct FloatingTabOrigin {
    pub(super) tab_id: String,
    group_tabs: Vec<String>,
    split: Option<SplitOrigin>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SplitOrigin {
    axis: SplitAxis,
    ratio: f32,
    was_first: bool,
    other_tabs: Vec<String>,
}

impl DockWorkspace {
    /// Find the actual group and index of a panel, including inactive and detached tabs.
    pub fn tab_location(&self, tab_id: &str) -> Option<(String, usize)> {
        find_tab(&self.main, "r", tab_id).or_else(|| {
            self.floating.iter().find_map(|window| {
                find_tab(&window.root, &format!("f{}_r", window.window_id), tab_id)
            })
        })
    }

    pub(super) fn floating_origin(&self, path: &str, index: usize) -> Option<FloatingTabOrigin> {
        let DockNode::Tabs { tabs, .. } = self.node_ref(path)? else {
            return None;
        };
        let tab_id = &tabs.get(index)?.id;
        if let Some(wid) = floating_window_id(path) {
            return self
                .floating
                .iter()
                .find(|window| window.window_id == wid)?
                .origins
                .iter()
                .find(|origin| &origin.tab_id == tab_id)
                .cloned();
        }

        let group_tabs: Vec<_> = tabs.iter().map(|tab| tab.id.clone()).collect();
        let split = self.split_origin(path);
        // A sibling detached earlier knows the group's original order, even
        // if several members have since left this group one by one.
        let original_group = self
            .floating
            .iter()
            .flat_map(|window| &window.origins)
            .find(|origin| {
                same_split(&origin.split, &split)
                    && origin
                        .group_tabs
                        .iter()
                        .filter(|id| group_tabs.contains(id))
                        .eq(group_tabs.iter())
            });
        let group_tabs = original_group
            .map(|origin| origin.group_tabs.clone())
            .unwrap_or(group_tabs);
        Some(FloatingTabOrigin {
            tab_id: tab_id.clone(),
            group_tabs,
            split,
        })
    }

    fn split_origin(&self, path: &str) -> Option<SplitOrigin> {
        if path == "r" {
            return None;
        }
        let (parent, side) = path.split_at(path.len() - 1);
        let DockNode::Split {
            axis,
            ratio,
            first,
            second,
        } = self.node_ref(parent)?
        else {
            return None;
        };
        let was_first = side == "0";
        let other_tabs = tab_ids(if was_first { second } else { first });
        Some(SplitOrigin {
            axis: *axis,
            ratio: *ratio,
            was_first,
            other_tabs,
        })
    }

    pub(super) fn remember_floating_origin(&mut self, wid: u64, origin: Option<FloatingTabOrigin>) {
        if let Some(origin) = origin
            && let Some(window) = self
                .floating
                .iter_mut()
                .find(|window| window.window_id == wid)
        {
            window.origins.retain(|prior| prior.tab_id != origin.tab_id);
            window.origins.push(origin);
        }
    }

    /// Return a native window without closing its panels. A single detached
    /// panel returns near its original main-dock neighbors when they survive.
    /// More complex windows, and layouts whose original neighbors are gone,
    /// use the whole-window redock so every tab and inner split is preserved.
    pub fn redock_native_window(&mut self, wid: u64) -> bool {
        let Some(window) = self.floating.iter().find(|window| window.window_id == wid) else {
            return false;
        };
        let DockNode::Tabs { tabs, .. } = &window.root else {
            return self.redock_window(wid);
        };
        let [tab] = tabs.as_slice() else {
            return self.redock_window(wid);
        };
        let Some(origin) = window.origins.iter().find(|origin| origin.tab_id == tab.id) else {
            return self.redock_window(wid);
        };

        let source = format!("f{wid}_r");
        let split_target = self.original_split_target(origin);
        if let Some((path, index)) = self.original_group_target(origin)
            && self.dock_drop(&source, 0, &path, DockDropZone::TabInsert(index))
        {
            return true;
        }
        if let Some((path, zone, ratio)) = split_target
            && self.dock_drop(&source, 0, &path, zone)
        {
            self.set_split_ratio(&path, ratio);
            return true;
        }
        self.redock_window(wid)
    }

    fn original_group_target(&self, origin: &FloatingTabOrigin) -> Option<(String, usize)> {
        let original_index = origin
            .group_tabs
            .iter()
            .position(|id| id == &origin.tab_id)?;
        // Insert after the nearest surviving predecessor or before the next
        // surviving sibling; the saved numeric indices may no longer exist.
        let candidates: Vec<_> = origin.group_tabs[..original_index]
            .iter()
            .rev()
            .filter_map(|id| find_tab(&self.main, "r", id).map(|(path, index)| (path, index + 1)))
            .chain(
                origin.group_tabs[original_index + 1..]
                    .iter()
                    .filter_map(|id| find_tab(&self.main, "r", id)),
            )
            .collect();
        // A former neighbor may itself have moved to a different group. Prefer
        // candidates still adjacent to the original split's opposite branch.
        candidates
            .iter()
            .find(|(path, _)| same_split(&origin.split, &self.split_origin(path)))
            .cloned()
            .or_else(|| candidates.into_iter().next())
    }

    fn original_split_target(
        &self,
        origin: &FloatingTabOrigin,
    ) -> Option<(String, DockDropZone, f32)> {
        let split = origin.split.as_ref()?;
        if !split.ratio.is_finite() {
            return None;
        }
        let mut paths = split
            .other_tabs
            .iter()
            .filter_map(|id| find_tab(&self.main, "r", id).map(|(path, _)| path));
        let mut target = paths.next()?;
        for path in paths {
            let common = target
                .bytes()
                .zip(path.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            target.truncate(common);
        }
        // If independent groups have been rearranged, their common ancestor
        // may encompass unrelated panels. Keep the current layout in that case.
        let node = self.node_ref(&target)?;
        if matches!(node, DockNode::Split { .. })
            && tab_ids(node)
                .iter()
                .any(|id| !split.other_tabs.contains(id))
        {
            return None;
        }
        let zone = match (split.axis, split.was_first) {
            (SplitAxis::Horizontal, true) => DockDropZone::Left,
            (SplitAxis::Horizontal, false) => DockDropZone::Right,
            (SplitAxis::Vertical, true) => DockDropZone::Top,
            (SplitAxis::Vertical, false) => DockDropZone::Bottom,
        };
        Some((target, zone, split.ratio))
    }
}

pub(super) fn floating_window_id(path: &str) -> Option<u64> {
    let (id, _) = path.strip_prefix('f')?.split_once('_')?;
    id.parse().ok()
}

fn same_split(left: &Option<SplitOrigin>, right: &Option<SplitOrigin>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => {
            left.axis == right.axis
                && left.was_first == right.was_first
                && left.other_tabs == right.other_tabs
        }
        (None, None) => true,
        _ => false,
    }
}

fn find_tab(node: &DockNode, path: &str, tab_id: &str) -> Option<(String, usize)> {
    match node {
        DockNode::Tabs { tabs, .. } => tabs
            .iter()
            .position(|tab| tab.id == tab_id)
            .map(|index| (path.to_owned(), index)),
        DockNode::Split { first, second, .. } => find_tab(first, &format!("{path}0"), tab_id)
            .or_else(|| find_tab(second, &format!("{path}1"), tab_id)),
    }
}

fn tab_ids(node: &DockNode) -> Vec<String> {
    match node {
        DockNode::Tabs { tabs, .. } => tabs.iter().map(|tab| tab.id.clone()).collect(),
        DockNode::Split { first, second, .. } => {
            let mut ids = tab_ids(first);
            ids.extend(tab_ids(second));
            ids
        }
    }
}
