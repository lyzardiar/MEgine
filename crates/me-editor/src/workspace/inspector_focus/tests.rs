use super::*;
use crate::state::SettingsCategory;
use crate::theme_ext::pk;
use me_ui::{UiNodeId, UiRect, UiStyle};
use winit::keyboard::KeyCode;

fn rect(y: f32, height: f32) -> UiRect { UiRect { x: 12.0, y, width: 120.0, height } }

fn add(tree: &mut UiTree, parent: UiNodeId, name: &str, bounds: UiRect, button: bool) -> UiNodeId {
    let kind = if button { WidgetKind::Button { label: name.into(), hovered: false, pressed: false } } else { WidgetKind::Panel };
    let id = tree.spawn(name, kind, UiStyle::default());
    tree.add_child(parent, id);
    tree.get_mut(id).unwrap().computed_rect = bounds;
    id
}

#[test]
fn inspector_focus_keeps_off_pane_controls_stable_and_uses_first_named_rect() {
    let app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mut tree = UiTree::new();
    let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    let body = rect(32.0, 160.0);
    let inspector = add(&mut tree, root, "InspectorBody", body, false);
    let float = add(&mut tree, root, "FloatingWindow", rect(0.0, 300.0), false);
    add(&mut tree, float, "InspectorBody", rect(32.0, 72.0), false);
    add(&mut tree, inspector, "InspectorContent", rect(32.0, 200.0), false);
    add(&mut tree, inspector, "CanvasEdit_RectPosX", rect(60.0, 20.0), true);
    add(&mut tree, float, "CanvasEdit_RectPosY", rect(60.0, 20.0), true);
    add(&mut tree, float, "Input_Lighting2dIntensity@42", rect(80.0, 20.0), true);
    add(&mut tree, inspector, "FontImportBtn", rect(100.0, 20.0), true);
    let fold = add(&mut tree, inspector, "Fold_UiScrollbar", rect(160.0, 20.0), true);
    let well = add(&mut tree, fold, "Fold_UiScrollbar::well", rect(160.0, 20.0), false);
    let duplicate = add(&mut tree, float, "Fold_UiScrollbar", rect(160.0, 20.0), true);
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_controls.focus = Some("Fold_UiScrollbar".into());
    register(&mut tree, &app, &state);

    let order = state.canvas_tab_order.borrow();
    assert_eq!(order.0, body);
    assert_eq!(order.1.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["RectPosX", "RectPosY", "Fold_UiScrollbar", "Fold_UiScrollbar"]);
    assert_eq!(tree.get(well).unwrap().style.border_color, pk::HI);
    assert_ne!(tree.get(duplicate).unwrap().style.border_color, pk::HI);
    assert_eq!(state.scroll_max.get()[3], 56.0);
    assert_eq!(state.font_ui.viewport.get(), Some(body));
    assert_eq!(state.font_ui.focus_order.borrow()[0].0, "FontImportBtn");
}

#[test]
fn inspector_focus_keeps_physics_settings_tab_order_and_refreshes_font_viewport() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mut tree = UiTree::new();
    let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    add(&mut tree, root, "InspectorBody", rect(32.0, 160.0), false);
    let bounds = rect(60.0, 84.0);
    let pane = add(&mut tree, root, "SettingsPane", bounds, false);
    add(&mut tree, pane, "CanvasEdit_P2_Gravity_0", rect(72.0, 16.0), true);
    add(&mut tree, pane, "P2ZeroGravity", rect(92.0, 16.0), true);
    add(&mut tree, pane, "CanvasEdit_RectPosX", rect(112.0, 16.0), true);
    let content = add(&mut tree, pane, "FontSettingsContent", rect(60.0, 100.0), false);
    add(&mut tree, content, "ProjFontAdd", rect(72.0, 16.0), true);

    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::Physics;
    register(&mut tree, &app, &state);
    {
        let order = state.canvas_tab_order.borrow();
        assert_eq!((order.0, order.1.len(), order.1[0].0.as_str()), (bounds, 1, "P2_Gravity_0"));
    }
    assert!(state.font_ui.focus_order.borrow().is_empty());
    assert!(crate::physics_2d::navigate_focus(KeyCode::Tab, true, &mut state, &mut app));
    assert_eq!(state.physics_ui.keyboard_target.as_deref(), Some("P2ZeroGravity"));
    assert!(crate::physics_2d::navigate_focus(KeyCode::Tab, false, &mut state, &mut app));
    assert_eq!(state.physics_ui.keyboard_target.as_deref(), Some("CanvasEdit_P2_Gravity_0"));

    state.settings_category = SettingsCategory::TextFonts;
    register(&mut tree, &app, &state);
    assert_eq!(state.font_ui.focus_order.borrow()[0].0, "ProjFontAdd");
    assert_eq!(state.font_ui.viewport.get(), Some(bounds));
    assert_eq!(state.font_settings.scroll_max.get(), 39.0);

    state.active_modal = ActiveModal::None;
    tree = UiTree::new();
    let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    add(&mut tree, root, "InspectorBody", rect(32.0, 160.0), false);
    register(&mut tree, &app, &state);
    assert!(state.canvas_tab_order.borrow().1.is_empty());
    assert!(state.font_ui.focus_order.borrow().is_empty());
    assert_eq!(state.font_ui.viewport.get(), Some(rect(32.0, 160.0)));
}
