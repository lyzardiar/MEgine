//! Multi-Inspector tab management (up to 4 simultaneous Inspector tabs:
//! `"inspector"`, `"inspector#2"`, `"inspector#3"`, `"inspector#4"`).

use super::{DockNode, DockTab, DockWorkspace, append_first_leaf, insert_next_to};

/// Maximum number of concurrent Inspector tabs (primary + `#2`..=`#4`).
pub const MAX_INSPECTOR_TABS: usize = 4;

/// Return whether `id` identifies the primary Inspector or a secondary Inspector slot.
pub fn is_inspector_tab_id(id: &str) -> bool {
    id == "inspector" || id.starts_with("inspector#")
}

impl DockWorkspace {
    /// Return the lowest unused secondary Inspector tab ID (`"inspector#2"`..=`"inspector#4"`)
    /// across both `main` and `floating` windows, or `None` when all slots are in use.
    pub fn next_secondary_inspector_id(&self) -> Option<String> {
        (2..=MAX_INSPECTOR_TABS)
            .map(|n| format!("inspector#{n}"))
            .find(|id| !self.is_tab_present(id))
    }

    /// Create a closable secondary Inspector tab and push it into the `Tabs` group at `path`
    /// (or beside the primary `"inspector"` when `path` is empty or missing) without focusing
    /// the primary `"inspector"`.
    pub fn add_secondary_inspector(&mut self, path: &str) -> Option<String> {
        let id = self.next_secondary_inspector_id()?;
        let n = id.strip_prefix("inspector#")?;
        let tab = DockTab {
            title: format!("Inspector {n}"),
            id: id.clone(),
            closable: true,
        };
        self.maximized = None;
        if !path.is_empty()
            && let Some(DockNode::Tabs { tabs, active }) = self.node_mut(path)
        {
            tabs.push(tab);
            *active = tabs.len() - 1;
            return Some(id);
        }
        if insert_next_to(&mut self.main, "inspector", tab.clone()) {
            return Some(id);
        }
        for fl in &mut self.floating {
            if insert_next_to(&mut fl.root, "inspector", tab.clone()) {
                return Some(id);
            }
        }
        append_first_leaf(&mut self.main, tab);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_tab_id_matching_and_max_four_slots() {
        assert!(is_inspector_tab_id("inspector"));
        assert!(is_inspector_tab_id("inspector#2"));
        assert!(is_inspector_tab_id("inspector#3"));
        assert!(is_inspector_tab_id("inspector#4"));
        assert!(!is_inspector_tab_id("hierarchy"));
        assert!(!is_inspector_tab_id("inspector_panel"));

        let mut dock = DockWorkspace::default();
        assert!(dock.is_tab_present("inspector"));
        let (insp_path, insp_idx) = dock.tab_location("inspector").expect("primary inspector");
        // Ensure another tab is present in a separate group so we can confirm primary isn't focused.
        let (scene_path, _) = dock.tab_location("scene_view").expect("scene view");

        let id2 = dock.add_secondary_inspector(&scene_path).expect("inspector#2");
        assert_eq!(id2, "inspector#2");
        let (p2, i2) = dock.tab_location(&id2).unwrap();
        assert_eq!(p2, scene_path);
        assert_eq!(dock.get_tab(&p2, i2).unwrap().title, "Inspector 2");
        assert!(dock.get_tab(&p2, i2).unwrap().closable);
        assert!(dock.is_tab_active("inspector#2"));

        // Putting a secondary beside primary activates the new tab, NOT primary.
        let id3 = dock.add_secondary_inspector("").expect("inspector#3");
        assert_eq!(id3, "inspector#3");
        let (p3, i3) = dock.tab_location(&id3).unwrap();
        assert_eq!(p3, insp_path);
        assert_eq!(dock.get_tab(&p3, i3).unwrap().title, "Inspector 3");
        assert!(dock.is_tab_active("inspector#3"));
        assert!(!dock.is_tab_active("inspector"));
        assert_eq!(dock.get_tab(&insp_path, insp_idx).unwrap().id, "inspector");

        // Fourth slot works even when floating.
        let id4 = dock.add_secondary_inspector("missing").expect("inspector#4");
        assert_eq!(id4, "inspector#4");
        assert_eq!(dock.next_secondary_inspector_id(), None);
        assert_eq!(dock.add_secondary_inspector(&scene_path), None);

        // Closing inspector#2 allows reusing inspector#2 (lowest free slot).
        let (p2, i2) = dock.tab_location("inspector#2").unwrap();
        dock.close_tab(&p2, i2).expect("close inspector#2");
        assert_eq!(dock.next_secondary_inspector_id().as_deref(), Some("inspector#2"));
        let reused = dock.add_secondary_inspector(&scene_path).expect("reuse #2");
        assert_eq!(reused, "inspector#2");

        // Floating secondary inspector still occupies its slot.
        let (p2, i2) = dock.tab_location("inspector#2").unwrap();
        dock.float_existing_tab(&p2, i2, [20.0, 20.0], [320.0, 400.0]).expect("float #2");
        assert_eq!(dock.next_secondary_inspector_id(), None);
        assert_eq!(dock.add_secondary_inspector(&scene_path), None);
    }

    #[test]
    fn other_panels_remain_singleton_via_focus_or_open() {
        let mut dock = DockWorkspace::default();
        let before = dock.total_main_tabs();
        dock.focus_or_open_tab(DockTab::new("hierarchy", "Hierarchy", false), &["scene_view"]);
        dock.focus_or_open_tab(DockTab::new("console", "Console", false), &["project"]);
        assert_eq!(dock.total_main_tabs(), before);
        assert!(!is_inspector_tab_id("console"));
    }
}
