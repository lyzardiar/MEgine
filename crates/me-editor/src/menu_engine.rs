//! Multi-level cascading popover menu engine (`MenuEntry::Submenu` with `▸` chevron, hover-to-open,
//! and automatic left/right/up/down viewport edge flipping).

pub(crate) mod navigation;
pub(crate) mod native;

use crate::kit::{fixed, hline, icon, measure, text, text_grow};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

#[derive(Clone)]
pub enum MenuEntry {
    Item {
        id: String,
        icon: Option<char>,
        label: String,
        shortcut: String,
        enabled: bool,
        checked: bool,
    },
    Submenu {
        id: String,
        icon: Option<char>,
        label: String,
        enabled: bool,
        children: Vec<MenuEntry>,
    },
    Separator,
}

pub fn item(id: impl Into<String>, icon: Option<char>, label: impl Into<String>, shortcut: impl Into<String>) -> MenuEntry {
    MenuEntry::Item {
        id: id.into(),
        icon,
        label: label.into(),
        shortcut: shortcut.into(),
        enabled: true,
        checked: false,
    }
}

pub fn item_ex(
    id: impl Into<String>,
    icon: Option<char>,
    label: impl Into<String>,
    shortcut: impl Into<String>,
    enabled: bool,
    checked: bool,
) -> MenuEntry {
    MenuEntry::Item {
        id: id.into(),
        icon,
        label: label.into(),
        shortcut: shortcut.into(),
        enabled,
        checked,
    }
}

pub fn submenu(
    id: impl Into<String>,
    icon: Option<char>,
    label: impl Into<String>,
    children: Vec<MenuEntry>,
) -> MenuEntry {
    MenuEntry::Submenu {
        id: id.into(),
        icon,
        label: label.into(),
        enabled: !children.is_empty(),
        children,
    }
}

const MENU_ROW_H: f32 = 22.0;

fn measure_menu_box(entries: &[MenuEntry]) -> (f32, f32) {
    let mut w = 184.0f32;
    let mut h = 8.0f32;
    for e in entries {
        match e {
            MenuEntry::Item { label, shortcut, .. } => {
                let sw = if shortcut.is_empty() { 0.0 } else { 24.0 + measure(shortcut, 11.0, FontKind::Sans) };
                w = w.max(44.0 + measure(label, 12.0, FontKind::Sans) + sw + 14.0);
                h += MENU_ROW_H;
            }
            MenuEntry::Submenu { label, .. } => {
                w = w.max(44.0 + measure(label, 12.0, FontKind::Sans) + 28.0);
                h += MENU_ROW_H;
            }
            MenuEntry::Separator => h += 9.0,
        }
    }
    (w, h)
}

pub(crate) fn wheel_main_menu(tree: &UiTree, state: &mut EditorState, cursor: [f32; 2], delta: f32) -> bool {
    if state.open_menu == crate::state::OpenMenu::None {
        return false;
    }
    if (crate::component_search::active(state.open_menu)
        && !(state.open_menu == crate::state::OpenMenu::AddComponent
            && !crate::component_search::filtering(&state.component_search)))
        || crate::inspector_skin2d::swap::is_open(state)
        || crate::inspector_particle_2d::ring_menu_open(state)
    {
        return false;
    }
    let Some(card_id) = crate::controls_ctx::region_at(
        tree,
        cursor[0],
        cursor[1],
        &["ActivePopoverMenu", "ActiveSubPopoverMenu", "ActiveNestedPopoverMenu"],
    ) else {
        return false;
    };
    if card_id != "ActivePopoverMenu" {
        return true;
    }
    if state.open_menu == crate::state::OpenMenu::AddComponent {
        crate::component_search::wheel_no_app(state, delta);
        return true;
    }
    if state.menu_navigation.main_scroll_stale.replace(false)
        || state.menu_navigation.last_menu.get() != state.open_menu
    {
        state.inspector_pro.main_menu_scroll = 0.0;
        state.menu_navigation.last_menu.set(state.open_menu);
    }
    let computed_max = tree.find_by_name(&card_id).and_then(|id| tree.get(id)).map_or(0.0, |node| {
        let mut content_h = 8.0_f32;
        for &child_id in &node.children {
            if let Some(child) = tree.get(child_id)
                && !child.name.ends_with("::scroll_thumb")
            {
                content_h += child.style.height.unwrap_or(0.0);
            }
        }
        (content_h - node.computed_rect.height).max(0.0)
    });
    let max_scroll = state.menu_navigation.main_scroll_max.get().max(computed_max);
    if max_scroll > 0.0 && delta.is_finite() && delta != 0.0 {
        state.inspector_pro.main_menu_scroll =
            (state.inspector_pro.main_menu_scroll - delta * 36.0).clamp(0.0, max_scroll);
    }
    true
}

/// Render a primary popover menu plus its active cascading submenu flyout (if any).
pub fn menu_popover(
    tree: &mut UiTree,
    state: &EditorState,
    root: UiNodeId,
    anchor: [f32; 4],
    win: [f32; 2],
    entries: Vec<MenuEntry>,
    search_focus: Option<&str>,
) {
    // Computed anchors are already client-local during native menu construction.
    // Context clicks and saved popup positions still use workspace coordinates.
    let mut anchor = anchor;
    let host = state.native_docks.popup_rect(state.ui_scale_factor);
    if let Some(host) = host && anchor[0] >= host.x {
        anchor[0] -= host.x;
        anchor[1] -= host.y;
    }
    let (w, h) = measure_menu_box(&entries);
    let search = crate::component_search::active(state.open_menu);
    let h = if search { h + crate::component_search::HEIGHT } else { h };
    let ring = crate::inspector_particle_2d::ring_menu_open(state);
    let body = ring.then(|| crate::workspace::find_rect(tree, "InspectorBody")).flatten();
    let w = if state.open_menu == crate::state::OpenMenu::LocalePreview {
        (w - 14.0).max(228.0).min((win[0] - 12.0).max(1.0))
    } else if state.open_menu == crate::state::OpenMenu::GameCanvasWarnings {
        w.min((win[0] - 12.0).max(1.0))
    } else if search {
        let available = crate::workspace::find_rect(tree, "InspectorBody").map_or(win[0], |r| r.width.min(win[0]));
        w.min((available - 8.0).max(1.0))
    } else if let Some(body) = body {
        w.min((body.width - 8.0).max(1.0))
    } else if crate::inspector_raw_image::texture_picker::active(state) || crate::rule_tile_variant::picker_open(state) || crate::inspector_anim2d::blend::picker_open(state) || crate::inspector_event_trigger::picker_open(state) { w.min((win[0] - 12.0).max(1.0)) } else { w };
    let w = if host.is_some() { w.min((win[0] - 8.0).max(1.0)) } else { w };
    let x = if let Some(body) = body { anchor[0].clamp(body.x + 4.0, (body.x + body.width - w - 4.0).max(body.x + 4.0)) }
        else { anchor[0].min((win[0] - w - 6.0).max(4.0)).max(4.0) };
    let main_max_h = (win[1] - 16.0).max(120.0);
    let full_h = h;
    let h = if let Some(body) = body {
        let visible = h.min((body.height - 8.0).max(1.0));
        state.particle_inspector.ring_menu_scroll_max.set(h - visible);
        visible
    } else if host.is_some() {
        h.min((win[1] - 8.0).max(1.0))
    } else {
        let visible = h.min(main_max_h);
        state.menu_navigation.main_scroll_max.set((full_h - visible).max(0.0));
        visible
    };
    let main_scroll_offset = if body.is_none() && host.is_none() && full_h > h {
        if state.menu_navigation.main_scroll_stale.get()
            || state.menu_navigation.last_menu.get() != state.open_menu
        {
            0.0
        } else {
            state.inspector_pro.main_menu_scroll.clamp(0.0, (full_h - h).max(0.0))
        }
    } else {
        0.0
    };
    let below = anchor[1] + anchor[3] + 2.0;
    let y = if let Some(body) = body {
        let upper = (body.y + body.height - h - 4.0).max(body.y + 4.0);
        let position = if below <= upper { below } else { anchor[1] - h - 2.0 };
        position.clamp(body.y + 4.0, upper)
    } else if below + h <= win[1] - 6.0 {
        below
    } else if anchor[3] > 0.0 && anchor[1] >= h + 6.0 {
        (anchor[1] - h - 2.0).clamp(4.0, (win[1] - h - 28.0).max(4.0))
    } else {
        (win[1] - h - 28.0).max(4.0)
    };

    let card = if state.open_menu == crate::state::OpenMenu::CanvasPicker {
        match state.canvas_picker.as_deref() {
            Some("Btn_Tl2dPickEventFunc") => "Popover_Tl2dEventMethodPicker",
            Some("Btn_Tl2dEventClusterBtn") => "Popover_Tl2dSameTickList",
            _ => "ActivePopoverMenu",
        }
    } else { "ActivePopoverMenu" };
    let (menu, mut next) = spawn_menu_card(tree, state, card, [x, y, w, h], full_h, main_scroll_offset, &entries, 0, search.then_some(search_focus));
    tree.add_child(root, menu);
    let (mut parent_x, mut parent_w, mut leftward) = (x, w, false);
    let mut depth = 1;
    while let Some((row_y, children)) = next {
        let (width, sub_full_h) = measure_menu_box(children);
        let height = if host.is_some() { sub_full_h.min((win[1] - 8.0).max(1.0)) } else { sub_full_h.min(main_max_h) };
        let width = width.min((win[0] - 8.0).max(1.0));
        let left = parent_x - width + 2.0;
        let right = parent_x + parent_w - 2.0;
        let left_fits = left >= 4.0;
        let right_fits = right + width <= win[0] - 4.0;
        if left_fits != right_fits { leftward = left_fits; }
        else if !left_fits { leftward = parent_x > win[0] - parent_x - parent_w; }
        let x = (if leftward { left } else { right }).clamp(4.0, (win[0] - width - 4.0).max(4.0));
        let y = row_y.clamp(4.0, (win[1] - height - 6.0).max(4.0));
        let name = match depth {
            1 => "ActiveSubPopoverMenu".into(),
            2 => "ActiveNestedPopoverMenu".into(),
            _ => format!("ActiveNestedPopoverMenu_{depth}"),
        };
        let (card, child) = spawn_menu_card(tree, state, &name, [x, y, width, height], sub_full_h, 0.0, children, depth, None);
        tree.add_child(root, card);
        (parent_x, parent_w, next) = (x, width, child);
        depth += 1;
    }
    state.menu_navigation.publish(state.open_menu, entries, state.component_menu_target());
}

fn spawn_menu_card<'a>(
    tree: &mut UiTree,
    state: &EditorState,
    card_id: &str,
    rect: [f32; 4],
    full_h: f32,
    main_scroll_offset: f32,
    entries: &'a [MenuEntry],
    depth: usize,
    search: Option<Option<&str>>,
) -> (UiNodeId, Option<(f32, &'a [MenuEntry])>) {
    let [x, y, w, h] = rect;
    let ring_scroll = (depth == 0 && crate::inspector_particle_2d::ring_menu_open(state)).then(|| {
        let inspector = &state.particle_inspector;
        inspector.ring_menu_scroll.clamp(0.0, inspector.ring_menu_scroll_max.get())
    });
    let main_overflow = ring_scroll.is_none() && state.native_docks.popup_rect(state.ui_scale_factor).is_none() && full_h > h;
    let scroll_y = if main_overflow { main_scroll_offset } else { 0.0 };
    let menu = tree.spawn(
        card_id,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 4.0,
            gap: 0.0,
            corner_radius: 3.0,
            border_width: 1.0,
            shadow_blur: 12.0,
            fill_color: pk::POPOVER,
            border_color: pk::TITLE,
            popup: true,
            clip_children: ring_scroll.is_some() || main_overflow,
            absolute_pos: Some([x, y]),
            ..Default::default()
        },
    );

    let mut cur_y = y + 4.0;
    let mut row_parent = menu;
    let mut row_origin_y = y;
    let mut row_x = 4.0;
    if search.is_some() {
        crate::component_search::input(tree, state, menu, w);
        cur_y += crate::component_search::HEIGHT;
        if main_overflow {
            let search_bottom = 4.0 + crate::component_search::HEIGHT;
            let list_h = (h - 4.0 - search_bottom).max(1.0);
            let vp = tree.spawn(
                format!("{card_id}::scroll_viewport"),
                WidgetKind::Panel,
                UiStyle {
                    direction: FlexDir::Column,
                    absolute_pos: Some([4.0, search_bottom]),
                    width: Some((w - 8.0).max(1.0)),
                    height: Some(list_h),
                    clip_children: true,
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            );
            tree.add_child(menu, vp);
            row_parent = vp;
            row_origin_y = y + search_bottom;
            row_x = 0.0;
        }
    }
    let mut open_sub: Option<(f32, &'a [MenuEntry])> = None;

    for (i, e) in entries.iter().enumerate() {
        let abs_pos = if main_overflow {
            Some([row_x, cur_y - row_origin_y - scroll_y])
        } else {
            ring_scroll.filter(|scroll| *scroll != 0.0).map(|scroll| [4.0, cur_y - y - scroll])
        };
        let row_w = if main_overflow {
            Some((w - 14.0).max(1.0))
        } else {
            ring_scroll.filter(|scroll| *scroll != 0.0).map(|_| (w - 8.0).max(1.0))
        };
        match e {
            MenuEntry::Separator => {
                let sid = format!("{card_id}::sep_{i}");
                let s = tree.spawn(
                    sid.clone(),
                    WidgetKind::Panel,
                    UiStyle {
                        absolute_pos: abs_pos,
                        width: row_w,
                        height: Some(9.0),
                        pad: Some([6.0, 4.0, 6.0, 4.0]),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                );
                let l = hline(tree, format!("{sid}::line"));
                tree.add_child(s, l);
                tree.add_child(row_parent, s);
                cur_y += 9.0;
            }
            MenuEntry::Item { id, icon: ic_opt, label, shortcut, enabled, checked } => {
                let hov = *enabled && state.hovered == *id;
                let key_focus = *enabled && (state.menu_navigation.focus.as_deref() == Some(id.as_str()) || search.flatten() == Some(id.as_str()) || crate::inspector_2d::adaptive::popup_focused(state, id) || crate::tile_palette::picker_focused(state, id) || crate::inspector_anim2d::blend::picker_focused(state, id) || crate::inspector_panel::trail::popup_focused(state, id) || crate::inspector_image_fill::gradient::popup_focused(state, id) || crate::inspector_particle_2d::ring_menu_focused(state, id));
                let fg = if !enabled { pk::DIM } else if hov { pk::WHITE } else { pk::TEXT };
                let node_id = if *enabled || id == "AddComp_SpriteIk2D" { id.clone() } else { format!("{card_id}_Disabled_{i}") };
                let r = tree.spawn(
                    node_id,
                    WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                    UiStyle {
                        direction: FlexDir::Row,
                        absolute_pos: abs_pos,
                        width: row_w,
                        height: Some(MENU_ROW_H),
                        gap: 7.0,
                        pad: Some([8.0, 0.0, 10.0, 0.0]),
                        corner_radius: 2.0,
                        fill_color: if hov { pk::SEL } else { pk::CLEAR },
                        border_width: if key_focus { 1.0 } else { 0.0 },
                        border_color: pk::ACCENT,
                        align_items: Some(Align::Center),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                );
                let glyph = if *checked { Some(ic::CHECK) } else { *ic_opt };
                let icn = match glyph {
                    Some(g) => icon(
                        tree,
                        format!("{card_id}_{i}::ic"),
                        g,
                        12.0,
                        if !enabled { pk::DIM } else if hov { pk::WHITE } else if *checked { pk::ACCENT }
                        else if id == crate::inspector_canvas_group_actions::ADD { pk::IC_CANVAS }
                        else if id == "AddComp_SpriteIk2D" { pk::IC_ANIM }
                        else if id == crate::inspector_camera_follow_2d::actions::CREATE { pk::IC_CAMERA } else { pk::MUTED },
                    ),
                    None => fixed(tree, format!("{card_id}_{i}::ic"), 16.0, 16.0),
                };
                tree.add_child(r, icn);
                let mut title = label.as_str();
                if id.starts_with("TilePaletteLayer_") && let Some((tag, path)) = label.split_once(' ')
                    && let Some(color) = crate::tile_palette::topology_badge(tag) {
                    let badge = text(tree, format!("{card_id}_{i}::badge"), tag, 12.0, if *enabled { color } else { pk::DIM }, FontKind::Sans, None);
                    tree.add_child(r, badge);
                    title = path;
                }
                let t = text_grow(tree, format!("{card_id}_{i}::lbl"), title, 12.0, fg, FontKind::Sans);
                if matches!(state.open_menu, crate::state::OpenMenu::AddComponent | crate::state::OpenMenu::GameCanvasWarnings) {
                    tree.get_mut(t).unwrap().style.ellipsis = true;
                    tree.get_mut(r).unwrap().accessible_label = Some(if shortcut.is_empty() { label.clone() } else { format!("{label} ({shortcut})") });
                }
                tree.add_child(r, t);
                if !shortcut.is_empty() {
                    let k = text(
                        tree,
                        format!("{card_id}_{i}::key"),
                        shortcut,
                        11.0,
                        if shortcut == crate::tile_palette::INVALID_SIZE { pk::WARN } else if hov { pk::WHITE } else { pk::MUTED },
                        FontKind::Sans,
                        None,
                    );
                    if state.open_menu == crate::state::OpenMenu::AddComponent {
                        let style = &mut tree.get_mut(k).unwrap().style;
                        style.width = Some(style.width.unwrap_or(w).min(w * 0.32));
                        style.ellipsis = true;
                    }
                    tree.add_child(r, k);
                }
                tree.add_child(row_parent, r);
                cur_y += MENU_ROW_H;
            }
            MenuEntry::Submenu { id, icon: ic_opt, label, enabled, children } => {
                let sub_id = navigation::row_id(depth, id);
                let is_open = navigation::branch(state, depth) == Some(id.as_str());
                let focused = state.menu_navigation.focus.as_deref() == Some(sub_id.as_str());
                let hov = *enabled && (state.hovered == sub_id || is_open || focused);
                let fg = if !enabled { pk::DIM } else if hov { pk::WHITE } else { pk::TEXT };
                let r = tree.spawn(
                    if *enabled { sub_id.clone() } else { format!("{card_id}_SubDis_{i}") },
                    WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                    UiStyle {
                        direction: FlexDir::Row,
                        absolute_pos: abs_pos,
                        width: row_w,
                        height: Some(MENU_ROW_H),
                        gap: 7.0,
                        pad: Some([8.0, 0.0, 8.0, 0.0]),
                        corner_radius: 2.0,
                        fill_color: if hov { if state.hovered == sub_id || focused { pk::SEL } else { pk::HOVER } } else { pk::CLEAR },
                        align_items: Some(Align::Center),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                );
                let icn = match ic_opt {
                    Some(g) => icon(tree, format!("{sub_id}::ic"), *g, 12.0, if hov { pk::WHITE } else { pk::MUTED }),
                    None => fixed(tree, format!("{sub_id}::ic"), 16.0, 16.0),
                };
                tree.add_child(r, icn);
                let t = text_grow(tree, format!("{sub_id}::lbl"), label, 12.0, fg, FontKind::Sans);
                tree.add_child(r, t);
                let chev = icon(tree, format!("{sub_id}::chev"), ic::CHEVRON_RIGHT, 12.0, if hov { pk::WHITE } else { pk::TEXT });
                tree.add_child(r, chev);
                tree.add_child(row_parent, r);

                if is_open && *enabled {
                    open_sub = Some((cur_y - 4.0 - scroll_y, children.as_slice()));
                }
                cur_y += MENU_ROW_H;
            }
        }
    }
    if main_overflow {
        let max_scroll = (full_h - h).max(0.0);
        let top_pad = if search.is_some() { 4.0 + crate::component_search::HEIGHT } else { 4.0 };
        let track_h = (h - top_pad - 4.0).max(12.0);
        let thumb_h = (track_h * (h / full_h.max(1.0))).clamp(18.0, track_h);
        let frac = if max_scroll > 0.0 { (scroll_y / max_scroll).clamp(0.0, 1.0) } else { 0.0 };
        let thumb_y = top_pad + (track_h - thumb_h) * frac;
        let thumb = tree.spawn(
            format!("{card_id}::scroll_thumb"),
            WidgetKind::Panel,
            UiStyle {
                width: Some(4.0),
                height: Some(thumb_h),
                corner_radius: 2.0,
                fill_color: pk::MUTED,
                absolute_pos: Some([w - 6.0, thumb_y]),
                hit_test_transparent: true,
                ..Default::default()
            },
        );
        tree.add_child(menu, thumb);
    } else if search.is_some() && let Some((first, visible, total)) = crate::component_search::scroll_thumb(state) {
        let top_pad = 4.0 + crate::component_search::HEIGHT;
        let track_h = (h - top_pad - 4.0).max(12.0);
        let thumb_h = (track_h * (visible as f32 / total as f32)).clamp(18.0, track_h);
        let max_first = total.saturating_sub(visible).max(1) as f32;
        let frac = (first as f32 / max_first).clamp(0.0, 1.0);
        let thumb_y = top_pad + (track_h - thumb_h) * frac;
        let thumb = tree.spawn(
            format!("{card_id}::scroll_thumb"),
            WidgetKind::Panel,
            UiStyle {
                width: Some(4.0),
                height: Some(thumb_h),
                corner_radius: 2.0,
                fill_color: pk::MUTED,
                absolute_pos: Some([w - 6.0, thumb_y]),
                hit_test_transparent: true,
                ..Default::default()
            },
        );
        tree.add_child(menu, thumb);
    }
    if state.native_docks.popup_rect(state.ui_scale_factor).is_some() && ring_scroll.is_none() {
        let offset = native::fit_rows(tree, state, menu, depth, w, h, cur_y - y + 4.0);
        if let Some((row_y, _)) = &mut open_sub { *row_y -= offset; }
    }
    (menu, open_sub)
}
