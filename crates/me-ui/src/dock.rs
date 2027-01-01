//! Unity-grade recursive `DockWorkspace`:
//! - Arbitrary binary `Split` / `Tabs` tree addressed by stable path strings (`"r"`, `"r0"`, `"r1"`, ...)
//! - 5-way drag-and-drop docking (`Center` tab merge, `TabInsert` reorder, `Left/Right/Top/Bottom` 50/50 split)
//! - Detachable floating dock windows (`f{wid}_r`) with re-docking back into the main tree
//! - In-place panel Maximize (`Shift+Space`) + 4 authentic Unity layout presets + RON persistence.

use crate::tree::UiRect;
use me_platform::WindowId;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod floating_tests;
mod inspector;
mod origin;

pub use inspector::{MAX_INSPECTOR_TABS, is_inspector_tab_id};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum DockDropZone {
    Center,
    TabInsert(usize),
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DockTab {
    pub id: String,
    pub title: String,
    pub closable: bool,
}

impl DockTab {
    pub fn new(id: &str, title: &str, closable: bool) -> Self {
        Self { id: id.into(), title: title.into(), closable }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum DockNode {
    Tabs {
        tabs: Vec<DockTab>,
        active: usize,
    },
    Split {
        axis: SplitAxis,
        ratio: f32,
        first: Box<DockNode>,
        second: Box<DockNode>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FloatingDockWindow {
    pub window_id: u64,
    pub title: String,
    pub position: [f32; 2],
    /// Native outer-frame origin on the virtual desktop. Older and embedded
    /// workspaces only have the primary-client relative position above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_position: Option<[i32; 2]>,
    pub size: [f32; 2],
    pub root: DockNode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    origins: Vec<origin::FloatingTabOrigin>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DockWorkspace {
    pub main: DockNode,
    pub floating: Vec<FloatingDockWindow>,
    #[serde(default)]
    pub maximized: Option<DockTab>,
    pub(crate) next_floating_id: u64,
}

impl Default for DockWorkspace {
    fn default() -> Self {
        Self::default_editor_layout()
    }
}

impl DockWorkspace {
    /// Resolve every active dock panel ID in `main` to its pixel rectangle inside `bounds`.
    pub fn resolve_rects(&self, bounds: UiRect) -> Vec<(String, UiRect)> {
        if let Some(ref max) = self.maximized {
            return vec![(max.id.clone(), bounds)];
        }
        let mut out = Vec::new();
        resolve_node(&self.main, bounds, &mut out);
        out
    }

    pub fn total_main_tabs(&self) -> usize {
        count_tabs(&self.main)
    }

    pub fn is_tab_present(&self, tab_id: &str) -> bool {
        has_tab(&self.main, tab_id) || self.floating.iter().any(|f| has_tab(&f.root, tab_id))
    }

    pub fn is_tab_active(&self, tab_id: &str) -> bool {
        if let Some(ref m) = self.maximized {
            return m.id == tab_id;
        }
        is_active(&self.main, tab_id) || self.floating.iter().any(|f| is_active(&f.root, tab_id))
    }

    pub fn toggle_maximize(&mut self, tab: DockTab) {
        if self.maximized.as_ref().is_some_and(|m| m.id == tab.id) {
            self.maximized = None;
        } else {
            self.maximized = Some(tab);
        }
    }

    pub fn activate_tab(&mut self, path: &str, idx: usize) {
        if let Some(node) = self.node_mut(path)
            && let DockNode::Tabs { tabs, active } = node
            && idx < tabs.len()
        {
            *active = idx;
        }
    }

    pub fn get_tab(&self, path: &str, idx: usize) -> Option<DockTab> {
        let DockNode::Tabs { tabs, .. } = self.node_ref(path)? else { return None };
        tabs.get(idx).cloned()
    }

    pub fn get_split_ratio(&self, path: &str) -> Option<f32> {
        let DockNode::Split { ratio, .. } = self.node_ref(path)? else { return None };
        Some(*ratio)
    }

    pub fn set_split_ratio(&mut self, path: &str, new_ratio: f32) {
        if let Some(DockNode::Split { ratio, .. }) = self.node_mut(path) {
            *ratio = new_ratio.clamp(0.10, 0.90);
        }
    }

    /// Focus an existing tab anywhere in the workspace, or insert it next to `preferred_siblings`.
    pub fn focus_or_open_tab(&mut self, tab: DockTab, preferred_siblings: &[&str]) {
        self.maximized = None;
        if focus_existing(&mut self.main, &tab.id) {
            return;
        }
        for fl in &mut self.floating {
            if focus_existing(&mut fl.root, &tab.id) {
                return;
            }
        }
        for &sib in preferred_siblings {
            if insert_next_to(&mut self.main, sib, tab.clone()) {
                return;
            }
        }
        append_first_leaf(&mut self.main, tab);
    }

    /// Add `tab` directly into the `Tabs` group at `path` and make it active.
    pub fn add_tab_to_group(&mut self, path: &str, tab: DockTab) {
        self.maximized = None;
        if focus_existing(&mut self.main, &tab.id)
            || self.floating.iter_mut().any(|window| focus_existing(&mut window.root, &tab.id))
        {
            return;
        }
        if let Some(DockNode::Tabs { tabs, active }) = self.node_mut(path) {
            tabs.push(tab);
            *active = tabs.len() - 1;
        } else {
            append_first_leaf(&mut self.main, tab);
        }
    }

    pub fn can_detach_tab(&self, path: &str, idx: usize) -> bool {
        (path.starts_with('f') || self.total_main_tabs() > 1)
            && matches!(self.node_ref(path), Some(DockNode::Tabs { tabs, .. }) if idx < tabs.len())
    }

    pub fn can_close_tab(&self, path: &str, idx: usize) -> bool {
        self.can_detach_tab(path, idx)
            && matches!(self.node_ref(path), Some(DockNode::Tabs { tabs, .. }) if tabs[idx].closable)
    }

    pub fn can_close_window(&self, wid: u64) -> bool {
        fn closable(node: &DockNode) -> bool {
            match node {
                DockNode::Tabs { tabs, .. } => tabs.iter().all(|tab| tab.closable),
                DockNode::Split { first, second, .. } => closable(first) && closable(second),
            }
        }
        self.floating.iter().any(|window| window.window_id == wid && closable(&window.root))
    }

    pub fn close_tab(&mut self, path: &str, idx: usize) -> Option<DockTab> {
        if !self.can_close_tab(path, idx) { return None; }
        let removed = self.extract_tab(path, idx)?;
        if self.maximized.as_ref().is_some_and(|m| m.id == removed.id) {
            self.maximized = None;
        }
        self.normalize_all();
        Some(removed)
    }

    /// Detach a tab into an independent floating dock window (`f{wid}_r`).
    pub fn detach_to_floating(&mut self, tab: DockTab, pos: [f32; 2], size: [f32; 2]) -> WindowId {
        let wid = self.next_floating_id.max(2);
        self.next_floating_id = wid + 1;
        self.floating.push(FloatingDockWindow {
            window_id: wid,
            title: tab.title.clone(),
            position: pos,
            desktop_position: None,
            size,
            root: DockNode::Tabs { tabs: vec![tab], active: 0 },
            origins: Vec::new(),
        });
        WindowId(wid)
    }

    pub fn float_existing_tab(
        &mut self,
        src_path: &str,
        src_idx: usize,
        pos: [f32; 2],
        size: [f32; 2],
    ) -> Option<WindowId> {
        if !self.can_detach_tab(src_path, src_idx) { return None; }
        let origin = self.floating_origin(src_path, src_idx);
        let tab = self.extract_tab(src_path, src_idx)?;
        self.maximized = None;
        self.normalize_all();
        let wid = self.detach_to_floating(tab, pos, size);
        self.remember_floating_origin(wid.0, origin);
        Some(wid)
    }

    /// Reattach the entire window as a docked group. Keep any inner splits,
    /// tab order and selected tabs, even when the main root is itself a split.
    pub fn redock_window(&mut self, wid: u64) -> bool {
        let Some(index) = self.floating.iter().position(|window| window.window_id == wid) else {
            return false;
        };
        let window = self.floating.remove(index);
        let main = std::mem::replace(&mut self.main, DockNode::Tabs { tabs: Vec::new(), active: 0 });
        self.main = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.7,
            first: Box::new(main),
            second: Box::new(window.root),
        };
        self.maximized = None;
        self.normalize_all();
        true
    }

    /// Execute a 5-way Unity dock drop (`Center` merge, `TabInsert` reorder, or `Left/Right/Top/Bottom` split).
    pub fn dock_drop(
        &mut self,
        src_path: &str,
        src_idx: usize,
        dst_path: &str,
        zone: DockDropZone,
    ) -> bool {
        // Check the source and target before detaching anything. A split node
        // cannot accept a center drop or tab insertion.
        let Some(dst) = self.node_ref(dst_path) else { return false };
        if (matches!(zone, DockDropZone::Center | DockDropZone::TabInsert(_))
                && !matches!(dst, DockNode::Tabs { .. }))
            || (src_path.starts_with('r') && dst_path.starts_with('f') && self.total_main_tabs() <= 1)
        {
            return false;
        }
        if src_path == dst_path {
            match zone {
                DockDropZone::Center => return false,
                DockDropZone::TabInsert(dst_idx) => {
                    if let Some(DockNode::Tabs { tabs, active }) = self.node_mut(src_path)
                        && src_idx < tabs.len()
                    {
                        let item = tabs.remove(src_idx);
                        let ins = dst_idx.min(tabs.len());
                        tabs.insert(ins, item);
                        *active = ins;
                        self.maximized = None;
                        return true;
                    }
                    return false;
                }
                _ => {
                    let count = match self.node_ref(src_path) {
                        Some(DockNode::Tabs { tabs, .. }) => tabs.len(),
                        _ => 0,
                    };
                    if count <= 1 {
                        return false;
                    }
                }
            }
        }

        let floating_destination = origin::floating_window_id(dst_path);
        let return_origin = floating_destination.and_then(|_| self.floating_origin(src_path, src_idx));
        let Some(tab) = self.extract_tab(src_path, src_idx) else {
            return false;
        };
        self.maximized = None;

        // Note: extracting did NOT normalize yet, so `dst_path` is still structurally valid!
        let ok = if let Some(target) = self.node_mut(dst_path) {
            match zone {
                DockDropZone::Center => {
                    if let DockNode::Tabs { tabs, active } = target {
                        tabs.push(tab);
                        *active = tabs.len() - 1;
                        true
                    } else {
                        false
                    }
                }
                DockDropZone::TabInsert(idx) => {
                    if let DockNode::Tabs { tabs, active } = target {
                        let ins = idx.min(tabs.len());
                        tabs.insert(ins, tab);
                        *active = ins;
                        true
                    } else {
                        false
                    }
                }
                DockDropZone::Left | DockDropZone::Right | DockDropZone::Top | DockDropZone::Bottom => {
                    let new_leaf = DockNode::Tabs { tabs: vec![tab], active: 0 };
                    let old = std::mem::replace(target, DockNode::Tabs { tabs: Vec::new(), active: 0 });
                    let (axis, first_new) = match zone {
                        DockDropZone::Left => (SplitAxis::Horizontal, true),
                        DockDropZone::Right => (SplitAxis::Horizontal, false),
                        DockDropZone::Top => (SplitAxis::Vertical, true),
                        DockDropZone::Bottom => (SplitAxis::Vertical, false),
                        _ => unreachable!(),
                    };
                    let (first, second) = if first_new { (new_leaf, old) } else { (old, new_leaf) };
                    *target = DockNode::Split {
                        axis,
                        ratio: 0.5,
                        first: Box::new(first),
                        second: Box::new(second),
                    };
                    true
                }
            }
        } else {
            append_first_leaf(&mut self.main, tab);
            true
        };
        if ok && let Some(wid) = floating_destination {
            self.remember_floating_origin(wid, return_origin);
        }
        self.normalize_all();
        ok
    }

    fn extract_tab(&mut self, path: &str, idx: usize) -> Option<DockTab> {
        let DockNode::Tabs { tabs, active } = self.node_mut(path)? else { return None };
        if idx >= tabs.len() {
            return None;
        }
        let removed = tabs.remove(idx);
        if idx < *active { *active -= 1; }
        *active = (*active).min(tabs.len().saturating_sub(1));
        Some(removed)
    }

    pub fn normalize_all(&mut self) {
        if let Some(clean) = normalize_node(std::mem::replace(
            &mut self.main,
            DockNode::Tabs { tabs: Vec::new(), active: 0 },
        )) {
            self.main = clean;
        } else {
            self.main = DockNode::Tabs {
                tabs: vec![DockTab::new("scene_view", "Scene", false)],
                active: 0,
            };
        }
        let mut valid_floating = Vec::with_capacity(self.floating.len());
        for mut fl in self.floating.drain(..) {
            if let Some(clean) = normalize_node(fl.root) {
                if let DockNode::Tabs { ref tabs, active } = clean
                    && let Some(t) = tabs.get(active).or_else(|| tabs.first())
                {
                    fl.title = t.title.clone();
                }
                fl.origins.retain(|origin| has_tab(&clean, &origin.tab_id));
                fl.root = clean;
                valid_floating.push(fl);
            }
        }
        self.floating = valid_floating;
    }

    pub fn node_ref(&self, path: &str) -> Option<&DockNode> {
        if let Some(rest) = path.strip_prefix('f') {
            let (wid_s, sub) = rest.split_once('_')?;
            let wid: u64 = wid_s.parse().ok()?;
            let fl = self.floating.iter().find(|f| f.window_id == wid)?;
            walk_ref(&fl.root, sub.strip_prefix('r')?)
        } else {
            walk_ref(&self.main, path.strip_prefix('r')?)
        }
    }

    pub fn node_mut(&mut self, path: &str) -> Option<&mut DockNode> {
        if let Some(rest) = path.strip_prefix('f') {
            let (wid_s, sub) = rest.split_once('_')?;
            let wid: u64 = wid_s.parse().ok()?;
            let fl = self.floating.iter_mut().find(|f| f.window_id == wid)?;
            walk_mut(&mut fl.root, sub.strip_prefix('r')?)
        } else {
            walk_mut(&mut self.main, path.strip_prefix('r')?)
        }
    }
}

fn walk_ref<'a>(mut cur: &'a DockNode, steps: &str) -> Option<&'a DockNode> {
    for ch in steps.chars() {
        let DockNode::Split { first, second, .. } = cur else { return None };
        cur = match ch {
            '0' => first,
            '1' => second,
            _ => return None,
        };
    }
    Some(cur)
}

fn walk_mut<'a>(mut cur: &'a mut DockNode, steps: &str) -> Option<&'a mut DockNode> {
    for ch in steps.chars() {
        let DockNode::Split { first, second, .. } = cur else { return None };
        cur = match ch {
            '0' => first,
            '1' => second,
            _ => return None,
        };
    }
    Some(cur)
}

fn normalize_node(node: DockNode) -> Option<DockNode> {
    match node {
        DockNode::Tabs { tabs, active } => {
            if tabs.is_empty() {
                None
            } else {
                Some(DockNode::Tabs { active: active.min(tabs.len() - 1), tabs })
            }
        }
        DockNode::Split { axis, ratio, first, second } => {
            let a = normalize_node(*first);
            let b = normalize_node(*second);
            match (a, b) {
                (Some(f), Some(s)) => Some(DockNode::Split {
                    axis,
                    ratio: ratio.clamp(0.10, 0.90),
                    first: Box::new(f),
                    second: Box::new(s),
                }),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            }
        }
    }
}

fn count_tabs(node: &DockNode) -> usize {
    match node {
        DockNode::Tabs { tabs, .. } => tabs.len(),
        DockNode::Split { first, second, .. } => count_tabs(first) + count_tabs(second),
    }
}

fn has_tab(node: &DockNode, id: &str) -> bool {
    match node {
        DockNode::Tabs { tabs, .. } => tabs.iter().any(|t| t.id == id),
        DockNode::Split { first, second, .. } => has_tab(first, id) || has_tab(second, id),
    }
}

fn is_active(node: &DockNode, id: &str) -> bool {
    match node {
        DockNode::Tabs { tabs, active } => tabs.get(*active).or_else(|| tabs.first()).is_some_and(|t| t.id == id),
        DockNode::Split { first, second, .. } => is_active(first, id) || is_active(second, id),
    }
}

fn focus_existing(node: &mut DockNode, id: &str) -> bool {
    match node {
        DockNode::Tabs { tabs, active } => {
            if let Some(pos) = tabs.iter().position(|t| t.id == id) {
                *active = pos;
                true
            } else {
                false
            }
        }
        DockNode::Split { first, second, .. } => focus_existing(first, id) || focus_existing(second, id),
    }
}

fn insert_next_to(node: &mut DockNode, sibling_id: &str, tab: DockTab) -> bool {
    match node {
        DockNode::Tabs { tabs, active } => {
            if tabs.iter().any(|t| t.id == sibling_id) {
                tabs.push(tab);
                *active = tabs.len() - 1;
                true
            } else {
                false
            }
        }
        DockNode::Split { first, second, .. } => {
            insert_next_to(first, sibling_id, tab.clone()) || insert_next_to(second, sibling_id, tab)
        }
    }
}

fn append_first_leaf(node: &mut DockNode, tab: DockTab) {
    match node {
        DockNode::Tabs { tabs, active } => {
            tabs.push(tab);
            *active = tabs.len() - 1;
        }
        DockNode::Split { first, .. } => append_first_leaf(first, tab),
    }
}

fn resolve_node(node: &DockNode, rect: UiRect, out: &mut Vec<(String, UiRect)>) {
    match node {
        DockNode::Tabs { tabs, active } => {
            if let Some(tab) = tabs.get(*active).or_else(|| tabs.first()) {
                out.push((tab.id.clone(), rect));
            }
        }
        DockNode::Split { axis, ratio, first, second } => {
            let r = ratio.clamp(0.10, 0.90);
            let gap = 4.0;
            let (a, b) = match axis {
                SplitAxis::Horizontal => {
                    let w1 = ((rect.width - gap) * r).max(16.0);
                    let w2 = (rect.width - gap - w1).max(16.0);
                    (
                        UiRect { x: rect.x, y: rect.y, width: w1, height: rect.height },
                        UiRect { x: rect.x + w1 + gap, y: rect.y, width: w2, height: rect.height },
                    )
                }
                SplitAxis::Vertical => {
                    let h1 = ((rect.height - gap) * r).max(16.0);
                    let h2 = (rect.height - gap - h1).max(16.0);
                    (
                        UiRect { x: rect.x, y: rect.y, width: rect.width, height: h1 },
                        UiRect { x: rect.x, y: rect.y + h1 + gap, width: rect.width, height: h2 },
                    )
                }
            };
            resolve_node(first, a, out);
            resolve_node(second, b, out);
        }
    }
}
