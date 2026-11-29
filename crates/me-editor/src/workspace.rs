//! Pure-Rust native `me-editor` workspace layout built 100% on `me-ui` (`DockWorkspace` + `UiTree` + AccessKit).

use me_ui::{DockWorkspace, FlexDir, Theme, UiRect, UiStyle, UiTree, WidgetKind};

/// Build the full docked IDE `UiTree` (TopBar + Hierarchy + Scene/Game/MaterialPreview Viewports + Inspector + Copilot + Assets/Console/Profiler).
pub fn build_editor_ui_tree(dock: &DockWorkspace, theme: &Theme, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn(
        "EditorRoot",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(width),
            height: Some(height),
            padding: 6.0,
            gap: 6.0,
            fill_color: theme.bg_canvas,
            ..Default::default()
        },
    );
    let topbar = tree.spawn(
        "TopToolbar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some((width - 12.0).max(64.0)),
            height: Some(36.0),
            padding: 6.0,
            gap: 8.0,
            corner_radius: theme.corner_radius,
            border_width: 1.0,
            fill_color: theme.bg_panel,
            border_color: theme.border,
            ..Default::default()
        },
    );
    for (name, label) in [
        ("PlayButton", "Play"),
        ("StopButton", "Stop"),
        ("UndoButton", "Undo (Ctrl+Z)"),
        ("RedoButton", "Redo"),
        ("CopilotButton", "AI Copilot"),
    ] {
        let btn = tree.spawn(
            name,
            WidgetKind::Button {
                label: label.into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(96.0),
                height: Some(24.0),
                corner_radius: 5.0,
                border_width: 1.0,
                fill_color: theme.bg_surface,
                border_color: theme.border,
                ..Default::default()
            },
        );
        tree.add_child(topbar, btn);
    }
    tree.add_child(root, topbar);

    let body_h = (height - 54.0).max(64.0);
    let body_w = (width - 12.0).max(64.0);
    let body = tree.spawn(
        "DockBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(body_w),
            height: Some(body_h),
            gap: 6.0,
            ..Default::default()
        },
    );
    let panels = dock.resolve_rects(UiRect {
        x: 0.0,
        y: 0.0,
        width: body_w,
        height: body_h,
    });
    for (panel_id, rect) in panels {
        let kind = match panel_id.as_str() {
            "scene_view" => WidgetKind::ViewportSlot {
                view_id: 0,
                title: "Scene".into(),
            },
            "game_view" => WidgetKind::ViewportSlot {
                view_id: 1,
                title: "Game".into(),
            },
            "material_preview" => WidgetKind::ViewportSlot {
                view_id: 2,
                title: "Material".into(),
            },
            _ => WidgetKind::Panel,
        };
        let p = tree.spawn(
            panel_id,
            kind,
            UiStyle {
                width: Some(rect.width),
                height: Some(rect.height),
                corner_radius: theme.corner_radius,
                border_width: 1.0,
                shadow_blur: 6.0,
                fill_color: theme.bg_panel,
                border_color: theme.border,
                clip_children: true,
                ..Default::default()
            },
        );
        tree.add_child(body, p);
    }
    tree.add_child(root, body);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}
