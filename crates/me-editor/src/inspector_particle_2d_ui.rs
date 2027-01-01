//! Particle Inspector sections and responsive property rows.

use super::{COLOR, FOLDS, Issue, LIGHT_MODE_LIT, LIGHT_MODE_UNLIT, MENU, RING_CHOICES, RING_MODE, SPRITE, collision, fields, flipbook, ring_index, settings, sprite_ref, sub_emitters, trails};
use crate::{
    canvas_preview::SpriteAssetProblem,
    insp_widgets::{checkbox_control, color_swatch_btn, component_header_checkable, field_box, group_header, picker_field, section_body},
    kit, lighting_2d_actions, state::{EditorState, OpenMenu}, theme_ext::pk,
};
use me_app::App;
use me_ecs::Entity;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_vfx::{ParticleBlendMode, ParticleRingBuffer2D, ParticleSeed, ParticleShape, ParticleSimulationSpace, ParticleSortMode, ParticleSystem2D};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(live) = app.world.get::<ParticleSystem2D>(entity) else { return; };
    let authored = super::author_snapshot(state, entity, live);
    let invalid = authored.validate().err().map(Issue::from);
    let repairing = state.particle_inspector.repair.is_some();
    let writable = crate::particle_2d_ops::writable(state, entity);
    let editable = writable && (invalid.is_none() || repairing);
    let open = state.particle_inspector.folds[0];
    let value = if state.is_playing { authored } else { settings(state, app).unwrap_or(authored) };
    component_header_checkable(tree, state, parent, "Particle2DFoldComponent", "Particle2DEnabled", value.enabled,
        Some((ic::SPARKLES, pk::IC_CANVAS)), "Particle System 2D", open, MENU);
    if !editable { lock(tree, "Particle2DEnabled"); }
    if !writable { lock(tree, MENU); }
    if let Some(issue) = &invalid {
        note(tree, parent, "Particle2DInvalid", &format!("Invalid particle settings · {}", issue.description()), width - 16.0, pk::ERR, true);
    }
    if !open { return; }
    if state.particle_inspector.prefab.linked(entity) { button(tree, state, parent, crate::particle_prefab::PICKER, "Overrides", editable); }
    if state.is_playing {
        note(tree, parent, "Particle2DLocked", "Author fields locked during Play", width - 16.0, pk::MUTED, false);
    } else if !writable {
        note(tree, parent, "Particle2DLocked", "GameObject is locked", width - 16.0, pk::MUTED, false);
    } else if invalid.is_some() {
        let row = kit::row(tree, "Particle2DRepair::actions", 24.0, 6.0, [8.0, 8.0]);
        if repairing {
            button(tree, state, row, "Particle2DRepairCancel", "Cancel", true);
            button(tree, state, row, "Particle2DRepairApply", "Apply Repair", true);
        } else { button(tree, state, row, "Particle2DRepair", "Repair Parameters", true); }
        tree.add_child(parent, row);
    }
    let visible_issue = state.particle_inspector.issue.clone().or_else(|| value.validate().err().map(Issue::from));
    let groups = [
        ("Main", main as fn(&mut Form, &ParticleSystem2D)),
        ("Emission", emission), ("Shape & Motion", motion), ("Limit Velocity", limit_velocity), ("Appearance & Lifetime", appearance), ("Flipbook", flipbook::build),
        ("Collision", collision::build), ("Rendering", rendering), ("Sub Emitters", sub_emitters::build), ("Noise", noise),
    ];
    for (index, (title, build)) in groups.into_iter().enumerate() {
        if title == "Sub Emitters" {
            trails::build(tree, state, parent, width, value, editable, visible_issue.as_ref(), state.particle_inspector.prefab.differs(entity, me_scene::PrefabParticleField::Trails, authored));
        }
        let id = format!("Particle2DFold{}", FOLDS[index + 1]);
        let open = state.particle_inspector.folds[index + 1];
        let issue = visible_issue.as_ref().filter(|issue| group_of(&issue.field) == index);
        let flipbook = title == "Flipbook";
        if title == "Collision" {
            group_header(tree, state, parent, &id, None, title, open, Some(("Particle2DCollisionEnabled", value.collision.enabled)));
            if !editable { lock(tree, "Particle2DCollisionEnabled"); }
            let header = *tree.get(parent).unwrap().children.last().unwrap();
            let counts = collision::layers(state, app).unwrap_or_default();
            let exhausted = !state.is_playing && state.particle_preview.collision_budget().is_some_and(|(stats, _, _)| stats.exhausted());
            let mask = value.collision.collides_with;
            let badge = if !value.collision.enabled { "[Off]".into() } else if exhausted { "[Budget !]".into() }
                else if mask & counts.solid_mask() == 0 { if width < 260.0 { "[!]".into() } else { "[On · No Match]".into() } }
                else if width < 260.0 { "[On]".into() } else if mask == u32::MAX { "[On · All]".into() }
                else { format!("[On · {}]", mask.count_ones()) };
            let node = kit::text(tree, "Particle2DFoldCollision::badge", &badge, 10.0, if badge.contains('!') || badge.contains("No Match") { pk::WARN } else { pk::MUTED }, FontKind::Sans, None);
            tree.add_child(header, node);
        } else if title == "Limit Velocity" {
            group_header(tree, state, parent, &id, None, title, open, Some(("Particle2DLimitVelocityEnabled", value.limit_velocity.enabled)));
            if !editable { lock(tree, "Particle2DLimitVelocityEnabled"); }
        } else if title == "Noise" {
            group_header(tree, state, parent, &id, None, title, open, Some(("Particle2DNoiseEnabled", value.noise.enabled)));
            if !editable { lock(tree, "Particle2DNoiseEnabled"); }
        } else { group_header(tree, state, parent, &id, if flipbook { Some((ic::LAYERS, pk::IC_CANVAS)) } else { issue.map(|_| (ic::CIRCLE_X, pk::ERR)) }, title, open, None); }
        if flipbook && state.particle_inspector.prefab.differs(entity, me_scene::PrefabParticleField::Flipbook, authored) {
            let header = *tree.get(parent).unwrap().children.last().unwrap();
            flipbook::mark_override(tree, header);
        }
        if let Some(issue) = issue {
            note(tree, parent, &format!("{id}::issue"), &issue.description(), width - 16.0, pk::ERR, false);
        }
        if open {
            let body = section_body(tree, &format!("{id}::body"));
            crate::insp_widgets::compact_inspector_section(tree, body, width);
            let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
            tree.add_child(parent, body);
            build(&mut Form { tree, app, state, body, entity, width, inner: width - left - right, editable, issue }, value);
        }
    }
}

pub(super) fn group_of(field: &str) -> usize {
    if field.starts_with("trails.") { usize::MAX }
    else if field.starts_with("bursts") || field == "rate_per_second" { 1 }
    else if ["shape", "direction_degrees", "start_speed", "acceleration"].iter().any(|prefix| field.starts_with(prefix)) { 2 }
    else if field.starts_with("limit_velocity.") { 3 }
    else if ["lifetime", "start_size", "start_color", "size_curve", "color_gradient", "key."].iter().any(|prefix| field.starts_with(prefix)) { 4 }
    else if field.starts_with("flipbook.") { 5 }
    else if field.starts_with("collision.") { 6 }
    else if field.starts_with("sprite") || field == "order_in_layer" { 7 }
    else if field == "trigger_only" || field.starts_with("sub_emitters.") { 8 }
    else if field.starts_with("noise.") { 9 }
    else { 0 }
}

pub(super) struct Form<'a> {
    pub(super) tree: &'a mut UiTree,
    pub(super) app: &'a App,
    pub(super) state: &'a EditorState,
    pub(super) entity: Entity,
    pub(super) body: UiNodeId,
    pub(super) width: f32,
    pub(super) inner: f32,
    pub(super) editable: bool,
    issue: Option<&'a Issue>,
}

impl Form<'_> {
    pub(super) fn field(&mut self, title: &str, field: &str, value: impl ToString) {
        self.fields(title, &[(field, "", value.to_string())]);
    }

    fn fields(&mut self, title: &str, fields: &[(&str, &str, String)]) {
        field_group(self.tree, self.state, self.body, self.width, title, fields, self.editable);
        if let Some(issue) = self.issue.filter(|issue| fields.iter().any(|(field, _, _)| *field == issue.field)) {
            self.note(&format!("{}-issue", issue.field), &issue.description(), pk::ERR, true);
        }
    }

    pub(super) fn field_issue(&mut self, field: &str) {
        if let Some(issue) = self.issue.filter(|issue| issue.field == field) {
            self.note(&format!("{field}-issue"), &issue.description(), pk::ERR, true);
        }
    }

    fn pair<T: ToString>(&mut self, title: &str, field: &str, labels: [&str; 2], [a, b]: [T; 2]) {
        self.fields(title, &[(&format!("{field}[0]"), labels[0], a.to_string()), (&format!("{field}[1]"), labels[1], b.to_string())]);
    }

    pub(super) fn check(&mut self, id: &str, title: &str, checked: bool) {
        self.check_enabled(id, title, checked, true);
    }

    fn check_enabled(&mut self, id: &str, title: &str, checked: bool, enabled: bool) {
        let row = property(self.tree, self.body, id, title, self.width);
        let check = checkbox_control(self.tree, id, checked, self.editable && enabled);
        self.tree.add_child(row, check);
    }

    pub(super) fn pick(&mut self, id: &str, title: &str, value: &str, lead: Option<(char, [f32; 4])>) -> UiNodeId {
        let row = property(self.tree, self.body, id, title, self.width);
        let open = (self.state.open_menu == OpenMenu::CanvasPicker && self.state.canvas_picker.as_deref() == Some(id))
            || (self.state.open_menu == OpenMenu::ParticleCollisionLayers && id == collision::MASK);
        let node = picker_field(self.tree, self.state, id, lead, value, open);
        if !self.editable { self.tree.get_mut(node).unwrap().kind = WidgetKind::Panel; }
        self.tree.add_child(row, node);
        node
    }

    pub(super) fn note(&mut self, id: &str, value: &str, color: [f32; 4], error: bool) { note(self.tree, self.body, &format!("Particle2D::note-{id}"), value, self.inner, color, error); }
}

fn main(form: &mut Form, value: &ParticleSystem2D) {
    form.field("Duration (s)", "duration", value.duration);
    form.note("duration", "Automatic emission duration.", pk::MUTED, false);
    form.check("Particle2DLoop", "Loop", value.looping);
    form.check_enabled("Particle2DPrewarm", "Prewarm", value.prewarm, value.looping && !value.trigger_only);
    let help = match (value.looping, value.trigger_only) {
        (true, false) => "Simulate one emission cycle before playback, up to 600 fixed steps.",
        (false, false) => "Enable Loop to use Prewarm.",
        (true, true) => "Turn off Trigger Only to use Prewarm.",
        (false, true) => "Enable Loop and turn off Trigger Only to use Prewarm.",
    };
    form.note("prewarm", help, pk::MUTED, false);
    form.check("Particle2DAwake", "Play On Awake", value.play_on_awake);
    form.field("Max Particles", "max_particles", value.max_particles);
    form.note("capacity", "Emitter limit · session budget 262144", pk::MUTED, false);
    ring_buffer(form, value.ring_buffer);
    form.pick("Particle2DSpace", "Simulation Space", if value.simulation_space == ParticleSimulationSpace::Local { "Local" } else { "World" }, None);
    let fixed = matches!(value.seed, ParticleSeed::Fixed(_));
    form.pick("Particle2DSeedMode", "Seed Mode", if fixed { "Fixed" } else { "Random On Play" }, None);
    if let ParticleSeed::Fixed(seed) = value.seed { form.field("Fixed Seed", "seed", seed); }
    else { form.note("seed", "Chosen at session start", pk::MUTED, false); }
}

fn ring_buffer(form: &mut Form, mode: ParticleRingBuffer2D) {
    form.pick(RING_MODE, "Ring Buffer Mode", RING_CHOICES[ring_index(mode)], None);
    let help = match mode {
        ParticleRingBuffer2D::Disabled => "Particles expire at the end of their lifetime.",
        ParticleRingBuffer2D::PauseUntilReplaced => "Particles freeze at the end of their lifetime. A full buffer replaces the oldest particle.",
        ParticleRingBuffer2D::LoopUntilReplaced { .. } => "Particle age loops in the range. A full buffer replaces the oldest particle.",
    };
    form.note("ring-buffer-mode", help, pk::MUTED, false);
    let ParticleRingBuffer2D::LoopUntilReplaced { start, end } = mode else { return; };
    let title = kit::text(form.tree, "Particle2DLoopRange::title", "Loop Range", 12.0, pk::TEXT, FontKind::Sans, None);
    form.tree.add_child(form.body, title);
    let narrow = form.width < 260.0;
    let row = kit::row(form.tree, "Particle2DLoopRange::row", 24.0, 5.0, [0.0, 0.0]);
    form.tree.add_child(form.body, row);
    for (index, (field, (marker, value))) in fields::LOOP_RANGE.into_iter().zip([("Start", start), ("End", end)]).enumerate() {
        let row = if narrow && index != 0 {
            let row = kit::row(form.tree, "Particle2DLoopRange::end-row", 24.0, 5.0, [0.0, 0.0]);
            form.tree.add_child(form.body, row);
            row
        } else { row };
        let input = numeric_input(form.tree, form.state, field, marker, &value.to_string(), form.editable);
        form.tree.add_child(row, input);
    }
    form.note("loop-range", "Lifetime fraction (0–1). Start is included. End is excluded.", pk::MUTED, false);
    if form.state.particle_inspector.loop_draft.invalid.into_iter().any(|invalid| invalid) {
        form.note("loop-range-error", fields::LOOP_ERROR, pk::WARN, true);
    }
}

fn limit_velocity(form: &mut Form, value: &ParticleSystem2D) {
    let limit = value.limit_velocity;
    form.editable &= limit.enabled;
    let units = match value.simulation_space {
        ParticleSimulationSpace::Local => "Local units/s. World speed can exceed this limit when scaled.",
        ParticleSimulationSpace::World => "World units/s.",
    };
    for (index, (title, number, help)) in [
        ("Speed Limit", limit.speed_limit, units),
        ("Dampen", limit.dampen, "Excess removed per fixed step. 0 = no limit applied. 1 = clamp to Speed Limit."),
    ].into_iter().enumerate() {
        let field = fields::LIMIT_FIELDS[index];
        form.field(title, field, number);
        form.note(&format!("{field}-help"), help, pk::MUTED, false);
        if let Some(error) = form.state.particle_inspector.limit_errors[index].as_deref() {
            form.note(&format!("{field}-error"), error, pk::ERR, true);
        }
    }
    if !limit.enabled { form.note("limit-velocity-off", "Enable Limit Velocity to edit these values.", pk::MUTED, false); }
}

fn noise(form: &mut Form, value: &ParticleSystem2D) {
    form.note("noise-space", "Simulation Space sets the sample coordinates and force direction.", pk::MUTED, false);
    form.editable &= value.noise.enabled;
    form.field("Strength", "noise.strength", value.noise.strength);
    form.field("Frequency", "noise.frequency", value.noise.frequency);
    form.field("Seed", "noise.seed", value.noise.seed);
}

fn emission(form: &mut Form, value: &ParticleSystem2D) {
    form.field("Rate over Time (/s)", "rate_per_second", value.rate_per_second);
    if value.rate_per_second == 0.0 { form.note("rate", "Bursts still run", pk::MUTED, false); }
    for (index, burst) in value.bursts.iter().enumerate() {
        let title = format!("Burst {}", index + 1);
        let time = format!("bursts[{index}].time_seconds");
        let count = format!("bursts[{index}].count");
        form.fields(&title, &[(&time, "Time", burst.time_seconds.to_string()), (&count, "Count", burst.count.to_string())]);
        button(form.tree, form.state, form.body, &format!("Particle2DDeleteBurst_{index}"), &format!("Remove {title}"), form.editable);
    }
    button(form.tree, form.state, form.body, "Particle2DAddBurst", "Add Burst", form.editable && value.bursts.len() < 64);
}

fn motion(form: &mut Form, value: &ParticleSystem2D) {
    let shape = match value.shape { ParticleShape::Point => "Point", ParticleShape::Box { .. } => "Box", ParticleShape::Disk { .. } => "Disk" };
    form.pick("Particle2DShape", "Shape", shape, None);
    match value.shape {
        ParticleShape::Point => {}
        ParticleShape::Box { half_extents } => {
            form.pair("Half Extents", "shape.half_extents", ["X", "Y"], half_extents);
            let zeros = half_extents.iter().filter(|&&extent| extent == 0.0).count();
            if zeros > 0 { form.note("box", if zeros == 2 { "Shape degenerates to a point" } else { "Shape degenerates to a line segment" }, pk::MUTED, false); }
        }
        ParticleShape::Disk { inner_radius, radius } => {
            if form.width < 260.0 {
                form.field("Inner Radius", "shape.inner_radius", inner_radius);
                form.field("Radius", "shape.radius", radius);
            } else {
                form.fields("Disk Radii", &[("shape.inner_radius", "Inner", inner_radius.to_string()), ("shape.radius", "Outer", radius.to_string())]);
            }
            if radius == 0.0 && inner_radius == 0.0 { form.note("disk", "Shape degenerates to a point", pk::MUTED, false); }
            else if inner_radius == radius { form.note("disk", "Shape degenerates to a circumference", pk::MUTED, false); }
        }
    }
    form.pair("Direction (°)", "direction_degrees", ["Min", "Max"], value.direction_degrees);
    form.note("direction", "Counterclockwise from local +X", pk::MUTED, false);
    form.pair("Start Speed", "start_speed", ["Min", "Max"], value.start_speed);
    form.pair("Acceleration", "acceleration", ["X", "Y"], value.acceleration);
}

fn appearance(form: &mut Form, value: &ParticleSystem2D) {
    form.pair("Lifetime (s)", "lifetime", ["Min", "Max"], value.lifetime);
    form.pair("Start Size", "start_size", ["Min", "Max"], value.start_size);
    swatch(form.tree, form.state, form.body, form.width, COLOR, "Start Color", value.start_color, form.editable);
    rgba_fields(form.tree, form.state, form.body, form.width, "start_color", value.start_color, form.editable);
    if let Some(issue) = form.issue.filter(|issue| issue.field.starts_with("start_color")) {
        form.note("start_color", &issue.description(), pk::ERR, true);
    }
    form.note("size", "Size is the quad side length. Zero size or alpha still uses capacity.", pk::MUTED, false);
    for (id, title, count) in [("Particle2DSizeCurve", "Size over Lifetime", value.size_curve.len()), ("Particle2DColorCurve", "Color over Lifetime", value.color_gradient.len())] {
        let row = property(form.tree, form.body, id, title, form.width);
        let label = format!("{count} {}", if count == 1 { "key" } else { "keys" });
        button(form.tree, form.state, row, id, &label, form.editable);
        if let Some(issue) = form.issue.filter(|issue| issue.field.starts_with(if id == "Particle2DSizeCurve" { "size_curve" } else { "color_gradient" })) {
            form.note(id, &issue.description(), pk::ERR, true);
        }
    }
}

pub(super) fn ping_sprite(state: &mut EditorState, app: &App) {
    let Some(reference) = super::inspected_sprite(state, app) else { return; };
    let Some(source) = crate::canvas_preview::resolve_sprite_source(state, reference.guid, &reference.path) else { return; };
    let Some(parent) = source.parent() else { return; };
    let key = state.project_sprite_sources.get(&source)
        .map(|sprite| me_asset::SpriteKey { guid: sprite.guid, slice_id: reference.slice_id })
        .filter(|key| key.slice_id != 0 && state.project_slice_is_current(&source, *key));
    use crate::project_panel::rows::Cursor;
    state.open_dock_panel("project", "Project", &["tile_palette", "console"]);
    state.project_search.clear();
    state.project_type_filter = crate::state::AssetTypeFilter::All;
    state.open_folder(parent.to_owned());
    state.selected_asset = Some(source.clone());
    state.project_sprite_slice = key.map_or(0, |key| {
        state.expanded_project_sprites.insert(key.guid);
        key.slice_id
    });
    let cursor = match key {
        Some(key) => Cursor::Slice { path: source, key },
        None => Cursor::Asset(source),
    };
    crate::project_panel::selection::single(state, cursor.clone());
    state.project_keyboard_cursor = Some(cursor);
    state.focus_panel = crate::state::FocusPanel::Project;
    state.script_ui.project_reveal.set(true);
}

fn rendering(form: &mut Form, value: &ParticleSystem2D) {
    let reference = sprite_ref(value);
    let source = crate::canvas_preview::sprite_preview_source_slice(form.state, reference.guid, &reference.path, reference.slice_id);
    let diagnostic = form.state.particle_inspector.sprite_diagnostic.as_ref().filter(|(resolved, _)| *resolved == reference);
    let missing = source.is_none() && !reference.is_empty() || matches!(diagnostic, Some((_, SpriteAssetProblem::Missing(_))));
    let label = if reference.is_empty() { "None (Solid Quad)".into() } else if missing { "Missing Sprite".into() }
        else {
            let path = source.as_deref().unwrap();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let slice = crate::canvas_preview::asset_meta(path).and_then(|meta| meta.sprite.slices.into_iter().find(|slice| slice.id == reference.slice_id));
            slice.map_or_else(|| name.to_string(), |slice| format!("{name} / {} #{}", slice.name, slice.id))
        };
    let picker = form.pick(SPRITE, "Sprite", &label, missing.then_some((ic::CIRCLE_X, pk::ERR)));
    if let Some(path) = source.as_deref()
        && let Some(meta) = crate::canvas_preview::asset_meta(path)
        && let Some(view_id) = crate::timeline_2d_panel::thumbnail_id(form.state, meta.guid, reference.slice_id) {
        let thumbnail = form.tree.spawn("Particle2DSprite::thumbnail", WidgetKind::ViewportSlot { view_id, title: String::new() }, UiStyle {
            width: Some(23.0), height: Some(23.0), flex_shrink: 0.0, corner_radius: 0.0, ..Default::default()
        });
        form.tree.add_child(picker, thumbnail);
    }
    let ping = !reference.is_empty() && crate::canvas_preview::resolve_sprite_source(form.state, reference.guid, &reference.path).is_some();
    button(form.tree, form.state, form.body, "Particle2DPing", "Ping", ping);
    if value.flipbook.is_active() { flipbook::outer_sprite_note(form, value.flipbook.frames.len()); }
    if missing {
        let guid = reference.guid.map_or_else(|| "None".into(), |guid| guid.to_string());
        form.note("spriteMissing", &format!("Missing Sprite · GUID {guid} · Path {} · Slice #{}", reference.path, reference.slice_id), pk::ERR, true);
    }
    match diagnostic {
        Some((_, SpriteAssetProblem::Missing(reason))) => form.note("spriteReason", reason, pk::ERR, false),
        Some((_, SpriteAssetProblem::SourceFallback(reason))) => form.note("spriteReason", &format!("Source Sprite fallback · {reason}"), pk::WARN, false),
        None => {}
    }
    if let Some(issue) = form.issue.filter(|issue| issue.field == "sprite_path") {
        form.note("spritePath", &issue.description(), pk::ERR, true);
    }
    let (layer, order) = crate::inspector_sorting_group::renderer_scope(form.tree, form.state, form.body, &form.app.world, form.entity, (&value.sorting_layer, value.order_in_layer), form.width);
    form.pick("Particle2DLayer", layer, &value.sorting_layer, None);
    form.field(order, "order_in_layer", value.order_in_layer);
    light_mode(form, value, missing);
    form.pick("Particle2DSort", "Sort Mode", if value.sort_mode == ParticleSortMode::OldestFirst { "Oldest First" } else { "Youngest First" }, None);
    form.pick("Particle2DBlend", "Blend", if value.blend_mode == ParticleBlendMode::Alpha { "Alpha" } else { "Additive" }, None);
    let backend_label = match value.simulation_backend {
        me_vfx::ParticleSimulationBackend2D::Cpu => "CPU",
        me_vfx::ParticleSimulationBackend2D::Auto => "Auto",
        me_vfx::ParticleSimulationBackend2D::Gpu => "GPU",
    };
    form.pick("Particle2DSimBackend", "Simulation Backend", backend_label, None);
    let gpu = &form.state.particle_inspector.gpu_preview;
    let selected = gpu.is_selected(form.entity);
    let disabled = me_vfx::gpu_mirror_block_reason(value);
    let label = if selected { "GPU Preview for Play · On" } else { "GPU Preview for Play · Off" };
    button(form.tree, form.state, form.body, "Particle2DGpuPreview", label, !form.state.is_playing && (selected || form.editable && disabled.is_none()));
    let status = if form.state.is_playing && selected && !gpu.status.is_empty() { gpu.status.clone() }
        else if let Some(reason) = disabled { reason.into() }
        else { "Editor Play only · CPU gameplay and Edit preview".into() };
    form.note("gpuPreview", &status, pk::MUTED, true);
}

fn light_mode(form: &mut Form, value: &ParticleSystem2D, missing: bool) {
    let row = property(form.tree, form.body, "Particle2DLightMode", "Light Mode", form.width);
    let lit = !value.light_mode.is_unlit();
    for (id, label, active) in [(LIGHT_MODE_LIT, "Lit", lit), (LIGHT_MODE_UNLIT, "Unlit", !lit)] {
        crate::inspector_lighting_2d::button(form.tree, form.state, row, id, label, active, pk::PINK, form.editable);
        if !form.editable { lock(form.tree, id); }
    }
    if !lit || missing { return; }
    let mut active = lighting_2d_actions::lights(&form.app.world).filter(|(entity, light)| lighting_2d_actions::active(form.app, *entity, light)).peekable();
    let root = crate::inspector_sorting_group::light_root(&form.app.world, form.entity);
    let layer = root.as_ref().map_or(value.sorting_layer.as_str(), |(_, layer)| *layer);
    if let Some((name, _)) = root { form.note("rootLight", &format!("Lit via root SortingGroup '{name}' (layer '{layer}')."), if active.peek().is_none() { pk::WARN } else { pk::INFO }, false); }
    let bit = me_render::lighting_2d::sorting_layer_bit(layer);
    if active.peek().is_none() {
        form.note("lightMode", "Zero-Light Passthrough active: renders at 100% albedo until a Light 2D is enabled.", pk::MUTED, false);
    } else if !active.any(|(_, light)| light.intensity > 0.0 && light.color.iter().any(|v| *v > 0.0) && light.target_sorting_layers.bits() & bit != 0) {
        form.note("lightMode", &format!("Sorting layer '{layer}' receives 0 light (renders pitch black)."), pk::WARN, false);
    }
}

fn lock(tree: &mut UiTree, name: &str) {
    let node = tree.iter().find_map(|(id, node)| (node.name == name).then_some(id));
    if let Some(node) = node { tree.get_mut(node).unwrap().kind = WidgetKind::Panel; }
}

fn property(tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, width: f32) -> UiNodeId {
    let trail = id.starts_with("Particle2DField_trails.");
    let label_width = if trail { 136.0 } else if width < 260.0 { 76.0 } else if width < 300.0 { 91.0 } else { 120.0 };
    let stacked = (width < 260.0 && (id == RING_MODE || id.starts_with("Particle2DField_limit_velocity.") || id.starts_with("Particle2DField_collision.")))
        || (width < 300.0 && (trail || id.starts_with("Particle2DField_noise.") || kit::measure(title, 12.0, FontKind::Sans) + 2.0 > label_width));
    let label = kit::text(tree, format!("{id}::label"), title, 12.0, pk::TEXT, FontKind::Sans, if stacked { None } else { Some(label_width) });
    let row = kit::row(tree, format!("{id}::row"), 24.0, 5.0, [0.0, 0.0]);
    if stacked { tree.add_child(parent, label); } else { tree.add_child(row, label); }
    tree.add_child(parent, row);
    row
}

pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, enabled: bool) {
    let btn = kit::text_btn(tree, state, id, None, title, false, 24.0, false, false, if enabled { pk::TEXT } else { pk::DIM });
    if !enabled { tree.get_mut(btn).unwrap().kind = WidgetKind::Panel; }
    tree.add_child(parent, btn);
}

pub(super) fn swatch(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, id: &str, title: &str, rgba: [f32; 4], editable: bool) {
    let row = property(tree, parent, id, title, width);
    let swatch = color_swatch_btn(tree, state, id, rgba.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }));
    if !editable { tree.get_mut(swatch).unwrap().kind = WidgetKind::Panel; }
    tree.add_child(row, swatch);
}

pub(super) fn rgba_fields(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, field: &str, rgba: [f32; 4], editable: bool) {
    let ids = [0, 1, 2, 3].map(|axis| format!("{field}[{axis}]"));
    for (row, labels) in [["R", "G"], ["B", "A"]].into_iter().enumerate() {
        let index = row * 2;
        field_group(tree, state, parent, width, if row == 0 { "Linear RGBA" } else { "" },
            &[(&ids[index], labels[0], rgba[index].to_string()), (&ids[index + 1], labels[1], rgba[index + 1].to_string())], editable);
    }
}

pub(super) fn field_group(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, title: &str, fields: &[(&str, &str, String)], editable: bool) {
    let split = fields.len() > 1 && width < 260.0;
    let mut shared_row = None;
    for (field, marker, value) in fields {
        let id = format!("{}{field}", fields::PREFIX);
        let label = if split { format!("{title} {marker}").trim().to_owned() } else { title.to_owned() };
        let row = if let Some(row) = shared_row { row } else {
            let row = property(tree, parent, &id, &label, width);
            if !split { shared_row = Some(row); }
            row
        };
        let input = numeric_input(tree, state, field, if split { "" } else { marker }, value, editable);
        tree.add_child(row, input);
    }
}

pub(super) fn numeric_input(tree: &mut UiTree, state: &EditorState, field: &str, marker: &str, value: &str, editable: bool) -> UiNodeId {
    let id = format!("{}{field}", fields::PREFIX);
    let input = field_box(tree, &id, state.hovered == id);
    if !editable { tree.get_mut(input).unwrap().kind = WidgetKind::Panel; }
    let focused = editable && fields::current(state) == Some(field);
    let invalid = state.particle_inspector.issue.as_ref().is_some_and(|issue| issue.field == field)
        || fields::limit_field(field).is_some_and(|index| state.particle_inspector.limit_errors[index].is_some())
        || fields::loop_field(field).is_some_and(|index| state.particle_inspector.loop_draft.invalid[index]);
    if focused || invalid {
        let style = tree.get(input).unwrap().style;
        tree.set_style(input, UiStyle { border_color: if invalid { pk::ERR } else { pk::PINK }, ..style });
    }
    if !marker.is_empty() {
        let style = tree.get(input).unwrap().style;
        tree.set_style(input, UiStyle { gap: 3.0, pad: Some([4.0, 0.0, 4.0, 0.0]), ..style });
        let prefix = kit::text(tree, format!("{id}::axis"), marker, 10.0, pk::IC_CANVAS, FontKind::Sans, None);
        tree.add_child(input, prefix);
    }
    let value = fields::display(state, field, value);
    let text = if focused {
        tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: value.into(), placeholder: String::new(), focused: true,
            ime_preedit: state.ime_preedit.clone() }, UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), text_color: pk::HI, font_size: 12.0, text_align: TextAlign::Left, ..Default::default() })
    } else { kit::text_grow(tree, format!("{id}::value"), value, 12.0, if editable { pk::HI } else { pk::MUTED }, FontKind::Sans) };
    tree.add_child(input, text);
    input
}

pub(crate) fn note(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4], error: bool) {
    let width = (width - 16.0 - if error { 18.0 } else { 0.0 }).max(32.0);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && kit::measure(&format!("{line} {word}"), 11.0, FontKind::Sans) > width { lines.push(std::mem::take(&mut line)); }
        if !line.is_empty() { line.push(' '); }
        if kit::measure(word, 11.0, FontKind::Sans) <= width {
            line.push_str(word);
            continue;
        }
        for character in word.chars() {
            line.push(character);
            if kit::measure(&line, 11.0, FontKind::Sans) > width {
                line.pop();
                lines.push(std::mem::take(&mut line));
                line.push(character);
            }
        }
    }
    if !line.is_empty() { lines.push(line); }
    for (index, line) in lines.iter().enumerate() {
        let row = kit::row(tree, format!("{id}::line-{index}"), 17.0, 3.0, [8.0, 8.0]);
        if error {
            let icon = if index == 0 { kit::icon(tree, format!("{id}::icon"), ic::CIRCLE_X, 11.0, color) } else { kit::fixed(tree, format!("{id}::pad-{index}"), 15.0, 1.0) };
            tree.add_child(row, icon);
        }
        let label = kit::text_grow(tree, format!("{id}::text-{index}"), line, 11.0, color, FontKind::Sans);
        tree.add_child(row, label);
        tree.add_child(parent, row);
    }
}
