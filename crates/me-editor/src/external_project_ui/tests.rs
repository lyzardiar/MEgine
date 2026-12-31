use super::*;
use crate::external_projects::cocos::Asset;

fn asset(path: &str, directory: bool) -> Asset {
    Asset { id: path.into(), path: path.into(), kind: "".into(), directory, uuid: None }
}

#[test]
fn idle_preview_waits_for_input_but_keeps_pending_work_and_surface_retries_alive() {
    let mut ui = State::with_registry(Registry::memory());
    assert!(!ui.pending_redraw(true));
    assert!(ui.pending_redraw(false));
    assert!(ui.pending_redraw(false));
    assert!(!ui.pending_redraw(false));
    let (_tx, rx) = mpsc::channel();
    ui.preview.receiver = Some(rx);
    assert!(ui.pending_redraw(true));
    ui.preview.receiver = None;
    ui.effect = Some(Effect::Paste);
    assert!(ui.pending_redraw(true));
    ui.effect = None;
    assert!(!ui.pending_redraw(true));
    assert!(ui.pending_redraw(false));
}

#[test]
fn project_tree_resorts_once_and_updates_expansion_and_search() {
    let assets = [asset("assets/Zebra.scene", false), asset("assets/Levels/intro.prefab", false),
        asset("assets/Levels", true), asset("assets/Alpha.scene", false)];
    let mut tree = AssetTree::new(&assets);
    let mut open = BTreeSet::from(["assets".into()]);
    tree.update_rows(&assets, &open);
    assert_eq!(tree.rows, [(2, 0), (3, 0), (0, 0)]);
    open.insert("assets/Levels".into());
    tree.update_rows(&assets, &open);
    assert_eq!(tree.rows, [(2, 0), (1, 1), (3, 0), (0, 0)]);
    tree.search(&assets, "INTRO.PREFAB");
    assert_eq!(tree.search_rows, [(1, 0)]);
    open.clear();
    tree.update_rows(&assets, &open);
    assert!(tree.rows.is_empty());
    assert_eq!(tree.search_rows, [(1, 0)]);
}

#[test]
fn project_scroll_clamps_and_immediately_reverses() {
    let window = ScrollWindow { total: 9800, start: 9780, count: 20 };
    assert_eq!(window.step(36), 9780);
    assert_eq!(window.step(-3), 9777);
    assert_eq!(window.step(-9800), 0);
    let small = ScrollWindow { total: 3, start: 0, count: 12 };
    assert_eq!(small.step(36), 0);
}
