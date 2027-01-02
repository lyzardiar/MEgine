//! Responsive Inspector rows, shared curve graph and keyboard focus geometry.

use super::{BACKEND, BACKENDS, BLEND, FOLDS, Issue, MENU, PLAY_RESTART, PLAY_STOP, PREVIEW, SHAPE, SHAPES, SHARED_ENABLED, SHARED_SPACE, SPACE, SPACES, TEXTURE, TITLE, advanced, dual, fields, playback_allowed, preview_name, selected_kind, shape_index, shared_settings, sprite_ref, writable};
use crate::canvas_preview::{SpriteAssetProblem, resolve_sprite_source};
use crate::insp_widgets::{component_header_checkable, compact_inspector_section, disable_checkbox, field_box, picker_field, section_body};
use crate::inspector_particle_2d::{curve::{Curve, graph_named}, ui::{button, note}};
use crate::{kit, state::{EditorState, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use me_vfx::{ParticleBlendMode, ParticleRuntime3D, ParticleShape3D, ParticleSimulationSpace, ParticleSystem3D};

pub(super) const PLOT: &str = "Particle3DCurvePlot";
const POPUP: &str = "Particle3DCurvePopup";
const SCROLL: &str = "Particle3DCurveScroll";
const CONTENT: &str = "Particle3DCurveContent";

fn issue_group(field: &str) -> usize {
    match field.split(['[', '.']).next().unwrap_or(field) {
        "bursts" | "rate_per_second" => 2,
        "key" | "size_curve" | "color_gradient" => 3,
        "sprite_path" | "max_particles" => 4,
        "mesh_path" | "stretch" | "flipbook" | "collision" | "modules" => 5,
        _ => 1,
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(value) = app.world.get::<ParticleSystem3D>(entity) else { return; };
    let inspector = &state.particle_3d_inspector;
    let editable = writable(state, entity);
    let invalid = value.validate().err().map(Issue::from);
    let issue = inspector.issue.as_ref().or(invalid.as_ref());
    let reference = sprite_ref(value);
    let asset_problem = if reference.is_empty() { None }
        else if let Some((_, problem)) = inspector.texture_diagnostic.as_ref().filter(|(resolved, _)| *resolved == reference) {
            match problem { Some(SpriteAssetProblem::Missing(reason)) => Some(reason.clone()), _ => None }
        } else {
            match resolve_sprite_source(state, reference.guid, &reference.path) {
                None => Some("Sprite source is missing or has the wrong importer".into()),
                Some(source) if reference.slice_id != 0 && crate::canvas_preview::asset_meta(&source)
                    .is_none_or(|meta| !meta.sprite.slices.iter().any(|slice| slice.id == reference.slice_id)) => Some(format!("Sprite region #{} is missing", reference.slice_id)),
                _ => None,
            }
        };
    if dual(app, entity) && let Some(kind) = selected_kind(state, app, entity) {
        let section = section_body(tree, "Particle3DPreviewKind::section");
        compact_inspector_section(tree, section, width);
        tree.add_child(parent, section);
        let mut form = Form { tree, state, parent: section, width: width - 16.0, panel_width: width, editable, issue: None };
        let row = form.row(PREVIEW, "Particle Preview", width < 300.0);
        form.pick(row, PREVIEW, preview_name(kind), None);
    }
    let open = inspector.folds[0];
    let enabled = component_header_checkable(tree, state, parent, "Particle3DFoldComponent", "Particle3DEnabled", value.enabled,
        Some((ic::SPARKLES, pk::IC_CANVAS)), TITLE, open, if editable { MENU } else { "" });
    if !editable { disable_checkbox(tree, enabled); }
    if !open { return; }
    if !editable {
        let reason = crate::inspector_actions::components::edit_lock(state, entity);
        note(tree, parent, "Particle3DLocked", reason, width, pk::MUTED, false);
    }
    if state.is_playing { playback(tree, app, state, parent, entity, width); }
    for (index, title) in ["Main", "Emission", "Over Lifetime", "Renderer"].into_iter().enumerate() {
        let group = index + 1;
        let id = format!("Particle3DFold{}", FOLDS[group]);
        let open = inspector.folds[group];
        let issue = issue.filter(|issue| issue_group(&issue.field) == group);
        let warning = issue.is_some() || group == 4 && asset_problem.is_some();
        let title = match issue.filter(|_| !open) {
            Some(issue) => format!("{title} · {}", issue.field),
            None if group == 4 && asset_problem.is_some() => "Renderer · ! Texture".into(),
            None => title.into(),
        };
        crate::insp_widgets::group_header(tree, state, parent, &id, warning.then_some((ic::TRIANGLE_ALERT, pk::WARN)), &title, open, None);
        if !open { continue; }
        let body = section_body(tree, &format!("{id}::body"));
        compact_inspector_section(tree, body, width);
        let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
        tree.add_child(parent, body);
        let mut form = Form { tree, state, parent: body, width: width - left - right, panel_width: width, editable, issue };
        match group {
            1 => form.main(value),
            2 => form.emission(value),
            3 => form.over_lifetime(value),
            4 => form.renderer(value, asset_problem.as_deref()),
            _ => unreachable!(),
        }
        if let Some(issue) = issue.filter(|issue| !issue.field.starts_with("bursts[")) {
            note(form.tree, body, &format!("{id}::issue"), &issue.description(), form.width, pk::ERR, true);
        }
    }
    build_advanced(tree, app, state, parent, width);
}

pub(crate) fn build_shared(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let Some(values) = shared_settings(state, app) else { return; };
    let open = state.particle_3d_inspector.folds[0];
    let editable = advanced::editable(state, app);
    let enabled = advanced::agreed(&values, |value| value.enabled);
    let checkbox = component_header_checkable(tree, state, parent, "Particle3DFoldShared", SHARED_ENABLED, enabled,
        Some((ic::SPARKLES, pk::IC_CANVAS)), TITLE, open, "");
    if !editable { disable_checkbox(tree, checkbox); }
    if !open { return; }
    let body = section_body(tree, "Particle3DSharedBody");
    compact_inspector_section(tree, body, width);
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    tree.add_child(parent, body);
    let issue = state.particle_3d_inspector.issue.as_ref().filter(|issue| issue_group(&issue.field) != 5);
    let mut form = Form { tree, state, parent: body, width: width - left - right, panel_width: width, editable, issue };
    let rate = advanced::agreed(&values, |value| value.rate_per_second);
    form.number(fields::SHARED_RATE, "Rate", rate.map_or_else(|| "—".into(), |value| value.to_string()), if rate.is_some() { " /s" } else { "" });
    let row = form.row(SHARED_SPACE, "Simulation Space", width < 300.0);
    let space = advanced::agreed(&values, |value| value.simulation_space);
    form.pick(row, SHARED_SPACE, SPACES.iter().find_map(|&(value, label)| (space == Some(value)).then_some(label)).unwrap_or("—"), None);
    if let Some(issue) = issue { note(form.tree, body, "Particle3DSharedIssue", &issue.description(), form.width, pk::ERR, true); }
    build_advanced(tree, app, state, parent, width);
}

fn build_advanced(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let Some(values) = advanced::values(state, app) else { return; };
    let inspector = &state.particle_3d_inspector;
    let editable = advanced::editable(state, app);
    let invalid = values.iter().find_map(|value| value.validate().err().map(Issue::from));
    let mesh_problem = state.inspected_entities().iter().find_map(|&entity| me_scene::particle_modules_3d::mesh_problem(&app.world, entity));
    let issue = inspector.issue.as_ref().filter(|issue| issue_group(&issue.field) == 5).or(invalid.as_ref());
    for (index, (key, title)) in advanced::GROUP.into_iter().enumerate() {
        let id = format!("Particle3DFold{key}");
        let open = inspector.module_folds[index];
        let field = ["mesh_path", "stretch", "flipbook", "collision"][index];
        let issue = issue.filter(|issue| issue.field.starts_with(field) || index == 0 && issue.field == "modules");
        let warning = issue.is_some() || index == 0 && mesh_problem.is_some();
        crate::insp_widgets::group_header(tree, state, parent, &id, warning.then_some((ic::TRIANGLE_ALERT, pk::WARN)), title, open, None);
        if !open { continue; }
        let body = section_body(tree, &format!("{id}::body"));
        compact_inspector_section(tree, body, width);
        let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
        tree.add_child(parent, body);
        let mut form = Form { tree, state, parent: body, width: width - left - right, panel_width: width, editable, issue };
        match key {
            "Mesh" => {
                let row = form.row(advanced::MESH, "Model", false);
                let mesh_ref = advanced::agreed(&values, |value| (value.mesh_guid, value.mesh_path.clone()));
                let has_mesh_asset = mesh_ref.as_ref().is_some_and(|(guid, path)| guid.is_some() || !path.trim().is_empty());
                let name = mesh_ref.map(|(guid, path)| {
                    if guid.is_none() && path.is_empty() { "None (Emitter Shape)".into() }
                    else { crate::canvas_preview::sprite_reference_label(guid, &path) }
                }).unwrap_or_else(|| "—".into());
                form.pick(row, advanced::MESH, &name, Some((ic::HEXAGON, pk::IC_MESH)));
                let mesh_ping = crate::insp_widgets::ping_icon_btn(form.tree, form.state, "Particle3DLocateMesh", has_mesh_asset,
                    if has_mesh_asset { "Locate Mesh in Project" } else { "No project mesh assigned" });
                form.tree.add_child(row, mesh_ping);
                form.toggle(advanced::DRAW_MESH, "Render Mesh", advanced::agreed(&values, |value| value.render_mesh));
                if let Some(reason) = mesh_problem { note(form.tree, body, "Particle3DMesh::warning", reason, form.width, pk::WARN, true); }
            }
            "Stretch" => form.module_number(&values, advanced::STRETCH, "Velocity Scale", " s"),
            "Collision" => {
                form.toggle(advanced::COLLISION, "Enabled", advanced::agreed(&values, |value| value.collision.enabled));
                form.module_number(&values, advanced::LAYERS, "Layer Mask", "");
                form.module_number(&values, advanced::BOUNCE, "Restitution", "");
                form.module_number(&values, advanced::RADIUS, "Radius Scale", "×");
            }
            _ => form.flipbook(&values),
        }
        if let Some(issue) = issue { note(form.tree, body, &format!("{id}::issue"), &issue.description(), form.width, pk::ERR, true); }
    }
}

fn playback(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let allowed = playback_allowed(state, app, entity);
    let row = kit::row(tree, "Particle3DPlayControls", 24.0, 4.0, [8.0, 0.0]);
    button(tree, state, row, PLAY_RESTART, "Restart", allowed);
    button(tree, state, row, PLAY_STOP, "Stop", allowed);
    tree.add_child(parent, row);
    if let Some(emitter) = app.world.get_resource::<ParticleRuntime3D>().and_then(|runtime| runtime.simulation().emitter(entity.to_bits())) {
        note(tree, parent, "Particle3DPlayCount", &format!("Live Particles: {}", emitter.stats.alive), width, pk::MUTED, false);
    }
    if allowed && (state.is_paused || state.code.debugger.paused.is_some()) {
        note(tree, parent, "Particle3DPlayPaused", "Commands apply on the next fixed step.", width, pk::MUTED, false);
    }
}

struct Form<'a> {
    tree: &'a mut UiTree,
    state: &'a EditorState,
    parent: UiNodeId,
    width: f32,
    panel_width: f32,
    editable: bool,
    issue: Option<&'a Issue>,
}

impl Form<'_> {
    fn label_width(&self) -> f32 { if self.panel_width >= 300.0 { crate::inspector_style::label_width(self.panel_width) } else { 80.0 } }

    fn row(&mut self, id: &str, label: &str, force_stack: bool) -> UiNodeId {
        let label_width = self.label_width();
        let stacked = force_stack || kit::measure(label, 12.0, FontKind::Sans) + 2.0 > label_width;
        let row = kit::row(self.tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
        if !label.is_empty() {
            let label = if stacked { kit::text(self.tree, format!("{id}::label"), label, 12.0, pk::TEXT, FontKind::Sans, Some(self.width)) }
                else { kit::text(self.tree, format!("{id}::label"), label, 12.0, pk::TEXT, FontKind::Sans, Some(label_width)) };
            self.tree.add_child(if stacked { self.parent } else { row }, label);
        }
        self.tree.add_child(self.parent, row);
        row
    }

    fn pick(&mut self, row: UiNodeId, id: &str, label: &str, icon: Option<(char, [f32; 4])>) {
        let open = self.state.open_menu == OpenMenu::CanvasPicker && self.state.canvas_picker.as_deref() == Some(id);
        let pick = picker_field(self.tree, self.state, id, icon, label, open);
        if !self.editable { self.tree.get_mut(pick).unwrap().kind = WidgetKind::Panel; }
        self.tree.add_child(row, pick);
    }

    fn input(&mut self, row: UiNodeId, field: &str, marker: &str, value: &str, unit: &str, editable: bool) {
        let id = format!("{}{field}", fields::PREFIX);
        let input = field_box(self.tree, &id, self.state.hovered == id);
        let draft = fields::display(self.state, field, value);
        let focused = editable && fields::current(self.state) == Some(field);
        let invalid = self.issue.is_some_and(|issue| issue.field == field || issue.field == fields::group(field)
            || field == fields::SHARED_RATE && issue.field == "rate_per_second");
        let style = self.tree.get(input).unwrap().style;
        self.tree.set_style(input, UiStyle { gap: 3.0, pad: Some([4.0, 0.0, 4.0, 0.0]),
            border_color: if invalid { pk::ERR } else if focused { pk::PINK } else { style.border_color }, ..style });
        if !editable { self.tree.get_mut(input).unwrap().kind = WidgetKind::Panel; }
        if !marker.is_empty() {
            let color = match marker { "X" => pk::AXIS_X, "Y" => pk::AXIS_Y, "Z" => pk::AXIS_Z, _ => pk::IC_CANVAS };
            let label = kit::text(self.tree, format!("{id}::marker"), marker, 10.0, if editable { color } else { pk::MUTED }, FontKind::Sans, None);
            self.tree.add_child(input, label);
        }
        let display = if focused {
            self.tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: draft.into(), placeholder: String::new(), focused: true,
                ime_preedit: self.state.ime_preedit.clone() }, UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), text_color: pk::HI,
                font_size: 12.0, text_align: TextAlign::Left, ..Default::default() })
        } else {
            let value = format!("{draft}{unit}");
            kit::text_grow(self.tree, format!("{id}::value"), &value, 12.0, if editable { pk::HI } else { pk::MUTED }, FontKind::Sans)
        };
        self.tree.add_child(input, display);
        self.tree.add_child(row, input);
    }

    fn number(&mut self, field: &str, title: &str, value: impl ToString, unit: &str) {
        let row = self.row(field, title, false);
        self.input(row, field, "", &value.to_string(), unit, self.editable);
    }

    fn module_number(&mut self, values: &[me_vfx::SerializedParticleModules3D], field: &str, title: &str, unit: &str) {
        let value = advanced::agreed(values, |value| advanced::read(value, field)).flatten();
        self.number(field, title, value.as_deref().unwrap_or("—"), if value.is_some() { unit } else { "" });
    }

    fn toggle(&mut self, id: &str, title: &str, checked: Option<bool>) {
        let row = self.row(id, title, false);
        let control = crate::insp_widgets::checkbox_value(self.tree, id, checked, self.editable);
        self.tree.add_child(row, control);
    }

    fn flipbook(&mut self, values: &[me_vfx::SerializedParticleModules3D]) {
        self.toggle(advanced::FLIPBOOK, "Enabled", advanced::agreed(values, |value| value.flipbook.enabled));
        let mode = advanced::agreed(values, advanced::mode);
        let row = self.row(advanced::MODE, "Playback", false);
        self.pick(row, advanced::MODE, mode.map_or("—", |index| advanced::MODE_NAMES[index]), None);
        match mode {
            Some(0) => self.module_number(values, advanced::CYCLES, "Cycles", ""),
            Some(1) => self.module_number(values, advanced::FPS, "Frame Rate", " fps"),
            _ => {}
        }
        let phase = advanced::agreed(values, advanced::phase);
        let row = self.row(advanced::PHASE, "Start Phase", false);
        self.pick(row, advanced::PHASE, phase.map_or("—", |index| advanced::PHASE_NAMES[index]), None);
        if phase == Some(0) { self.module_number(values, advanced::START, "Start Frame", ""); }
        self.toggle(advanced::WRAP, "Clamp", advanced::agreed(values, |value| value.flipbook.wrap == me_vfx::FlipbookWrap2D::Clamp));
        if let Some(frames) = advanced::agreed(values, |value| value.flipbook.frames.clone()) {
            for (index, frame) in frames.iter().enumerate() {
                let id = format!("{}{index}", advanced::FRAME);
                let row = self.row(&id, &format!("Frame {index}"), false);
                let reference = me_render::sprite_assets::SpriteReference { guid: frame.sprite_guid, path: frame.sprite_path.clone(), slice_id: frame.sprite_slice_id };
                self.pick(row, &id, &super::texture_name(&reference), None);
                let has_frame_sprite = !reference.is_empty();
                let ping = crate::insp_widgets::ping_icon_btn(self.tree, self.state, &format!("Particle3DFlipbookPing_{index}"), has_frame_sprite,
                    if has_frame_sprite { "Locate Sprite in Project" } else { "No sprite assigned" });
                self.tree.add_child(row, ping);
                button(self.tree, self.state, row, &format!("{}{index}", advanced::DELETE_FRAME), "Remove", self.editable);
            }
        } else {
            note(self.tree, self.parent, "Particle3DFlipbook::mixed", "Selected emitters have different frames.", self.width, pk::MUTED, true);
        }
        button(self.tree, self.state, self.parent, advanced::ADD_FRAME, "+ Frame",
            self.editable && values.iter().all(|value| value.flipbook.frames.len() < me_vfx::MAX_PARTICLE_FLIPBOOK_FRAMES));
    }

    fn vector<T: ToString, const N: usize>(&mut self, field: &str, label: &str, markers: [&str; N], values: [T; N], unit: &str) {
        let values = values.map(|value| value.to_string());
        // Measure committed text so typing and scrubbing cannot reflow the active controls.
        let value_widths = values.each_ref().map(|value| kit::measure(&format!("{value}{unit}"), 12.0, FontKind::Sans) + 12.0);
        let cell = value_widths.iter().zip(markers).fold(54.0_f32, |width, (&value, marker)| width.max(value + kit::measure(marker, 10.0, FontKind::Sans) + 5.0));
        let required = N as f32 * cell + N.saturating_sub(1) as f32 * 4.0;
        let inline = self.panel_width >= 260.0 && self.label_width() + 4.0 + required <= self.width;
        let shared = (required <= self.width).then(|| self.row(field, label, !inline));
        for (axis, ((value, marker), value_width)) in values.into_iter().zip(markers).zip(value_widths).enumerate() {
            let field = format!("{field}[{axis}]");
            let row = shared.unwrap_or_else(|| self.row(&field, &format!("{label} {marker}"), self.label_width() + 4.0 + value_width > self.width));
            self.input(row, &field, if shared.is_some() { marker } else { "" }, &value, unit, self.editable);
        }
    }

    fn main(&mut self, value: &ParticleSystem3D) {
        for (row_id, id, title, checked) in [
            ("Particle3DMainAwake", "Particle3DAwake", "Play on Awake", value.play_on_awake),
            ("Particle3DMainLoop", "Particle3DLoop", "Loop", value.looping),
        ] {
            let row = self.row(row_id, title, false);
            let toggle = crate::insp_widgets::checkbox_control(self.tree, id, checked, self.editable);
            self.tree.add_child(row, toggle);
        }
        self.number("duration", "Duration", value.duration, " s");
        self.number("seed", "Seed", value.seed, "");
        let row = self.row(SHAPE, "Shape", false);
        self.pick(row, SHAPE, SHAPES[shape_index(value.shape)].1, None);
        match value.shape {
            ParticleShape3D::Point => {}
            ParticleShape3D::Sphere { radius } => self.number("shape.radius", "Radius", radius, " u"),
            ParticleShape3D::Box { half_extents } => self.vector("shape.half_extents", "Half Extents", ["X", "Y", "Z"], half_extents, " u"),
        }
        let row = self.row(SPACE, "Simulation Space", false);
        self.pick(row, SPACE, SPACES[usize::from(value.simulation_space == ParticleSimulationSpace::Local)].1, None);
        self.vector("direction", "Direction", ["X", "Y", "Z"], value.direction, "");
        self.number("spread_degrees", "Spread Half Angle", value.spread_degrees, "°");
        self.vector("gravity", "Gravity", ["X", "Y", "Z"], value.gravity, "");
        self.vector("start_speed", "Speed", ["Min", "Max"], value.start_speed, " u/s");
        self.vector("lifetime", "Lifetime", ["Min", "Max"], value.lifetime, " s");
        self.vector("start_size", "Start Size", ["Min", "Max"], value.start_size, " u");
    }

    fn emission(&mut self, value: &ParticleSystem3D) {
        self.number("rate_per_second", "Rate", value.rate_per_second, " /s");
        let inline = self.panel_width >= 260.0 && self.width >= 266.0;
        for (index, burst) in value.bursts.iter().enumerate() {
            let base = format!("bursts[{index}]");
            let name = format!("Burst {}", index + 1);
            let row = self.row(&base, &name, false);
            let time = format!("{base}.time_seconds");
            let count = format!("{base}.count");
            if inline {
                self.input(row, &time, "Time", &burst.time_seconds.to_string(), " s", self.editable);
                self.input(row, &count, "Count", &burst.count.to_string(), "", self.editable);
            }
            button(self.tree, self.state, row, &format!("Particle3DDeleteBurst_{index}"), "Remove", self.editable);
            if !inline {
                self.number(&time, "Time", burst.time_seconds, " s");
                self.number(&count, "Count", burst.count, "");
            }
            if let Some(issue) = self.issue.filter(|issue| fields::group(&issue.field) == base) {
                note(self.tree, self.parent, &format!("{base}::issue"), &format!("{name} · {} · {}", if issue.field == time { "Time" } else { "Count" }, issue.reason),
                    self.width, pk::ERR, true);
            }
        }
        button(self.tree, self.state, self.parent, "Particle3DAddBurst", "+ Burst", self.editable && value.bursts.len() < 32);
    }

    fn over_lifetime(&mut self, value: &ParticleSystem3D) {
        for (id, title, color) in [("Particle3DColorCurve", "Color over Lifetime", true), ("Particle3DSizeCurve", "Size over Lifetime", false)] {
            button(self.tree, self.state, self.parent, id, title, self.editable);
            let graph = format!("{id}Preview");
            graph_named(self.tree, self.parent, &Curve::new_3d(value, color), &graph, [self.width, 32.0], false);
            let node = self.tree.iter().find_map(|(id, node)| (node.name == graph).then_some(id));
            if let Some(node) = node {
                self.tree.get_mut(node).unwrap().kind = WidgetKind::Panel;
            }
        }
    }

    fn renderer(&mut self, value: &ParticleSystem3D, problem: Option<&str>) {
        let reference = sprite_ref(value);
        let name = super::texture_name(&reference);
        let row = self.row(TEXTURE, "Texture", self.panel_width < 300.0 || !reference.is_empty());
        self.pick(row, TEXTURE, &name, problem.map(|_| (ic::TRIANGLE_ALERT, pk::WARN)));
        if !reference.is_empty() {
            let row = if self.panel_width < 260.0 { self.row("Particle3DTextureLocator", "", false) } else { row };
            button(self.tree, self.state, row, "Particle3DLocateTexture", "Locate", true);
        }
        if let Some(reason) = problem {
            note(self.tree, self.parent, "Particle3DTexture::warning", &format!("{reason}. Scene uses the white texture. Production Cook will fail."), self.width, pk::WARN, true);
        }
        let row = self.row(BLEND, "Blend", false);
        self.pick(row, BLEND, match value.blend_mode { ParticleBlendMode::Alpha => "Alpha", ParticleBlendMode::Additive => "Additive" }, None);
        self.number("max_particles", "Max Alive", value.max_particles, "");
        let row = self.row(BACKEND, "Simulation Backend", false);
        let backend_label = BACKENDS.iter().find(|&&(kind, _)| kind == value.simulation_backend).map_or("Auto", |&(_, label)| label);
        self.pick(row, BACKEND, backend_label, None);
        let status = &self.state.particle_3d_inspector.backend_status;
        if !status.is_empty() {
            let color = if status.starts_with("GPU Compute") { pk::HI } else { pk::MUTED };
            note(self.tree, self.parent, "Particle3DBackendStatus", status, self.width, color, true);
        }
    }
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [win_w, win_h]: [f32; 2]) {
    let inspector = &state.particle_3d_inspector;
    let Some(curve) = inspector.curve.as_ref().filter(|_| !state.is_playing) else { return; };
    let width = (win_w - 16.0).clamp(160.0, 430.0);
    let height = (win_h - 16.0).clamp(80.0, 428.0);
    let pop = tree.spawn(POPUP, WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), absolute_pos: Some([(win_w - width) * 0.5, (win_h - height) * 0.5]),
        popup: true, clip_children: true, fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER, border_width: 1.0,
        pad: Some([10.0, 8.0, 10.0, 8.0]), gap: 4.0, ..Default::default() });
    tree.add_child(root, pop);
    let heading = kit::row(tree, "Particle3DCurvePopup::heading", 24.0, 4.0, [0.0; 2]);
    let title = kit::text_grow(tree, "Particle3DCurvePopup::title", if curve.color() { "Color over Lifetime" } else { "Size over Lifetime" }, 13.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(heading, title);
    button(tree, state, heading, "Particle3DCurveClose", "×", true);
    tree.add_child(pop, heading);
    let scroll = tree.spawn(SCROLL, WidgetKind::Panel, UiStyle { flex_grow: 1.0, height: Some(0.0), clip_children: true, ..Default::default() });
    tree.add_child(pop, scroll);
    let width = width - 22.0;
    let content = tree.spawn(CONTENT, WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, -inspector.curve_scroll.get()]), width: Some(width), gap: 4.0, ..Default::default() });
    tree.add_child(scroll, content);
    graph_named(tree, content, curve, PLOT, [width, 116.0], true);
    note(tree, content, "Particle3DCurveContent::axes", if curve.color() { "Normalized Age 0–1" } else { "Normalized Age 0–1 · Multiplier 0–4" }, width, pk::MUTED, false);
    let toolbar = kit::row(tree, "Particle3DCurveContent::keys", 24.0, 4.0, [0.0; 2]);
    tree.add_child(content, toolbar);
    button(tree, state, toolbar, "Particle3DCurvePrevious", "←", curve.selected.is_some_and(|index| index > 0));
    button(tree, state, toolbar, "Particle3DCurveNext", "→", curve.selected.is_some_and(|index| index + 1 < curve.len()));
    let actions = if width >= 215.0 { toolbar } else {
        let row = kit::row(tree, "Particle3DCurveContent::actions", 24.0, 4.0, [0.0; 2]);
        tree.add_child(content, row);
        row
    };
    button(tree, state, actions, "Particle3DCurveInsert", "+ Key", curve.len() < curve.key_limit());
    button(tree, state, actions, "Particle3DCurveDelete", "Delete Key", curve.can_delete());
    let status = if curve.insert { "Choose an empty age on the graph".into() }
        else { curve.selected.map_or_else(|| "No keys".into(), |index| format!("Selected key {} of {}", index + 1, curve.len())) };
    note(tree, content, "Particle3DCurveContent::selection", &status, width, pk::TEXT, false);
    let issue = inspector.issue.as_ref();
    let mut form = Form { tree, state, parent: content, width, panel_width: width, editable: true, issue };
    if let Some((index, time)) = curve.selected.zip(curve.read("key.t")) {
        let row = form.row("Particle3DCurveAge", "Age", false);
        form.input(row, "key.t", "", &time, "", curve.can_move_key(index));
        if let Some(value) = curve.read("key.multiplier") { form.number("key.multiplier", "Multiplier", value, "×"); }
        if let Some(rgba) = curve.rgba() { form.vector("key.rgba", "Linear RGBA", ["R", "G", "B", "A"], rgba, ""); }
    }
    if let Some(issue) = issue { note(form.tree, content, "Particle3DCurveContent::issue", &issue.description(), width, pk::ERR, true); }
    let footer = kit::row(tree, "Particle3DCurvePopup::footer", 24.0, 6.0, [0.0; 2]);
    button(tree, state, footer, "Particle3DCurveCancel", "Cancel", true);
    button(tree, state, footer, "Particle3DCurveApply", "Apply", true);
    tree.add_child(pop, footer);
}

pub(crate) fn register_focus(tree: &mut UiTree, state: &EditorState, controls: &crate::workspace::final_controls::FinalControls) {
    let inspector = &state.particle_3d_inspector;
    let popup = inspector.curve.is_some();
    let mut order = inspector.order.borrow_mut();
    order.clear();
    inspector.curve_bounds.set(controls.particle_3d.rect(tree, SCROLL).unwrap_or_default());
    inspector.curve_scroll_max.set(controls.particle_3d.rect(tree, CONTENT).map_or(0.0, |content| (content.height - inspector.curve_bounds.get().height).max(0.0)));
    let mut focus = None;
    for (id, node) in controls.particle_3d.iter(tree) {
        let name = node.name.as_str();
        if !name.starts_with("Particle3D") || name.contains("::") || !matches!(node.kind, WidgetKind::Button { .. }) { continue; }
        let in_popup = name.starts_with("Particle3DCurve") || name.starts_with("Particle3DField_key.");
        if popup != in_popup { continue; }
        order.push((name.to_owned(), node.computed_rect));
        if inspector.focus.as_deref() == Some(name) { focus = Some((id, node.style)); }
    }
    order.sort_by(|a, b| {
        let section = |name: &str| match name { "Particle3DCurveClose" => 0, "Particle3DCurveCancel" | "Particle3DCurveApply" => 2, _ => 1 };
        section(&a.0).cmp(&section(&b.0)).then(a.1.y.total_cmp(&b.1.y)).then(a.1.x.total_cmp(&b.1.x))
    });
    // Keep Enabled after Main in the existing keyboard sequence.
    if let Some(enabled) = order.iter().position(|(id, _)| id == "Particle3DEnabled")
        && let Some(main) = order.iter().position(|(id, _)| id == "Particle3DFoldMain")
        && enabled < main
    {
        order[enabled..=main].rotate_left(1);
    }
    if let Some((node, style)) = focus {
        tree.set_style(node, UiStyle { border_width: 1.0, border_color: if style.border_color == pk::ERR { pk::ERR } else { pk::PINK }, ..style });
    }
}

fn reveal_delta(field: me_ui::UiRect, viewport: me_ui::UiRect) -> f32 {
    if field.y < viewport.y { field.y - viewport.y }
    else { (field.y + field.height - viewport.y - viewport.height).max(0.0) }
}

pub(crate) fn reveal(tree: &mut UiTree, state: &EditorState) -> bool {
    let inspector = &state.particle_3d_inspector;
    let (name, body, content, offset, max) = if let Some(name) = inspector.curve_reveal.take() {
        if matches!(name.as_str(), "Particle3DCurveClose" | "Particle3DCurveCancel" | "Particle3DCurveApply") { return false; }
        if inspector.curve.is_none() { return false; }
        (name, SCROLL, CONTENT, inspector.curve_scroll.get(), inspector.curve_scroll_max.get())
    } else if inspector.reveal.replace(false) {
        let Some(name) = inspector.focus.clone() else { return false; };
        (name, "InspectorBody", "InspectorContent", state.script_ui.reveal_scroll.get().unwrap_or(state.insp_scroll), f32::INFINITY)
    } else { return false; };
    let Some((field, viewport)) = find_rect(tree, &name).zip(find_rect(tree, body)) else { return false; };
    let delta = reveal_delta(field, viewport);
    if delta == 0.0 { return false; }
    let Some((node, style)) = tree.iter().find_map(|(id, node)| (node.name == content).then_some((id, node.style))) else { return false; };
    let limit = if max.is_finite() { (tree.get(node).unwrap().computed_rect.height - viewport.height).max(0.0) } else { max };
    let scroll = (offset + delta).clamp(0.0, limit);
    if body == SCROLL { inspector.curve_scroll.set(scroll); }
    else { state.script_ui.reveal_scroll.set(Some(scroll)); }
    tree.set_style(node, UiStyle { absolute_pos: Some([0.0, -scroll]), ..style });
    true
}

pub(crate) fn scroll(state: &mut EditorState, cursor: [f32; 2], delta: f32) -> bool {
    let inspector = &mut state.particle_3d_inspector;
    if inspector.curve.is_none() { return false; }
    if inspector.curve_bounds.get().contains(cursor[0], cursor[1]) {
        inspector.curve_scroll.set((inspector.curve_scroll.get() - delta * 26.0).clamp(0.0, inspector.curve_scroll_max.get()));
    }
    true
}
