use super::{super::{ClientStatus, DebugService, command, paused_click, tests::{Fixture, site}}, JUMP, REMOVE};
use crate::{controls_ctx::hover_name, workspace::{build_editor_ui_tree, find_rect}};
use me_ui::{Theme, UiTree, WidgetKind};
use std::{cell::RefCell, fs, rc::Rc};

#[derive(Default)]
struct Service { points: RefCell<Vec<(String, Vec<u32>)>> }

impl DebugService for Rc<Service> {
    fn port(&self) -> u16 { 9229 }
    fn status(&self) -> ClientStatus { ClientStatus { attached: true, breakpoints: 2, ..ClientStatus::default() } }
    fn set_local_breakpoints(&self, path: String, lines: Vec<u32>) { self.points.borrow_mut().push((path, lines)); }
    fn detach(&self) { panic!("Local breakpoint removal must leave the DAP client attached"); }
}

fn hit(tree: &UiTree, name: &str) -> String {
    let rect = find_rect(tree, name).unwrap_or_else(|| panic!("Missing {name}"));
    let target = hover_name(tree, rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    assert_eq!(target, name);
    target
}

fn text<'a>(tree: &'a UiTree, name: &str) -> &'a str {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == name => Some(text.as_str()),
        _ => None,
    }).unwrap()
}

#[test]
fn native_breakpoint_list_navigates_pages_and_removes_only_local_points() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let mut app = crate::build_editor_shell_app(true);
    let theme = Theme::default();
    let service = Rc::new(Service::default());
    state.code.debugger.service = Some(Box::new(service.clone()));
    state.code.debugger.native = true;
    assert!(command(&mut state, "StatusDebugPill"));
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 1280.0, 720.0);
    assert!(command(&mut state, &hit(&tree, "DbgShowBreakpoints")));
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 1280.0, 720.0);
    assert_eq!(text(&tree, "DbgBreakpointsEmpty"), "No editor breakpoints");

    let (first, second) = ("assets/A.ts", "assets/nested/B.ts");
    let code = "// line\n".repeat(10);
    fs::create_dir(fixture.0.join("assets/nested")).unwrap();
    for (path, lines) in [(second, &[7, 3][..]), (first, &[10, 6, 4, 5, 3, 2][..])] {
        fs::write(fixture.0.join(path), &code).unwrap();
        for &line in lines { assert!(state.code.debugger.toggle_breakpoint(&fixture.0, path, line, false).starts_with("Breakpoint set")); }
    }
    crate::code_editor::open(&mut state, &fixture.0.join(second));
    crate::code_editor::insert(&mut state, "unsaved ");
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 1280.0, 720.0);
    let (first_jump, last_jump) = (format!("{JUMP}2/{first}"), format!("{JUMP}10/{first}"));
    assert!(find_rect(&tree, &first_jump).unwrap().y < find_rect(&tree, &last_jump).unwrap().y);
    assert!(command(&mut state, &hit(&tree, &first_jump)));
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 1280.0, 720.0);
    assert_eq!(text(&tree, "CodeStatus::position"), "Ln 2, Col 1");

    let paused = site();
    state.code.debugger.paused = Some(paused.clone());
    state.code.debugger.inspection.open = true;
    paused_click(&mut state, "DbgBreakpointBack", false);
    let (width, height) = (264.0, 215.0);
    let tree = build_editor_ui_tree(&theme, &mut app, &state, width, height);
    paused_click(&mut state, &hit(&tree, "DbgShowBreakpoints"), false);
    let tree = build_editor_ui_tree(&theme, &mut app, &state, width, height);
    let panel = find_rect(&tree, "OpenMenu::ScriptDebugPopover").unwrap();
    assert!(panel.x >= 4.0 && panel.y >= 4.0 && panel.x + panel.width <= width && panel.y + panel.height < height);
    let next = tree.iter().find_map(|(_, node)| node.name.starts_with("DbgBreakpointNext_").then_some(node.name.as_str())).unwrap();
    paused_click(&mut state, &hit(&tree, next), false);
    let tree = build_editor_ui_tree(&theme, &mut app, &state, width, height);
    paused_click(&mut state, &hit(&tree, &format!("{JUMP}3/{second}")), false);
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 1280.0, 720.0);
    assert_eq!(text(&tree, "CodeStatus::message"), "Save or reload the source to jump to its saved location");
    assert!(tree.iter().any(|(_, node)| node.accessible_label.as_deref() == Some("assets/nested/B.ts (unsaved)")));
    assert_eq!(fs::read_to_string(fixture.0.join(second)).unwrap(), code);

    service.points.borrow_mut().clear();
    paused_click(&mut state, &hit(&tree, &format!("{REMOVE}3/{second}")), false);
    fs::remove_file(fixture.0.join(second)).unwrap();
    let tree = build_editor_ui_tree(&theme, &mut app, &state, width, height);
    paused_click(&mut state, &hit(&tree, &format!("{REMOVE}7/{second}")), false);
    assert_eq!(*service.points.borrow(), vec![(second.into(), vec![7]), (second.into(), vec![])]);
    assert!(state.code.debugger.local_breakpoint(first, 2).is_some());
    assert!(state.code.debugger.local_breakpoint(second, 7).is_none());
    assert_eq!(state.code.debugger.paused.as_ref(), Some(&paused));
    assert_eq!(state.code.debugger.action, None);
    assert_eq!(state.code.debugger.client().breakpoints, 2);
    paused_click(&mut state, "DbgBreakpointBack", false);
    let tree = build_editor_ui_tree(&theme, &mut app, &state, width, height);
    assert!(find_rect(&tree, "DbgLocalsTitle").is_some());
}
