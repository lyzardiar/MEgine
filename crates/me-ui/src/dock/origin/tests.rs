use super::*;

fn tab(id: &str) -> DockTab {
    DockTab::new(id, id, id != "scene_view")
}

fn group(ids: &[&str]) -> DockNode {
    DockNode::Tabs {
        tabs: ids.iter().map(|id| tab(id)).collect(),
        active: 0,
    }
}

fn split(axis: SplitAxis, ratio: f32, first: DockNode, second: DockNode) -> DockNode {
    DockNode::Split {
        axis,
        ratio,
        first: Box::new(first),
        second: Box::new(second),
    }
}

fn detach(dock: &mut DockWorkspace, path: &str, index: usize) -> u64 {
    dock.float_existing_tab(path, index, [-20.0, 50.0], [480.0, 360.0])
        .unwrap()
        .0
}

fn assert_location(dock: &DockWorkspace, id: &str, path: &str, index: usize) {
    assert_eq!(dock.tab_location(id), Some((path.to_owned(), index)));
}

#[test]
fn native_close_restores_tab_order_when_a_source_group_has_changed_path() {
    let mut dock = DockWorkspace::default();
    dock.main = split(
        SplitAxis::Horizontal,
        0.3,
        group(&["other"]),
        group(&["scene_view", "project", "console"]),
    );
    let wid = detach(&mut dock, "r1", 1);
    assert_location(&dock, "project", &format!("f{wid}_r"), 0);
    assert!(dock.close_tab("r0", 0).is_some());
    assert_location(&dock, "scene_view", "r", 0);
    assert!(dock.redock_native_window(wid));
    assert!(!dock.redock_native_window(wid));
    assert_location(&dock, "project", "r", 1);
    assert_location(&dock, "console", "r", 2);
    assert!(dock.is_tab_active("project"));
    assert_eq!(dock.total_main_tabs(), 3);
    assert!(dock.floating.is_empty());
}

#[test]
fn native_close_recreates_a_collapsed_split_at_its_original_ratio() {
    let mut dock = DockWorkspace::default();
    let original_ratio = dock.get_split_ratio("r0").unwrap();
    let total = dock.total_main_tabs();
    let wid = detach(&mut dock, "r00", 0);
    assert_location(&dock, "scene_view", "r00", 0);
    assert!(dock.redock_native_window(wid));
    assert_location(&dock, "hierarchy", "r00", 0);
    assert_location(&dock, "scene_view", "r010", 0);
    assert_eq!(dock.get_split_ratio("r0"), Some(original_ratio));
    assert_eq!(dock.total_main_tabs(), total);
}

#[test]
fn native_close_restores_a_group_detached_one_tab_at_a_time_in_any_order() {
    let mut dock = DockWorkspace::default();
    dock.main = split(
        SplitAxis::Vertical,
        0.4,
        group(&["a", "b", "c"]),
        group(&["scene_view"]),
    );
    let a = detach(&mut dock, "r0", 0);
    let b = detach(&mut dock, "r0", 0);
    let c = detach(&mut dock, "r0", 0);
    assert!(!dock.can_detach_tab("r", 0));
    assert_location(&dock, "scene_view", "r", 0);

    for wid in [b, c, a] {
        assert!(dock.redock_native_window(wid));
    }
    for (index, id) in ["a", "b", "c"].into_iter().enumerate() {
        assert_location(&dock, id, "r0", index);
    }
    assert_eq!(dock.get_split_ratio("r"), Some(0.4));
    assert_location(&dock, "scene_view", "r1", 0);
    assert_eq!(dock.total_main_tabs(), 4);
    assert!(dock.floating.is_empty());
}

#[test]
fn native_close_preserves_origins_across_floating_to_floating_moves() {
    let mut dock = DockWorkspace::default();
    let aux = dock.detach_to_floating(tab("aux"), [0.0; 2], [500.0; 2]).0;
    let path = format!("f{aux}_r");
    assert!(dock.dock_drop("r011", 2, &path, DockDropZone::Center));
    let separate = detach(&mut dock, &path, 1);
    assert!(dock.redock_native_window(separate));
    assert_location(&dock, "profiler", "r011", 2);
    assert_location(&dock, "aux", &path, 0);
    let total = dock.total_main_tabs();
    assert!(dock.redock_native_window(aux));
    assert_location(&dock, "aux", "r1", 0);
    assert_eq!(dock.total_main_tabs(), total + 1);
}

#[test]
fn native_close_of_a_complex_window_preserves_its_inner_split_and_all_panels() {
    let mut dock = DockWorkspace::default();
    let wid = detach(&mut dock, "r010", 0);
    let path = format!("f{wid}_r");
    assert!(!dock.can_close_window(wid));
    dock.add_tab_to_group(&path, tab("aux"));
    assert!(dock.dock_drop(&path, 1, &path, DockDropZone::Bottom));
    let total = dock.total_main_tabs();
    assert!(dock.redock_native_window(wid));
    assert_location(&dock, "scene_view", "r10", 0);
    assert_location(&dock, "aux", "r11", 0);
    assert_eq!(dock.total_main_tabs(), total + 2);
    assert!(dock.floating.is_empty());
}
