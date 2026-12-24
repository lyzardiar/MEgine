//! Inspector fields and diagnostics for authored Canvas focus navigation.
use crate::canvas_binding_ui::{property_row, root_toggle, wrapped_label, SEND};
use crate::canvas_nav_actions::{self as nav, DIRECTIONS, Direction, FIRST, FOLD, MODE};
use crate::insp_widgets::{checkbox_box, compact_inspector_section, component_header, inspector_available_width, picker_field, section_body};
use crate::inspector_2d::{action, label};
use crate::kit;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasEntityBinding, NavigationMode as Mode, RuntimeCanvasEntityBinding as Binding, UiCanvas, UiNavigation};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const FIRST_PING: &str = "CanvasPingFirstSelectedBtn";
const FIRST_CLEAR: &str = "CanvasClearFirstSelectedBtn";
const FIRST_ACTIONS: &str = "CanvasFirstSelectedActions";

pub(crate) fn canvas(tree: &mut UiTree, state: &EditorState, app: &App, body: UiNodeId, owner: Entity, canvas: UiCanvas) {
    root_toggle(tree, body, SEND, Some(canvas.send_navigation_events), true);
    let issue = nav::first_issue(app, owner, canvas.first_selected);
    binding_row(tree, state, app, body, owner, canvas.first_selected, None, issue.is_none());
    let width = wrap_width(tree, body);
    if !canvas.send_navigation_events {
        wrapped_label(tree, body, "CanvasNavDisabledHint", "Keyboard & gamepad navigation muted on this Canvas; mouse click & text typing stay active.", pk::MUTED, width);
    }
    if canvas.first_selected == Binding::Unassigned { return; }
    let id = "CanvasFocusDiagBanner";
    let world = &app.world;
    if let Some((reason, missing)) = issue {
        let color = if missing { pk::ERR } else { pk::WARN };
        let panel = banner(tree, body, id, color);
        let caption = if let CanvasEntityBinding::Missing(id) = canvas.first_selected.status(world) {
            format!("⊗ FocusFirstSelectedInvalid — Entity #{id} {reason}.")
        } else {
            format!("⚠ '{}' {reason}; skipped on Play.", nav::target_label(world, canvas.first_selected.resolve(world).unwrap()))
        };
        wrapped_label(tree, panel, &format!("{id}::help"), &caption, color, width - 10.0);
        if missing { action(tree, state, panel, "CanvasBindFirstFocusableBtn", "Bind First Focusable"); }
        let buttons = actions(tree, panel, FIRST_ACTIONS);
        if !missing { action_min(tree, state, buttons, FIRST_PING, "Select"); }
        action_min(tree, state, buttons, FIRST_CLEAR, "Clear");
    } else if let Some(target) = canvas.first_selected.resolve(world) {
        let panel = banner(tree, body, id, pk::OK);
        let caption = format!("✓ Default focus -> '{}'", nav::target_label(world, target));
        wrapped_label(tree, panel, &format!("{id}::ok"), &caption, pk::OK, width - 10.0);
    }
}

pub(crate) fn implicit(tree: &mut UiTree, state: &EditorState, body: UiNodeId, world: &World, entity: Entity) {
    let nav = world.get::<UiNavigation>(entity);
    let width = inspector_available_width(tree, body);
    compact_inspector_section(tree, body, width);
    let row = tree.spawn("UiNavImplicitRow", WidgetKind::Panel, UiStyle {
        direction: if width < 310.0 { FlexDir::Column } else { FlexDir::Row }, gap: 4.0,
        align_items: Some(if width < 310.0 { Align::Start } else { Align::Center }), flex_shrink: 0.0, ..Default::default()
    });
    if let Some(nav) = nav {
        let wrap = wrap_width(tree, body);
        wrapped_label(tree, row, "UiNavImplicitRow::lbl", &format!("Navigation: {:?} (Configured below)", nav.mode), pk::MUTED, wrap);
    } else {
        label(tree, row, "UiNavImplicitRow::lbl", "Navigation: Automatic (Implicit)", pk::MUTED);
        action(tree, state, row, "UiNavCustomizeBtn", "Customize");
    }
    tree.add_child(body, row);
}

pub(crate) fn navigation(tree: &mut UiTree, state: &EditorState, app: &App, parent: UiNodeId, owner: Entity) {
    let Some(&navigation) = app.world.get::<UiNavigation>(owner) else { return };
    let open = !state.canvas_fields_folded.contains(FOLD);
    component_header(tree, state, parent, FOLD, Some((ic::COMPASS, pk::IC_CANVAS)), "UI Navigation", open, Some(("CompMenu_UiNavigation", ic::MORE_VERTICAL)));
    if !open { return; }
    let body = section_body(tree, "Fold_UiNavigationBody");
    tree.add_child(parent, body);
    let row = property_row(tree, body, "UiNavModeRow", "Mode");
    let picker = picker_field(tree, state, MODE, None, &format!("{:?}", navigation.mode), picker_open(state, MODE));
    tree.add_child(row, picker);
    match navigation.mode {
        Mode::Horizontal | Mode::Vertical => toggle(tree, body, "UiNavWrapToggle", "Wrap Around", navigation.wrap_around),
        Mode::Explicit => for dir in DIRECTIONS { binding_row(tree, state, app, body, owner, dir.binding(navigation), Some(dir), true); },
        Mode::None => {
            let width = wrap_width(tree, body);
            wrapped_label(tree, body, "UiNavNoneHint", "Excluded from keyboard & gamepad focus; direct mouse click remains active.", pk::MUTED, width);
        }
        Mode::Automatic => {}
    }
    if navigation.mode != Mode::None {
        toggle(tree, body, "UiNavVisualizeToggle", "Visualize Flow in Scene", state.canvas_nav.visualize);
    }
    diagnostics(tree, state, app, body, owner, navigation);
}

pub(crate) fn toggle(tree: &mut UiTree, body: UiNodeId, id: &str, text: &str, checked: bool) {
    let row = kit::row(tree, format!("{id}Row"), 24.0, 6.0, [0.0; 2]);
    let checkbox = checkbox_box(tree, id, checked);
    let caption = kit::text_grow(tree, format!("{id}Row::lbl"), text, 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(row, checkbox);
    tree.add_child(row, caption);
    tree.add_child(body, row);
}

fn picker_open(state: &EditorState, id: &str) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id)
}

fn actions(tree: &mut UiTree, body: UiNodeId, id: &str) -> UiNodeId {
    let row = kit::row(tree, id, 24.0, 4.0, [0.0; 2]);
    tree.add_child(body, row);
    row
}

fn action_min(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, caption: &str) {
    let button = kit::text_btn(tree, state, id, None, caption, false, 24.0, false, false, pk::TEXT);
    let style = tree.get(button).unwrap().style;
    tree.set_style(button, UiStyle { width: Some(style.width.unwrap_or(48.0).max(48.0)), flex_shrink: 0.0, ..style });
    tree.add_child(row, button);
}

fn binding_row(tree: &mut UiTree, state: &EditorState, app: &App, body: UiNodeId, owner: Entity, binding: Binding, dir: Option<Direction>, show_actions: bool) {
    let world = &app.world;
    let id = dir.map_or(FIRST, |d| d.picker);
    let title = dir.map_or_else(|| "First Selected".into(), |d| format!("Select On {}", d.name));
    let width = inspector_available_width(tree, body);
    let target = binding.resolve(world);
    let bound = binding != Binding::Unassigned && show_actions;
    let row = property_row(tree, body, &format!("{id}Row"), &title);
    let pad = tree.get(body).unwrap().style.pad.unwrap_or_default();
    let content = width - pad[0] - pad[2];
    let row_node = tree.get(row).unwrap();
    let gap = row_node.style.gap;
    let label = (width >= 260.0).then(|| row_node.children[0]);
    let side_width = if dir.is_some() { 24.0 + gap } else { 0.0 };
    let label_width = if let Some(label) = label {
        let style = tree.get(label).unwrap().style;
        let width = (content * 0.38).min(content - 140.0 - side_width - gap);
        tree.set_style(label, UiStyle { width: Some(width), flex_shrink: 0.0, ..style });
        width + gap
    } else { 0.0 };
    let button_width = |text| (18.0 + kit::measure(text, 12.0, FontKind::Sans)).max(48.0) + gap;
    let buttons_width = if bound {
        button_width(if dir.is_some() { "✕" } else { "Unbind" }) + if target.is_some() { button_width("Select") } else { 0.0 }
    } else { 0.0 };
    let split_actions = width < 260.0 || content - side_width - label_width - buttons_width < 140.0;
    let pick_width = content - side_width - label_width - if split_actions { 0.0 } else { buttons_width };
    let (lead, caption) = match binding.status(world) {
        CanvasEntityBinding::Unassigned => (None, if dir.is_some() { "None (Locked)".into() } else { "None (Lazy Wake)".into() }),
        CanvasEntityBinding::Missing(id) => (Some((ic::CIRCLE_X, pk::ERR)), format!("Missing (#{id})")),
        CanvasEntityBinding::Entity(id) => {
            let suffix = format!(" (#{id})");
            let entity_name = nav::name(world, target.unwrap());
            (Some((ic::LOCATE_FIXED, pk::IC_CANVAS)), fit_name(entity_name, &suffix, pick_width - 54.0))
        }
    };
    let picker = picker_field(tree, state, id, lead, &caption, picker_open(state, id));
    let drop = state.hier_drag_entity.filter(|_| state.canvas_nav.drop_slot == Some(id)).map(|target| nav::validate(app, owner, id, target));
    let border = match drop {
        Some(Ok(())) => Some(pk::OK), Some(Err(_)) => Some(pk::ERR),
        None if matches!(binding.status(world), CanvasEntityBinding::Missing(_)) => Some(pk::ERR),
        None => None,
    };
    let style = tree.get(picker).unwrap().style;
    tree.set_style(picker, UiStyle { clip_children: true, border_color: border.unwrap_or(style.border_color), ..style });
    tree.add_child(row, picker);
    if let Some(dir) = dir {
        let active = nav::active_pick(state, world).is_some_and(|pick| pick.direction.axis == dir.axis);
        let scene = kit::icon_btn(tree, state, dir.scene, ic::CROSSHAIR, 24.0, 14.0, active, if active { pk::PINK } else { pk::TEXT });
        let style = tree.get(scene).unwrap().style;
        tree.set_style(scene, UiStyle { flex_shrink: 0.0, border_width: if active { 1.0 } else { style.border_width }, border_color: if active { pk::PINK } else { style.border_color }, ..style });
        tree.add_child(row, scene);
    }
    if bound {
        let buttons = if split_actions { actions(tree, body, dir.map_or(FIRST_ACTIONS, |d| d.actions)) } else { row };
        if target.is_some() { action_min(tree, state, buttons, dir.map_or(FIRST_PING, |d| d.ping), "Select"); }
        action_min(tree, state, buttons, dir.map_or(FIRST_CLEAR, |d| d.clear), if dir.is_some() { "✕" } else { "Unbind" });
    }
}

fn fit_name(name: &str, suffix: &str, width: f32) -> String {
    let full = format!("{name}{suffix}");
    if kit::measure(&full, 12.0, FontKind::Sans) <= width { return full; }
    // Keep both ends of a long name and always retain the stable ID.
    let chars: Vec<_> = name.chars().collect();
    for len in (0..chars.len()).rev() {
        let first: String = chars.iter().take(len.div_ceil(2)).collect();
        let last: String = chars[chars.len() - len / 2..].iter().collect();
        let shortened = format!("{first}…{last}{suffix}");
        if len == 0 || kit::measure(&shortened, 12.0, FontKind::Sans) <= width { return shortened; }
    }
    suffix.into()
}

fn wrap_width(tree: &UiTree, body: UiNodeId) -> f32 {
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    (inspector_available_width(tree, body) - left - right - 2.0).max(120.0)
}

fn banner(tree: &mut UiTree, body: UiNodeId, id: &str, color: [f32; 4]) -> UiNodeId {
    let panel = tree.spawn(id, WidgetKind::Panel, UiStyle {
        gap: 4.0, padding: 5.0, border_width: 1.0, border_color: color, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(body, panel);
    panel
}

fn diagnostics(tree: &mut UiTree, state: &EditorState, app: &App, body: UiNodeId, owner: Entity, navigation: UiNavigation) {
    let id = "UiNavDiagBanner";
    let mut messages = Vec::new();
    let mut missing = false;
    if navigation.mode == Mode::Explicit {
        for dir in DIRECTIONS {
            let binding = dir.binding(navigation);
            match binding.status(&app.world) {
                CanvasEntityBinding::Unassigned => {}
                CanvasEntityBinding::Missing(target) => {
                    missing = true;
                    messages.push((pk::ERR, format!("⊗ Select On {} target #{target} was deleted. Direction locks on self.", dir.name)));
                }
                CanvasEntityBinding::Entity(_) => {
                    let target = binding.resolve(&app.world).unwrap();
                    let reason = nav::validate(app, owner, dir.picker, target).err()
                        .or_else(|| nav::activity(app, target).map(|(_, reason)| reason)).or_else(|| nav::unavailable(app, target));
                    if let Some(reason) = reason {
                        messages.push((pk::WARN, format!("⚠ Select On {} — {}: {reason}", dir.name, nav::target_label(&app.world, target))));
                    }
                }
            }
        }
    } else if navigation.mode == Mode::None && app.world.archetypes().iter().flat_map(|a| a.entities()).any(|e| {
        e.id() != owner && app.world.get::<UiNavigation>(e.id()).is_some_and(|nav| nav.mode == Mode::Explicit
            && DIRECTIONS.into_iter().any(|dir| dir.binding(*nav).resolve(&app.world) == Some(owner)))
    }) {
        messages.push((pk::WARN, "⚠ An explicit navigation slot references this control. Its direction locks while Navigation Mode is None.".into()));
    }
    if messages.is_empty() { return; }
    let width = wrap_width(tree, body) - 10.0;
    let panel = banner(tree, body, id, if missing { pk::ERR } else { pk::WARN });
    if missing { label(tree, panel, "UiNavDiagBanner::err", "FocusExplicitTargetMissing", pk::ERR); }
    for (index, (color, message)) in messages.into_iter().enumerate() {
        wrapped_label(tree, panel, &format!("{id}::help_{index}"), &message, color, width);
    }
    if missing { action(tree, state, panel, "UiNavClearMissingBtn", "Clear Missing Slots"); }
}

pub(crate) fn badge(app: &App, entity: Entity) -> Option<(&'static str, [f32; 4])> {
    let world = &app.world;
    if let Some(canvas) = world.get::<UiCanvas>(entity) && let Some((_, missing)) = nav::first_issue(app, entity, canvas.first_selected) {
        return Some(("!First", if missing { pk::ERR } else { pk::WARN }));
    }
    let navigation = *world.get::<UiNavigation>(entity)?;
    if navigation.mode == Mode::None { return Some(("NoNav", pk::MUTED)); }
    if navigation.mode == Mode::Explicit && DIRECTIONS.into_iter().any(|dir| matches!(dir.binding(navigation).status(world), CanvasEntityBinding::Missing(_))) {
        return Some(("!Nav", pk::ERR));
    }
    None
}
