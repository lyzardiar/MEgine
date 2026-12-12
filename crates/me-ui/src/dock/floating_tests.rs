use super::*;

fn tab(id: &str) -> DockTab { DockTab::new(id, id, true) }

#[test]
fn redock_retains_all_groups_and_rejects_invalid_drop_without_detaching() {
    let mut dock = DockWorkspace::default();
    assert!(matches!(dock.main, DockNode::Split { .. }));
    let id = dock.detach_to_floating(tab("a"), [0.; 2], [500.; 2]).0;
    let path = format!("f{id}_r");
    dock.add_tab_to_group(&path, tab("b"));
    dock.add_tab_to_group(&path, tab("c"));
    dock.add_tab_to_group("r", tab("c"));
    assert_eq!(dock.total_main_tabs(), DockWorkspace::default().total_main_tabs());
    dock.activate_tab(&path, 1);
    dock.close_tab(&path, 0).unwrap();
    assert!(dock.is_tab_active("b"));
    assert_eq!(dock.get_tab(&path, 0), Some(tab("b")));
    for zone in [DockDropZone::Center, DockDropZone::TabInsert(1)] {
        dock.maximized = Some(tab("b"));
        assert!(!dock.dock_drop(&path, 0, "r", zone));
        assert_eq!(dock.get_tab(&path, 0), Some(tab("b")));
        assert_eq!(dock.maximized, Some(tab("b")));
    }
    assert!(dock.dock_drop(&path, 1, &path, DockDropZone::Bottom));
    let before = dock.total_main_tabs();
    assert!(dock.redock_window(id));
    assert!(dock.floating.is_empty());
    assert_eq!(dock.total_main_tabs(), before + 2);
    assert_eq!(dock.get_tab("r10", 0), Some(tab("b")));
    assert_eq!(dock.get_tab("r11", 0), Some(tab("c")));
    assert!(dock.maximized.is_none());
    assert!(!dock.redock_window(id));
}

#[test]
fn last_main_tab_cannot_move_to_float_and_create_a_duplicate_scene() {
    let mut dock = DockWorkspace::default();
    dock.main = DockNode::Tabs { tabs: vec![tab("scene_view")], active: 0 };
    let id = dock.detach_to_floating(tab("a"), [0.; 2], [400.; 2]).0;
    assert!(!dock.dock_drop("r", 0, &format!("f{id}_r"), DockDropZone::Center));
    assert_eq!(dock.get_tab("r", 0), Some(tab("scene_view")));
    assert!(dock.get_tab(&format!("f{id}_r"), 1).is_none());
}
