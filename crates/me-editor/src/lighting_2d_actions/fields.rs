//! Numeric, slider, and sRGB authoring gestures.

use super::*;

fn field_target(state: &EditorState, field: &str) -> Option<Entity> {
    if let Some(bits) = field.strip_prefix("Lighting2dIntensity@") { return Entity::try_from_bits(bits.parse().ok()?); }
    state.inspected_entity()
}

pub(crate) fn input_id(name: &str) -> Option<&str> {
    name.strip_prefix("Input_").filter(|field| (*field == "SpriteNormalScale") || field.starts_with("Light2d") || field.starts_with("Shadow2d") || field.starts_with("Lighting2dIntensity@"))
}

pub(crate) fn focus_field(state: &mut EditorState, app: &App, field: &str) -> bool {
    let Some(entity) = field_target(state, field) else { return false };
    let value = field_value(&app.world, entity, field);
    let Some(value) = value else { return false };
    if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) { return true; }
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    state.numeric_field = Some(field.into());
    state.numeric_draft = value;
    state.canvas_replace_draft = true;
    true
}

pub(crate) fn hex(color: [f32; 3]) -> String {
    let [r, g, b] = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn vertex_field(field: &str) -> Option<(usize, usize)> {
    let (index, axis) = field.strip_prefix("Shadow2dVertex_")?.split_once('_')?;
    Some((index.parse().ok()?, usize::from(axis == "Y")))
}

fn field_value(world: &World, entity: Entity, field: &str) -> Option<String> {
    if field == "SpriteNormalScale" { return Some(world.get::<SpriteRenderer>(entity)?.normal_scale.to_string()); }
    if field.starts_with("Light2d") || field.starts_with("Lighting2dIntensity@") {
        let light = world.get::<Light2D>(entity)?;
        let value = match field {
            "Light2dColorHex" => return Some(hex(light.color)),
            "Light2dHeight" if light.kind != Light2DKind::Global => light.height,
            "Light2dInnerRadius" => light.inner_radius, "Light2dOuterRadius" => light.outer_radius,
            "Light2dInnerAngle" => light.inner_angle_deg, "Light2dOuterAngle" => light.outer_angle_deg,
            "Light2dFalloffDistance" => light.falloff_distance,
            "Light2dFalloff" => light.falloff_exponent, "Light2dShadowStrength" => light.shadow_strength,
            "Light2dShadowSoftness" => light.shadow_softness,
            "Light2dGlobalNormalX" => light.global_normal_dir[0],
            "Light2dGlobalNormalY" => light.global_normal_dir[1],
            "Light2dGlobalNormalZ" => light.global_normal_dir[2],
            "Light2dIntensity" => light.intensity, _ if field.starts_with("Lighting2dIntensity@") => light.intensity, _ => return None,
        };
        return Some(value.to_string());
    }
    if !field.starts_with("Shadow2d") { return None; }
    let caster = world.get::<ShadowCaster2D>(entity)?;
    let value = match &caster.shape {
        ShadowShape2D::Rect { size, offset } => match field {
            "Shadow2dRectW" => size[0], "Shadow2dRectH" => size[1], "Shadow2dOffsetX" => offset[0], "Shadow2dOffsetY" => offset[1], _ => return None,
        }
        ShadowShape2D::Polygon { vertices } => { let (i, axis) = vertex_field(field)?; vertices.get(i)?[axis] }
        _ => return None,
    };
    Some(value.to_string())
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    let Some(entity) = field_target(state, field) else { return false };
    let Some(old) = field_value(&app.world, entity, field) else { return false };
    let draft = state.numeric_draft.trim();
    if draft == old { return true; }
    if field == "Light2dColorHex" {
        if let Some(rgb) = draft.strip_prefix('#').filter(|hex| hex.len() == 6).and_then(|hex| u32::from_str_radix(hex, 16).ok()) {
            edit_light(state, app, entity, |light| light.color = [16, 8, 0].map(|shift| ((rgb >> shift) & 255) as f32 / 255.0));
        } else { state.log("WARN", "Light 2D color requires #RRGGBB"); }
        return true;
    }
    if let Some(value) = draft.parse::<f32>().ok().filter(|n| n.is_finite()) {
        if field == "SpriteNormalScale" {
            if let Some(mut sprite) = app.world.get::<SpriteRenderer>(entity).filter(|s| s.light_mode.is_lit()).cloned() {
                let value = value.clamp(0.0, 2.0);
                if sprite.normal_scale != value {
                    sprite.normal_scale = value;
                    edit_components(state, app, entity, "Edit Normal Scale", [Edit::Sprite(Some(sprite))]);
                }
            }
        } else if field.starts_with("Shadow2d") {
            edit_caster(state, app, entity, |caster| match &mut caster.shape {
                ShadowShape2D::Rect { size, offset } => match field {
                    "Shadow2dRectW" => size[0] = clamp_rect_size(value), "Shadow2dRectH" => size[1] = clamp_rect_size(value),
                    "Shadow2dOffsetX" => offset[0] = value, _ => offset[1] = value,
                }
                ShadowShape2D::Polygon { vertices } => if let Some((i, axis)) = vertex_field(field) && let Some(vertex) = vertices.get_mut(i) { vertex[axis] = value; },
                _ => {}
            });
        } else {
            edit_light(state, app, entity, |light| match field {
                "Light2dInnerRadius" => set_radius(light, true, value), "Light2dOuterRadius" => set_radius(light, false, value),
                "Light2dInnerAngle" => {
                    light.inner_angle_deg = value.clamp(0.0, 360.0);
                    light.outer_angle_deg = bounded(light.outer_angle_deg, 1.0, 360.0, 60.0).max(light.inner_angle_deg);
                }
                "Light2dOuterAngle" => {
                    light.outer_angle_deg = value.clamp(1.0, 360.0);
                    light.inner_angle_deg = bounded(light.inner_angle_deg, 0.0, 360.0, 30.0).min(light.outer_angle_deg);
                }
                "Light2dFalloffDistance" => light.falloff_distance = value.clamp(0.0, 512.0),
                "Light2dHeight" => light.height = value.clamp(0.05, 256.0),
                "Light2dFalloff" => light.falloff_exponent = value.clamp(0.1, 16.0),
                "Light2dShadowStrength" => light.shadow_strength = value.clamp(0.0, 1.0),
                "Light2dShadowSoftness" => light.shadow_softness = value.clamp(0.0, 2.0),
                "Light2dGlobalNormalX" => light.global_normal_dir[0] = value.clamp(-1.0, 1.0),
                "Light2dGlobalNormalY" => light.global_normal_dir[1] = value.clamp(-1.0, 1.0),
                "Light2dGlobalNormalZ" => light.global_normal_dir[2] = value.clamp(-1.0, 1.0),
                _ => light.intensity = value.clamp(0.0, MAX_LIGHT_INTENSITY),
            });
        }
    }
    true
}

#[derive(Clone, Debug)]
pub(crate) struct NumberDrag {
    entity: Entity,
    field: String,
    before: Edit,
    start: f32,
    initial: f32,
    moved: bool,
}

pub(crate) fn begin_number_drag(state: &EditorState, app: &App, field: &str, start: f32) -> Option<NumberDrag> {
    let entity = state.inspected_entity()?;
    let before = match field {
        "Light2dInnerRadius" | "Light2dOuterRadius" => Edit::Light2D(Some(app.world.get::<Light2D>(entity)?.clone())),
        "Shadow2dRectW" | "Shadow2dRectH" | "Shadow2dOffsetX" | "Shadow2dOffsetY" => Edit::ShadowCaster2D(Some(app.world.get::<ShadowCaster2D>(entity)?.clone())),
        _ => return None,
    };
    let initial = field_value(&app.world, entity, field)?.parse::<f32>().ok()?;
    initial.is_finite().then(|| NumberDrag { entity, field: field.into(), before, start, initial, moved: false })
}

impl NumberDrag {
    pub(crate) fn motion(&mut self, state: &mut EditorState, app: &mut App, x: f32) {
        let delta = x - self.start;
        if !self.moved && delta.abs() < 4.0 { return; }
        self.moved = true;
        state.focused_input = FocusedInput::None;
        state.numeric_field = None;
        let value = self.initial + (delta / 4.0).round() * 0.1;
        match &self.before {
            Edit::Light2D(Some(before)) => if let Some(mut after) = app.world.get_mut::<Light2D>(self.entity) {
                *after = before.clone();
                set_radius(&mut after, self.field == "Light2dInnerRadius", value);
            },
            Edit::ShadowCaster2D(Some(before)) => if let Some(mut after) = app.world.get_mut::<ShadowCaster2D>(self.entity) {
                *after = before.clone();
                if let ShadowShape2D::Rect { size, offset } = &mut after.shape {
                    match self.field.as_str() {
                        "Shadow2dRectW" => size[0] = clamp_rect_size(value), "Shadow2dRectH" => size[1] = clamp_rect_size(value),
                        "Shadow2dOffsetX" => offset[0] = value, _ => offset[1] = value,
                    }
                }
            },
            _ => {}
        }
    }

    pub(crate) fn finish(self, state: &mut EditorState, app: &mut App, commit: bool) -> bool {
        if !self.moved { return false; }
        crate::lighting_2d_gizmos::commit_preview(state, app, self.entity, self.before, commit);
        true
    }
}

pub(crate) enum SliderBefore2D {
    Light(Entity, Light2D),
    SpriteNormal(Entity, SpriteRenderer),
}

pub(crate) fn slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(id, "Slider_Light2dIntensity" | "Slider_Light2dFalloff" | "Slider_Light2dShadowStrength" | "Slider_Light2dShadowSoftness" | "Slider_Light2dHeight" | "Slider_Light2dInnerAngle" | "Slider_Light2dOuterAngle" | "Slider_Light2dFalloffDistance" | "Slider_SpriteNormalScale") { return false; }
    if !t.is_finite() { return true; }
    let t = t.clamp(0.0, 1.0);
    let sprite_slider = id == "Slider_SpriteNormalScale";
    let e = match &state.lighting_slider {
        Some(SliderBefore2D::SpriteNormal(e, _)) if sprite_slider => *e,
        Some(SliderBefore2D::Light(e, _)) if !sprite_slider => *e,
        Some(_) => return true,
        None => match state.inspected_entity() { Some(e) => e, None => return true },
    };
    if sprite_slider {
        if let Some(mut sprite) = app.world.get_mut::<SpriteRenderer>(e).filter(|sprite| sprite.light_mode.is_lit()) {
            state.lighting_slider.get_or_insert_with(|| SliderBefore2D::SpriteNormal(e, sprite.clone()));
            sprite.normal_scale = t * 2.0;
        }
        return true;
    }
    if let Some(mut light) = app.world.get_mut::<Light2D>(e) {
        if matches!(id, "Slider_Light2dShadowStrength" | "Slider_Light2dShadowSoftness") && !light.shadows_enabled { return true; }
        if id == "Slider_Light2dHeight" && light.kind == Light2DKind::Global { return true; }
        state.lighting_slider.get_or_insert_with(|| SliderBefore2D::Light(e, light.clone()));
        match id {
            "Slider_Light2dIntensity" => light.intensity = t * MAX_LIGHT_INTENSITY,
            "Slider_Light2dFalloff" => light.falloff_exponent = 0.1 + t * 15.9,
            "Slider_Light2dHeight" => light.height = 0.05 + t * 9.95,
            "Slider_Light2dShadowSoftness" => light.shadow_softness = t * 2.0,
            "Slider_Light2dInnerAngle" => {
                light.inner_angle_deg = t * 360.0;
                light.outer_angle_deg = light.outer_angle_deg.max(light.inner_angle_deg).max(1.0);
            }
            "Slider_Light2dOuterAngle" => {
                light.outer_angle_deg = 1.0 + t * 359.0;
                light.inner_angle_deg = light.inner_angle_deg.min(light.outer_angle_deg);
            }
            "Slider_Light2dFalloffDistance" => light.falloff_distance = t * 512.0,
            _ => light.shadow_strength = t,
        }
    }
    true
}

pub(crate) fn apply_color(app: &mut App, state: &mut EditorState, [r, g, b, _]: [f32; 4]) {
    let Some(entity) = state.inspected_entity() else { return };
    if let Some(SliderBefore2D::Light(entity, _)) = state.lighting_slider {
        if let Some(mut light) = app.world.get_mut::<Light2D>(entity) { light.color = [r, g, b]; }
    } else { edit_light(state, app, entity, |light| light.color = [r, g, b]); }
}

pub(crate) fn finish_slider(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(before) = state.lighting_slider.take() else { return false };
    let (entity, edit) = match before {
        SliderBefore2D::Light(entity, light) => (entity, Edit::Light2D(Some(light))),
        SliderBefore2D::SpriteNormal(entity, sprite) => (entity, Edit::Sprite(Some(sprite))),
    };
    crate::lighting_2d_gizmos::commit_preview(state, app, entity, edit, commit);
    true
}
