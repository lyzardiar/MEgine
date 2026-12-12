//! Collision Inspector and captured slider drafts.

use super::{change, editable, fields, settings, ui::{self, Form}};
use crate::{kit, state::EditorState, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_ui::{FontKind, UiRect, UiStyle, UiTree, WidgetKind};
use me_vfx::{ParticleCollision2D, ParticleSystem2D};

#[path = "inspector_particle_2d_collision_popup.rs"]
pub(crate) mod popup;

const SLIDER: &str = "Particle2DSlider_collision.";
pub(super) const MASK: &str = "Particle2DCollisionMask";
const FLOAT_FIELDS: [(&str, &str, f32); 4] = [
    ("radius_scale", "Radius Scale", 2.0),
    ("restitution", "Bounce (Restitution)", 1.0),
    ("dampen", "Dampen (Tangent Loss)", 1.0),
    ("lifetime_loss", "Lifetime Loss", 1.0),
];

#[derive(Default)]
pub(super) struct State {
    drag: Option<Drag>,
    pub(super) popup: Option<popup::Draft>,
}

struct Drag {
    owner: Entity,
    field: usize,
    rect: UiRect,
    value: f32,
    original: Option<crate::particle_preview::ParticlePreview>,
}

pub(crate) fn preview_override(state: &EditorState, entity: Entity, mut collision: ParticleCollision2D) -> Option<ParticleCollision2D> {
    let drag = state.particle_inspector.collision.drag.as_ref()?;
    if drag.owner != entity || state.inspected_entity() != Some(entity) || !collision.enabled { return None; }
    *floats(&mut collision)[drag.field] = drag.value;
    Some(collision)
}

fn floats(c: &mut ParticleCollision2D) -> [&mut f32; 4] {
    [&mut c.radius_scale, &mut c.restitution, &mut c.dampen, &mut c.lifetime_loss]
}

pub(super) fn read(mut c: ParticleCollision2D, field: &str) -> Option<String> {
    if let Some(i) = FLOAT_FIELDS.iter().position(|(key, _, _)| *key == field) {
        return Some(floats(&mut c)[i].to_string());
    }
    Some(match field {
        "max_bounces_per_step" => c.max_bounces_per_step.to_string(),
        "max_queries_per_step" => c.max_queries_per_step.to_string(),
        _ => return None,
    })
}

pub(super) fn assign(c: &mut ParticleCollision2D, full: &str, field: &str, raw: &str) -> Result<(), super::Issue> {
    if let Some(i) = FLOAT_FIELDS.iter().position(|(key, _, _)| *key == field) {
        *floats(c)[i] = fields::parse_f32(full, raw)?;
    } else {
        match field {
            "max_bounces_per_step" => c.max_bounces_per_step = fields::parse(full, raw, "enter an integer from 1 to 4")?,
            "max_queries_per_step" => c.max_queries_per_step = fields::parse(full, raw, "enter an integer from 1 to 65536")?,
            _ => return Err(super::Issue::new(full, "unknown collision field")),
        }
    }
    Ok(())
}

pub(super) fn build(form: &mut Form, value: &ParticleSystem2D) {
    let mut c = preview_override(form.state, form.entity, value.collision).unwrap_or(value.collision);
    let enabled = form.editable;
    form.editable &= c.enabled || form.state.particle_inspector.repair.is_some();
    form.pick(MASK, "Collides With", &popup::summary(c.collides_with),
        (c.collides_with == 0).then_some((me_ui::icons::lucide::TRIANGLE_ALERT, pk::WARN)));
    for (i, (key, title, max)) in FLOAT_FIELDS.into_iter().enumerate() {
        let value = *floats(&mut c)[i];
        let color = if c.lifetime_loss == 1.0 && matches!(i, 1 | 2) { pk::MUTED } else { pk::PINK };
        slider_field(form, key, title, value, max, color);
        match i {
            0 => form.note("radius", if value == 0.0 { "Zero-radius raycast (intersect_ray)" }
                else { "Disc sweep radius = 0.5 × min(size.x, size.y) × scale" }, pk::MUTED, false),
            1 if value == 0.0 => form.note("bounce", "Slide on surface (vn' = 0)", pk::MUTED, false),
            1 if value == 1.0 => form.note("bounce", "Full elastic reflection", pk::MUTED, false),
            3 if value == 1.0 => {
                ui::note(form.tree, form.body, "Particle2DCollision::killBadge", "[Kill!] Instant Kill on 1st hit: frees capacity slot immediately; Bounce, Dampen & extra bounces do not run", form.inner, pk::ERR, false);
            }
            3 if value > 0.0 => form.note("loss", "Deducts ceil(loss × life_ticks) ticks per hit (min 1 tick)", pk::MUTED, false),
            _ => {}
        }
    }
    form.field("Max Bounces / Step", "collision.max_bounces_per_step", c.max_bounces_per_step);
    let row = kit::row(form.tree, "Particle2DCollision::bounceActions", 24.0, 4.0, [0.0; 2]);
    ui::button(form.tree, form.state, row, "Particle2DBounceDec", "−", form.editable && c.max_bounces_per_step > 1);
    ui::button(form.tree, form.state, row, "Particle2DBounceInc", "+", form.editable && c.max_bounces_per_step < 4);
    form.tree.add_child(form.body, row);
    form.note("bounce_cap", "Parks safely at contact point if bounce cap is hit", pk::MUTED, false);
    form.field("Max Queries / Step", "collision.max_queries_per_step", c.max_queries_per_step);
    budget(form, c);
    if c.enabled { status(form, c); }
    form.editable = enabled;
}

fn slider_field(form: &mut Form, key: &str, title: &str, value: f32, max: f32, color: [f32; 4]) {
    const GAP: f32 = 5.0;
    const LABEL_WIDTH: f32 = 120.0;
    const INPUT_WIDTH: f32 = 58.0;
    let narrow = form.width < 260.0;
    let wide = form.width >= 300.0;
    let field = format!("collision.{key}");
    let field_id = format!("{}{field}", fields::PREFIX);
    let label = kit::text(form.tree, format!("{field_id}::label"), title, 12.0, pk::TEXT, FontKind::Sans, wide.then_some(LABEL_WIDTH));
    let row = kit::row(form.tree, format!("{field_id}::row"), 24.0, GAP, [0.0; 2]);
    form.tree.add_child(if wide { row } else { form.body }, label);

    let id = format!("{SLIDER}{key}");
    let width = if narrow { form.inner } else { form.inner - INPUT_WIDTH - GAP - if wide { LABEL_WIDTH + GAP } else { 0.0 } }.max(0.0);
    let kind = if form.editable { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel };
    let slider = form.tree.spawn(&id, kind, UiStyle { width: Some(width), height: Some(22.0), flex_shrink: 0.0, ..Default::default() });
    let track = form.tree.spawn(format!("{id}::track"), WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, 2.0]), width: Some(width), height: Some(18.0), corner_radius: 5.0, border_width: 1.0,
        border_color: pk::INPUT_BORDER, fill_color: if form.state.hovered == id { pk::HOVER } else { pk::CLEAR },
        hit_test_transparent: true, ..Default::default()
    });
    let fraction = if value.is_finite() { (value / max).clamp(0.0, 1.0) } else { 0.0 };
    let bar = form.tree.spawn(format!("{id}::fill"), WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, 7.0]), width: Some(width * fraction), height: Some(4.0), fill_color: color, corner_radius: 0.0, ..Default::default()
    });
    form.tree.add_child(track, bar);
    form.tree.add_child(slider, track);
    form.tree.add_child(if narrow { form.body } else { row }, slider);

    let input = ui::numeric_input(form.tree, form.state, &field, "", &value.to_string(), form.editable);
    if !narrow {
        let style = form.tree.get(input).unwrap().style;
        form.tree.set_style(input, UiStyle { width: Some(INPUT_WIDTH), flex_grow: 0.0, ..style });
    }
    form.tree.add_child(row, input);
    form.tree.add_child(form.body, row);
    form.field_issue(&field);
}

fn budget(form: &mut Form, c: ParticleCollision2D) {
    let budget = if form.state.is_playing {
        form.app.world.get_resource::<me_vfx::ParticleRuntime2D>().and_then(|res| {
            let sim = res.simulation();
            let entity = form.state.inspected_entity()?;
            sim.stats(entity.to_bits()).map(|stats| (stats.collision, sim.step_collision_queries_used(), sim.max_collision_queries_per_step()))
        })
    } else { form.state.particle_preview.collision_budget() };
    let label = budget.map_or("—".to_owned(), |(stats, used, limit)| format!(
        "Emitter {}/{} · Session {used}/{limit}", stats.step_queries_used, c.max_queries_per_step));
    let exhausted = budget.is_some_and(|(stats, _, _)| stats.exhausted());
    form.note("budget", &label, if exhausted { pk::WARN } else { pk::MUTED }, false);
    let bar = form.tree.spawn("Particle2DQueryBudgetBar", WidgetKind::Panel, UiStyle {
        height: Some(4.0), corner_radius: 0.0, fill_color: pk::INPUT, ..Default::default()
    });
    if let Some((_, used, limit)) = budget.filter(|(_, _, limit)| *limit > 0) {
        let fill = form.tree.spawn("Particle2DQueryBudgetBar::fill", WidgetKind::Panel, UiStyle {
            width: Some(form.inner * (used as f32 / limit as f32).clamp(0.0, 1.0)), height: Some(4.0),
            corner_radius: 0.0, fill_color: if exhausted { pk::WARN } else { pk::PINK }, ..Default::default()
        });
        form.tree.add_child(bar, fill);
    }
    form.tree.add_child(form.body, bar);
}

pub(super) fn layers(state: &EditorState, app: &App) -> Option<me_physics::ParticleCollisionLayers2D> {
    if state.is_playing { return app.world.get_resource::<me_physics::PhysicsWorld2D>().map(|world| world.particle_collision_layers_2d()); }
    state.particle_preview.collision_layers()
}

fn status(form: &mut Form, c: ParticleCollision2D) {
    let counts = layers(form.state, form.app).unwrap_or_default();
    let solid = counts.solid_mask();
    let count_matches = |counts: [usize; 32]| counts.into_iter().enumerate()
        .filter(|(i, _)| c.collides_with & (1 << i) != 0).map(|(_, count)| count).sum::<usize>();
    let matched = count_matches(counts.solid_by_layer);
    let tiles = count_matches(counts.solid_tilemaps_by_layer);
    let (note, fix) = if c.collides_with == 0 {
        ("Collides With is Nothing (0x0): 0 queries/step, all particles fly unimpeded.".to_owned(), Some(("Particle2DCollisionFixAllLayers", "Select Everything")))
    } else if solid == 0 {
        let sensors: usize = counts.sensor_by_layer.iter().sum();
        let disabled = form.state.particle_preview.disabled_colliders();
        let message = if sensors + disabled > 0 {
            format!("0 active solid 2D colliders in scene ({sensors} Trigger / {disabled} disabled ignored).")
        } else { "No Collider 2D or Tilemap Collider 2D in scene — particles fly unimpeded.".into() };
        (message, None)
    } else if matched == 0 {
        (format!("0 solid colliders on selected layers. Active solid colliders exist on: {}.", popup::summary(solid)), Some(("Particle2DCollisionMatchLayers", "Include Active Layers")))
    } else { (format!("Matched {matched} active solid 2D collider(s) ({} Collider2D, {tiles} Tilemap) · One-way read-only sweep.", matched - tiles), None) };
    ui::note(form.tree, form.body, "Particle2DCollisionStatusCard", &note, form.inner, if matched == 0 { pk::WARN } else { pk::MUTED }, false);
    if let Some((id, label)) = fix { ui::button(form.tree, form.state, form.body, id, label, form.editable); }
    if c.collides_with != 0 && solid == 0 {
        form.note("addCollider", "Add a solid Collider 2D (Is Trigger = off) to an obstacle entity.", pk::MUTED, false);
    }
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(collision) = settings(state, app).map(|value| value.collision) else { return false };
    if name == "Particle2DCollisionEnabled" {
        change(state, app, "Toggle Particle Collision 2D", |value| value.collision.enabled ^= true);
        return true;
    }
    if !collision.enabled { return false; }
    match name {
        MASK => popup::open(state, app, collision.collides_with),
        "Particle2DCollisionFixAllLayers" => change(state, app, "Edit Particle Collision Mask", |value| value.collision.collides_with = u32::MAX),
        "Particle2DCollisionMatchLayers" => {
            let active = layers(state, app).map_or(0, |layers| layers.solid_mask());
            change(state, app, "Edit Particle Collision Mask", |value| value.collision.collides_with |= active);
        }
        "Particle2DBounceDec" if collision.max_bounces_per_step > 1 => change(state, app, "Edit Particle Bounce Limit", |value| value.collision.max_bounces_per_step -= 1),
        "Particle2DBounceInc" if collision.max_bounces_per_step < 4 => change(state, app, "Edit Particle Bounce Limit", |value| value.collision.max_bounces_per_step += 1),
        _ => return false,
    }
    true
}

pub(super) fn begin_drag(state: &mut EditorState, app: &mut App, tree: &UiTree, id: &str, x: f32) -> bool {
    let Some(field) = id.strip_prefix(SLIDER).and_then(|key| FLOAT_FIELDS.iter().position(|(field, _, _)| *field == key)) else { return false };
    if !editable(state, app) { return false; }
    let Some(owner) = state.inspected_entity() else { return false };
    if !settings(state, app).is_some_and(|value| value.collision.enabled) { return false; }
    let Some(rect) = find_rect(tree, id) else { return false };
    fields::finish(state, app, false);
    let Some(mut collision) = settings(state, app).map(|value| value.collision).filter(|c| c.enabled) else { return false; };
    let value = *floats(&mut collision)[field];
    let original = (crate::particle_preview::selected_kind(state, app, owner) == Some(crate::particle_preview::PreviewKind::TwoD))
        .then(|| state.particle_preview.begin_collision_preview());
    state.particle_inspector.focus = Some(id.into());
    state.particle_inspector.collision.drag = Some(Drag { owner, field, rect, value, original });
    drag_to(state, x)
}

pub(super) fn drag_to(state: &mut EditorState, x: f32) -> bool {
    let Some(drag) = &mut state.particle_inspector.collision.drag else { return false };
    drag.value = ((x - drag.rect.x) / drag.rect.width.max(1.0)).clamp(0.0, 1.0) * FLOAT_FIELDS[drag.field].2;
    true
}

pub(super) fn end_drag(state: &mut EditorState, app: &mut App, cancel: bool) -> bool {
    let Some(drag) = state.particle_inspector.collision.drag.take() else { return false };
    if state.inspected_entity() == Some(drag.owner) {
        if let Some(original) = drag.original { state.particle_preview.restore_collision_preview(original, drag.owner); }
        if !cancel && editable(state, app) && settings(state, app).is_some_and(|value| value.collision.enabled) {
            change(state, app, "Edit Particle Collision Parameters", |value| *floats(&mut value.collision)[drag.field] = drag.value);
        }
    }
    true
}

pub(super) fn discard(state: &mut EditorState) {
    if let Some(drag) = state.particle_inspector.collision.drag.take()
        && state.inspected_entity() == Some(drag.owner) && let Some(original) = drag.original {
        state.particle_preview.restore_collision_preview(original, drag.owner);
    }
    popup::dismiss(state);
}
