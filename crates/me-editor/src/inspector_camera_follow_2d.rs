//! Orthographic follow Inspector and its responsive authoring controls.

pub(crate) mod actions;
pub(crate) mod geometry;
pub(crate) mod input;
pub(crate) mod picker;
pub(crate) mod polygon;

use crate::{kit, state::{EditorState, FocusPanel, FocusedInput}, theme_ext::pk};
use geometry::Target;
use me_app::App;
use me_ecs::Entity;
use me_render::{Camera3D, CameraFollow2D, CameraProjection};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::{cell::{Cell, RefCell}, collections::HashSet, time::Instant};

pub(crate) const FOLD: &str = "Fold_CameraFollow2D";
pub(crate) const PICK: &str = "CamFollow2DTargetPickBtn";
pub(crate) const MENU: &str = "CamFollow2DMenuBtn";
pub(crate) const TRANSITIONS: &str = "Fold_CamFollow2DTransitions";
pub(crate) const BOUNDS: &str = "Fold_CamFollow2DBounds";
pub(crate) const CENTER_LOCK: [f32; 4] = [1.0, 191.0 / 255.0, 60.0 / 255.0, 1.0];
pub(crate) const DEAD: [f32; 4] = [34.0 / 255.0, 188.0 / 255.0, 232.0 / 255.0, 0.95];

#[derive(Default)]
pub(crate) struct State {
    pub(crate) pinned: Option<Entity>,
    pub(super) folded: HashSet<&'static str>,
    pub(crate) focus: Option<String>,
    order: RefCell<Vec<String>>,
    reveal: Cell<Option<String>>,
    pub(crate) polygon: Option<polygon::Draft>,
    polygon_shape_menu: bool,
    pub(crate) picker: Option<picker::Picker>,
    number_drag: Option<input::NumberDrag>,
    invalid_draft: bool,
    clamped: Option<Instant>,
    pub(crate) drop_hover: bool,
}

pub(crate) fn clear_layout(state: &EditorState) { state.camera_follow.order.borrow_mut().clear(); }

pub(crate) fn has_badge(app: &App, entity: Entity) -> bool {
    app.world.get::<CameraFollow2D>(entity).is_some_and(|follow| matches!(geometry::target(app, entity, follow.target), Target::Missing(_) | Target::Invalid(_)))
}

pub(crate) fn badge(tree: &mut UiTree, row: UiNodeId) {
    let node = tree.spawn("CameraFollowBadge::shell", WidgetKind::Panel, UiStyle {
        width: Some(44.0), height: Some(14.0), flex_shrink: 0.0, align_items: Some(Align::Center), justify: Some(Align::Center),
        fill_color: [59.0 / 255.0, 46.0 / 255.0, 26.0 / 255.0, 1.0], border_color: [210.0 / 255.0, 153.0 / 255.0, 34.0 / 255.0, 1.0],
        border_width: 1.0, corner_radius: 0.0, ..Default::default()
    });
    let label = kit::text(tree, "CameraFollowBadge::label", "!Follow", 10.0, [242.0 / 255.0, 204.0 / 255.0, 96.0 / 255.0, 1.0], FontKind::SansSemibold, None);
    tree.add_child(node, label);
    tree.add_child(row, node);
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, camera: Entity, width: f32) {
    let real_camera = app.world.get::<Camera3D>(camera).copied();
    let host = app.world.get::<me_render::VirtualCamera2D>(camera).filter(|camera| camera.supplies_follow(real_camera.is_some()))
        .map(|camera| camera.follow_camera()).or(real_camera);
    let (Some(host), Some(value)) = (host, app.world.get::<CameraFollow2D>(camera)) else { return; };
    let follow = crate::camera_follow_gizmos::preview(state, camera).unwrap_or_else(|| value.clone());
    let narrow = width < 260.0;
    let inner = (width - if narrow { 16.0 } else if width < 300.0 { 20.0 } else { 30.0 }).max(1.0);
    let view = geometry::framing(app, camera);
    let editable = !state.locked_entities.contains(&camera.to_bits());
    let mut ui = Panel { tree, state, inner, width, editable };
    let top = ui.tree.spawn("Fold_CameraFollow2D::top", WidgetKind::Panel, UiStyle { height: Some(1.0), corner_radius: 0.0, flex_shrink: 0.0, fill_color: crate::inspector_style::EDGE, ..Default::default() });
    ui.tree.add_child(parent, top);
    let header = ui.row(parent, "CameraFollowHeader", 23.0, [3.0, 4.0]);
    ui.tree.get_mut(header).unwrap().style.fill_color = crate::inspector_style::HEADER;
    let open = !state.camera_follow.folded.contains(FOLD);
    let fold = ui.button(header, FOLD, "Camera Follow 2D", Some(if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }), 0.0, 23.0, true, if follow.enabled { pk::HI } else { pk::MUTED }, false);
    let fold_focused = ui.state.camera_follow.focus.as_deref() == Some(FOLD) && ui.state.focus_panel == FocusPanel::Inspector;
    let header_style = ui.tree.get(fold).unwrap().style;
    ui.tree.set_style(fold, UiStyle {
        flex_grow: 1.0, flex_shrink: 1.0, gap: 4.0, pad: Some([0.0, 0.0, 2.0, 0.0]),
        fill_color: if ui.state.hovered == FOLD { pk::HOVER } else { pk::CLEAR },
        border_width: if fold_focused { 1.5 } else { 0.0 }, ..header_style
    });
    let en = ui.button(header, "CamFollow2DEnabled", "", Some(if follow.enabled { ic::CHECK } else { ic::SQUARE }), 20.0, 20.0, editable, if follow.enabled { pk::IC_CAMERA } else { pk::MUTED }, false);
    let en_focused = editable && ui.state.camera_follow.focus.as_deref() == Some("CamFollow2DEnabled") && ui.state.focus_panel == FocusPanel::Inspector;
    let en_style = ui.tree.get(en).unwrap().style;
    ui.tree.set_style(en, UiStyle {
        fill_color: if editable && ui.state.hovered == "CamFollow2DEnabled" { pk::HOVER } else { pk::CLEAR },
        border_width: if en_focused { 1.5 } else { 0.0 }, corner_radius: 3.0, ..en_style
    });
    if !narrow {
        let pinned = state.camera_follow.pinned == Some(camera);
        let pin = ui.button(header, "CamFollow2DPinGizmoBtn", "", Some(ic::PIN), 20.0, 20.0, true, pk::PINK, pinned);
        let pin_focused = ui.state.camera_follow.focus.as_deref() == Some("CamFollow2DPinGizmoBtn") && ui.state.focus_panel == FocusPanel::Inspector;
        let pin_style = ui.tree.get(pin).unwrap().style;
        ui.tree.set_style(pin, UiStyle {
            fill_color: if pinned { pk::SEL } else if ui.state.hovered == "CamFollow2DPinGizmoBtn" { pk::HOVER } else { pk::CLEAR },
            border_width: if pin_focused { 1.5 } else { 0.0 }, corner_radius: 3.0, ..pin_style
        });
    }
    let menu = ui.button(header, MENU, "", Some(ic::MORE_VERTICAL), 22.0, 22.0, true, pk::TEXT, false);
    let menu_focused = ui.state.camera_follow.focus.as_deref() == Some(MENU) && ui.state.focus_panel == FocusPanel::Inspector;
    let menu_style = ui.tree.get(menu).unwrap().style;
    ui.tree.set_style(menu, UiStyle {
        fill_color: if ui.state.hovered == MENU { pk::HOVER } else { pk::CLEAR },
        border_width: if menu_focused { 1.5 } else { 0.0 }, corner_radius: 3.0, ..menu_style
    });
    if !open { return; }
    let pad = (width - inner) * 0.5;
    let body = ui.tree.spawn("CameraFollowBody", WidgetKind::Panel, UiStyle { width: Some(width), gap: 5.0, pad: Some([pad, 4.0, pad, 10.0]), flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() });
    ui.tree.add_child(parent, body);
    if host.projection == CameraProjection::Perspective {
        let card = ui.card(body, "CamFollow2DPerspectiveCard", pk::WARN);
        ui.note(card, "CamFollow2DPerspectiveCard::note", "NonOrthographicCameraFollow: Camera uses Perspective projection. Follow 2D is skipped until Projection is Orthographic.", inner - 18.0, pk::WARN);
        ui.button(card, "CamFollow2DSwitchOrthoBtn", "Switch to Orthographic", None, inner - 18.0, 24.0, editable && !state.is_playing, pk::HI, false);
    }
    if geometry::parent_pose(&app.world, camera).is_none() {
        let card = ui.card(body, "CamFollow2DDegenerateParentCard", pk::ERR);
        ui.note(card, "CamFollow2DDegenerateParentCard::note", "DegenerateCameraParentTransform: Parent XY transform is non-invertible. Follow writeback is paused.", inner - 18.0, pk::ERR);
    }
    ui.target_row(app, body, camera, &follow);
    for (i, title, axes) in [(0, "Offset", ["X", "Y"]), (2, "Dead Zone", ["W", "H"]), (4, "Damping (s)", ["X", "Y"])] { ui.pair(body, &follow, i, title, axes); }
    if follow.offset.into_iter().any(|v| !v.is_finite()) { ui.note(body, "CamFollow2DOffsetNote", "Non-finite Offset: runtime uses 0.0", inner, pk::WARN); }
    if ui.clamp_flash() { ui.note(body, "CamFollow2DDeadZoneClampNote", "Clamped to 0 (Dead Zone W/H must be >= 0)", inner, pk::WARN); }
    let hint = match follow.damping.map(|d| !d.is_finite() || d <= 1e-5) {
        [true, true] => "Instant Lock (α = 1.0)", [true, false] => "X: Instant Lock (α = 1.0)", [false, true] => "Y: Instant Lock (α = 1.0)", _ => ""
    };
    if !hint.is_empty() { ui.note(body, "CamFollow2DDampingHint", hint, inner, pk::MUTED); }
    if ui.fold(body, TRANSITIONS, "Transitions") {
        ui.toggle(body, "CamFollow2DSnapOnStart", "Snap On Start", follow.snap_on_start);
        if !follow.snap_on_start { ui.note(body, "CamFollow2DStartHint", "Converges smoothly from initial position on Play", inner, pk::MUTED); }
        let (row, controls) = ui.labeled(body, "CamFollow2DTargetChangeRow", "On Target Changed", if width < 300.0 { 0.0 } else { 96.0 });
        for (id, label, mode) in [("CamFollow2DModeSmooth", "Smooth", me_base::FollowTransitionMode::Smooth), ("CamFollow2DModeSnap", "Snap", me_base::FollowTransitionMode::Snap)] {
            ui.button(row, id, label, None, (controls - 4.0) * 0.5, 24.0, editable, pk::HI, follow.on_target_changed == mode);
        }
        let (row, controls) = ui.labeled(body, "CamFollow2DTeleportRow", "Teleport Distance", if width < 300.0 { 0.0 } else { 96.0 });
        ui.number(row, "CamFollow2DTeleportDist", "", follow.teleport_distance, controls, !follow.teleport_distance.is_finite());
    }
    if ui.fold(body, BOUNDS, "World Bounds") {
        polygon::build(&mut ui, app, body, camera, &follow, view);
    }
    ui.full(body, "CamFollow2DAlignNowBtn", "Align Camera to Target Now", editable && !state.is_playing && geometry::align(app, camera, &follow).is_some());
}

struct Panel<'a> { tree: &'a mut UiTree, state: &'a EditorState, inner: f32, width: f32, editable: bool }

impl Panel<'_> {
    fn target_row(&mut self, app: &App, body: UiNodeId, camera: Entity, follow: &CameraFollow2D) {
        let target = geometry::target(app, camera, follow.target);
        let (row, width) = self.labeled(body, "CamFollow2DTargetRow", "Target", if self.width < 260.0 { 0.0 } else { self.label_width() });
        let slot = width - 48.0;
        let (label, glyph, color) = match target {
            Target::None => ("None (Entity)".into(), ic::CROSSHAIR, pk::MUTED),
            Target::Live(entity, id, _, active) => {
                let original = app.world.get::<me_scene::SceneName>(entity).map_or("GameObject", |name| name.0.as_str());
                let suffix = format!(" (#{id})");
                let mut name = original.to_owned();
                while !name.is_empty() && kit::measure(&format!("{name}…{suffix}"), 11.0, FontKind::Sans) > slot - 38.0 { name.pop(); }
                let ellipsis = if name.len() == original.len() { "" } else { "…" };
                (format!("{name}{ellipsis}{suffix}"), if active { ic::CROSSHAIR } else { ic::EYE_OFF }, if active { pk::OK } else { pk::MUTED })
            }
            Target::Missing(id) => (format!("Missing(#{id})"), ic::CIRCLE_X, pk::ERR),
            Target::Invalid(id) => (format!("Invalid Target (#{id})"), ic::CIRCLE_X, pk::ERR),
        };
        let field = self.button(row, PICK, &label, Some(glyph), slot, 24.0, self.editable, color, false);
        let caret = kit::icon(self.tree, "CamFollow2DTargetPickBtn::caret", ic::CHEVRON_DOWN, 10.0, pk::TEXT);
        self.tree.add_child(field, caret);
        let mut style = self.tree.get(field).unwrap().style;
        if color == pk::ERR {
            style.fill_color = [color[0], color[1], color[2], 0.16];
            if self.state.camera_follow.focus.as_deref() != Some(PICK) { style.border_color = color; }
        }
        if self.state.camera_follow.drop_hover && let Some(e) = self.state.hier_drag_entity {
            let allowed = self.editable && me_scene::is_camera_follow_target_allowed(&app.world, camera, e);
            style.border_color = if allowed { pk::OK } else { pk::ERR };
            style.border_width = 1.5;
            if !allowed { self.note(body, "CamFollow2DTargetDropNote", "Self / Child of Camera", self.inner, pk::ERR); }
        }
        self.tree.set_style(field, style);
        self.button(row, "CamFollow2DPingBtn", "", Some(ic::CROSSHAIR), 20.0, 20.0, matches!(target, Target::Live(..)), pk::TEXT, false);
        self.button(row, "CamFollow2DClearBtn", "", Some(ic::X), 20.0, 20.0, self.editable && !matches!(target, Target::None), pk::TEXT, false);
        match target {
            Target::Live(_, _, _, false) => self.note(body, "CamFollow2DInactiveNote", "(Inactive · Follow Frozen)", self.inner, pk::MUTED),
            Target::Missing(_) | Target::Invalid(_) => {
                let card = self.card(body, "CamFollow2DMissingCard", pk::ERR);
                let text = if matches!(target, Target::Invalid(_)) { "InvalidCameraFollowTargetHierarchy: Self / Child of Camera" } else { "Target is missing. Rebind it or clear the reference." };
                self.note(card, "CamFollow2DMissingCard::note", text, self.inner - 18.0, pk::ERR);
                for (id, label) in [("CamFollow2DRebindBtn", "Rebind Target..."), ("CamFollow2DClearMissingBtn", "Clear to Unassigned")] {
                    self.button(card, id, label, None, self.inner - 18.0, 24.0, self.editable, pk::HI, false);
                }
            }
            _ => {}
        }
    }

    fn summaries(&mut self, body: UiNodeId, follow: &CameraFollow2D, view: geometry::View) {
        if let Some(pixel) = view.pixel {
            let text = format!("Pixel Perfect Active ({}×{} @ {} PPU) · View {:.3} × {:.3} u · Safe Texel Clamp {}",
                pixel.reference_resolution[0], pixel.reference_resolution[1], pixel.assets_pixels_per_unit, view.half.x * 2.0, view.half.y * 2.0, if follow.bounds_enabled { "On" } else { "Off" });
            self.note(body, "CamFollow2DPixelSummary", &text, self.inner, pk::IC_CANVAS);
        } else if let Some(reason) = view.standby {
            self.note(body, "CamFollow2DPixelSummary", &format!("Pixel Perfect Standby: {reason}"), self.inner, pk::MUTED);
        }
        if !follow.bounds_enabled { return; }
        let [min, max] = geometry::bounds(follow);
        let summary: Vec<_> = ["X", "Y"].into_iter().enumerate().filter_map(|(i, axis)| {
            let span = max[i] - min[i];
            let extent = view.half[i] * 2.0;
            (span < extent).then(|| format!("Small Bounds ({axis}): span {span:.3} u < view {extent:.3} u · Locked to midpoint {:.3}", (min[i] + max[i]) * 0.5))
        }).collect();
        if !summary.is_empty() { self.note(body, "CamFollow2DSmallBoundsSummary", &summary.join(" "), self.inner, pk::IC_CANVAS); }
    }

    fn label_width(&self) -> f32 { if self.width >= 300.0 { 96.0 } else { 76.0 } }
    fn clamp_flash(&self) -> bool { self.state.camera_follow.clamped.is_some_and(|t| t.elapsed().as_millis() < 200) }

    fn pair(&mut self, body: UiNodeId, follow: &CameraFollow2D, start: usize, title: &str, axes: [&str; 2]) {
        let narrow = self.width < 260.0;
        let label = self.label_width();
        let row = (!narrow).then(|| self.labeled(body, &format!("{}Row", actions::FIELDS[start]), title, if self.width < 300.0 && title.len() > 10 { 0.0 } else { label }));
        for (axis, marker) in axes.into_iter().enumerate() {
            let id = actions::FIELDS[start + axis];
            let (line, width) = row.map_or_else(|| self.labeled(body, &format!("{id}Row"), &format!("{title} {marker}"), if title.len() > 8 && start != 4 { 0.0 } else { 73.0 }), |(line, width)| (line, (width - 4.0) * 0.5));
            let value = actions::number(follow, id).unwrap();
            let warn = !value.is_finite() || start == 7 && value > follow.bounds_max[axis] || start == 9 && value < follow.bounds_min[axis] || start == 2 && self.clamp_flash();
            let node = self.number(line, id, marker, value, width, warn);
            if start >= 7 && !follow.bounds_enabled && !warn && self.state.camera_follow.focus.as_deref() != Some(id) {
                if let Some(style) = self.tree.get(node).map(|node| node.style) { self.tree.set_style(node, UiStyle { fill_color: pk::SIDE, ..style }); }
            }
        }
    }

    fn number(&mut self, row: UiNodeId, id: &str, axis: &str, value: f32, width: f32, warn: bool) -> UiNodeId {
        let editing = self.state.focused_input == FocusedInput::InspectorCanvas && self.state.numeric_field.as_deref() == Some(id);
        let b = self.button(row, id, "", None, width, 24.0, self.editable, pk::HI, false);
        let style = self.tree.get(b).unwrap().style;
        if editing || warn { self.tree.set_style(b, UiStyle { border_color: if editing && self.state.camera_follow.invalid_draft { pk::ERR } else if editing { pk::PINK } else { pk::WARN }, border_width: if editing { 1.5 } else { 1.0 }, ..style }); }
        if !axis.is_empty() {
            let axis = kit::text(self.tree, format!("{id}::axis"), axis, 10.0, pk::IC_CANVAS, FontKind::Sans, Some(10.0));
            self.tree.add_child(b, axis);
        }
        let disabled = id == "CamFollow2DTeleportDist" && value == 0.0;
        let node = if editing {
            self.tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: self.state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: self.state.ime_preedit.clone() },
                UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(21.0), hit_test_transparent: true, font_size: 11.0, text_color: pk::HI, ..Default::default() })
        } else {
            let text = if disabled { "Disabled (0)".into() } else { format!("{value:.2}") };
            kit::text_grow(self.tree, format!("{id}::value"), &text, 11.0, if disabled { pk::MUTED } else { pk::HI }, FontKind::Sans)
        };
        self.tree.add_child(b, node);
        b
    }

    fn row(&mut self, parent: UiNodeId, id: &str, height: f32, pad: [f32; 2]) -> UiNodeId {
        let row = kit::row(self.tree, id, height, 4.0, pad);
        self.tree.add_child(parent, row);
        row
    }

    fn labeled(&mut self, parent: UiNodeId, id: &str, title: &str, label: f32) -> (UiNodeId, f32) {
        let caption = kit::text(self.tree, format!("{id}::lbl"), title, 11.0, pk::TEXT, FontKind::Sans, Some(if label > 0.0 { label } else { self.inner }));
        if label == 0.0 { self.tree.add_child(parent, caption); }
        let row = self.row(parent, id, 24.0, [0.0; 2]);
        if label > 0.0 { self.tree.add_child(row, caption); }
        (row, self.inner - if label > 0.0 { label + 4.0 } else { 0.0 })
    }

    fn full(&mut self, parent: UiNodeId, id: &str, label: &str, enabled: bool) {
        self.button(parent, id, label, None, self.inner, 24.0, enabled, pk::HI, false);
    }

    fn toggle(&mut self, parent: UiNodeId, id: &str, label: &str, checked: bool) {
        self.button(parent, id, label, Some(if checked { ic::CHECK } else { ic::SQUARE }), self.inner, 24.0, self.editable, pk::TEXT, checked);
    }

    fn fold(&mut self, parent: UiNodeId, id: &str, label: &str) -> bool {
        let open = !self.state.camera_follow.folded.contains(id);
        self.button(parent, id, label, Some(if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }), self.inner, 24.0, true, pk::HI, false);
        open
    }

    fn card(&mut self, parent: UiNodeId, id: &str, color: [f32; 4]) -> UiNodeId {
        let n = self.tree.spawn(id, WidgetKind::Panel, UiStyle { padding: 8.0, gap: 3.0, flex_shrink: 0.0, border_width: 1.0,
            border_color: color, fill_color: [color[0], color[1], color[2], 0.12], corner_radius: 0.0, ..Default::default() });
        self.tree.add_child(parent, n);
        n
    }

    fn note(&mut self, parent: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4]) {
        let group = self.tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(width.max(1.0)), gap: 0.0, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() });
        self.tree.add_child(parent, group);
        let mut line = String::new();
        let mut lines = Vec::new();
        for word in text.split_whitespace() {
            let next = if line.is_empty() { word.into() } else { format!("{line} {word}") };
            if !line.is_empty() && kit::measure(&next, 11.0, FontKind::Sans) > width { lines.push(line); line = word.into(); } else { line = next; }
        }
        lines.push(line);
        for (i, text) in lines.iter().enumerate() {
            let label = kit::text(self.tree, format!("{id}::line{i}"), text, 11.0, color, FontKind::Sans, Some(width.max(1.0)));
            self.tree.add_child(group, label);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, parent: UiNodeId, id: &str, label: &str, glyph: Option<char>, width: f32, height: f32, enabled: bool, color: [f32; 4], active: bool) -> UiNodeId {
        let focused = enabled && self.state.camera_follow.focus.as_deref() == Some(id) && self.state.focus_panel == FocusPanel::Inspector;
        if enabled { self.state.camera_follow.order.borrow_mut().push(id.into()); }
        let kind = if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel };
        let color = if enabled { color } else { pk::DIM };
        let icon_only = width > 0.0 && width <= 24.0;
        let fill = if active { pk::SEL } else if enabled && self.state.hovered == id { pk::HOVER } else { pk::INPUT };
        let n = self.tree.spawn(id, kind, UiStyle { width: Some(width.max(0.0)), height: Some(height), direction: FlexDir::Row,
            gap: 3.0, pad: Some(if icon_only { [0.0; 4] } else { [5.0, 0.0, 5.0, 0.0] }), align_items: Some(Align::Center),
            justify: icon_only.then_some(Align::Center), corner_radius: if height <= 16.0 || id.starts_with("Fold_") { 0.0 } else { 4.0 },
            border_width: if focused { 1.5 } else { 1.0 }, border_color: if focused || active { pk::PINK } else { pk::INPUT_BORDER },
            fill_color: fill, flex_shrink: 0.0, clip_children: true, ..Default::default()
        });
        if let Some(glyph) = glyph {
            let icon = kit::icon(self.tree, format!("{id}::icon"), glyph, 12.0, color);
            self.tree.add_child(n, icon);
        }
        if !label.is_empty() {
            let node = kit::text_grow(self.tree, format!("{id}::lbl"), label, 11.0, if id == PICK && color == pk::OK { pk::HI } else { color }, FontKind::Sans);
            self.tree.add_child(n, node);
        }
        self.tree.add_child(parent, n);
        n
    }
}
