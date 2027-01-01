//! Commercial-grade runtime material & shader property script API.
//!
//! Shares exact 64-bit FNV-1a property hashing with `me_asset::PropertyId::from_name`
//! and decodes JS/TS payloads for both native QuickJS and Web (`wasm32`) hosts.

use me_asset::PropertyId;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Array, Ctx, Exception, FromJs, Object, Value};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsValue;

/// Deferred material mutation targeting an entity's `MeshRenderer` / `MaterialPropertyBlock`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptMaterialCommand {
    BaseColor([f32; 4]),
    Metallic(f32),
    Roughness(f32),
    Emissive { color: [f32; 3], intensity: f32 },
    AlphaCutoff(f32),
    UvTransform { tiling: [f32; 2], offset: [f32; 2] },
    PropertyFloat { id: PropertyId, value: f32 },
    PropertyColor { id: PropertyId, value: [f32; 4] },
    PropertyVec4 { id: PropertyId, value: [f32; 4] },
    ClearPropertyBlock,
}

/// Computes the exact 64-bit FNV-1a property identifier used by `me-asset`.
#[inline]
pub const fn property_id_from_name(name: &str) -> PropertyId {
    PropertyId::from_name(name)
}

/// Returns whether `op` is a material write command handled by this module.
pub(crate) fn is_write(op: &str) -> bool {
    matches!(
        op,
        "setMaterialBaseColor"
            | "setMaterialMetallic"
            | "setMaterialRoughness"
            | "setMaterialEmissive"
            | "setMaterialAlphaCutoff"
            | "setMaterialUvTransform"
            | "setMaterialFloat"
            | "setMaterialColor"
            | "setMaterialVec4"
            | "clearMaterialPropertyBlock"
    )
}

pub(crate) fn validate_unit_scalar(value: f64) -> Option<f32> {
    value.is_finite().then_some((value as f32).clamp(0.0, 1.0))
}

pub(crate) fn validate_finite_f32(value: f64) -> Option<f32> {
    let casted = value as f32;
    (value.is_finite() && casted.is_finite()).then_some(casted)
}

pub(crate) fn validate_non_negative_f32(value: f64) -> Option<f32> {
    validate_finite_f32(value).map(|v| v.max(0.0))
}

pub(crate) fn validate_base_color(values: [f64; 4]) -> Option<[f32; 4]> {
    let mut out = [0.0; 4];
    for (slot, value) in out.iter_mut().zip(values) {
        *slot = validate_unit_scalar(value)?;
    }
    Some(out)
}

pub(crate) fn validate_finite_vec<const N: usize>(values: [f64; N]) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    for (slot, value) in out.iter_mut().zip(values) {
        *slot = validate_finite_f32(value)?;
    }
    Some(out)
}

pub(crate) fn validate_emissive(color: [f64; 3], intensity: f64) -> Option<([f32; 3], f32)> {
    let mut rgb = [0.0; 3];
    for (slot, value) in rgb.iter_mut().zip(color) {
        *slot = validate_non_negative_f32(value)?;
    }
    let intensity = validate_non_negative_f32(intensity)?;
    Some((rgb, intensity))
}

/// Checks whether a string is a canonical unsigned decimal integer (no leading zeros except `"0"`).
fn is_canonical_decimal_u64(raw: &str) -> bool {
    raw == "0"
        || (!raw.is_empty()
            && !raw.starts_with('0')
            && raw.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Parses a strict canonical decimal `u64` `PropertyId` string.
pub(crate) fn parse_property_id_decimal(raw: &str) -> Option<PropertyId> {
    if !is_canonical_decimal_u64(raw) {
        return None;
    }
    raw.parse::<u64>().ok().map(PropertyId)
}

/// Resolves a property name or canonical decimal `u64` handle string into a `PropertyId`.
pub(crate) fn resolve_property_id_str(raw: &str) -> Option<PropertyId> {
    if is_canonical_decimal_u64(raw) {
        return raw.parse::<u64>().ok().map(PropertyId);
    }
    Some(PropertyId::from_name(raw))
}

#[cfg(not(target_arch = "wasm32"))]
fn js_vec<'js, const N: usize>(ctx: &Ctx<'js>, value: Value<'js>, label: &str) -> rquickjs::Result<[f64; N]> {
    let array = Array::from_js(ctx, value)?;
    if array.len() != N {
        return Err(Exception::throw_range(ctx, label));
    }
    let mut out = [0.0; N];
    for (index, slot) in out.iter_mut().enumerate() {
        let number = array
            .get::<Value>(index)?
            .as_number()
            .ok_or_else(|| Exception::throw_type(ctx, label))?;
        *slot = number;
    }
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_js_property_id(ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<PropertyId> {
    if let Some(text) = value.as_string() {
        let raw = text.to_string()?;
        return resolve_property_id_str(&raw)
            .ok_or_else(|| Exception::throw_range(ctx, "invalid shader property id"));
    }
    if let Some(number) = value.as_number() {
        if !number.is_finite() || number < 0.0 || number.fract() != 0.0 || number > 9_007_199_254_740_991.0 {
            return Err(Exception::throw_range(ctx, "shader property id number must be a safe non-negative integer"));
        }
        return Ok(PropertyId(number as u64));
    }
    if let Some(object) = value.as_object() {
        let raw = object.get::<_, Value>("id")?;
        if let Some(text) = raw.as_string() {
            let s = text.to_string()?;
            return parse_property_id_decimal(&s)
                .ok_or_else(|| Exception::throw_range(ctx, "shader property id must be an unsigned 64-bit decimal integer"));
        }
    }
    Err(Exception::throw_type(ctx, "expected shader property name or id"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_write<'js>(
    ctx: &Ctx<'js>,
    op: &str,
    value: Value<'js>,
) -> rquickjs::Result<ScriptMaterialCommand> {
    use ScriptMaterialCommand::*;
    let scalar = |val: &Value<'js>| {
        val.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a finite number"))
    };
    Ok(match op {
        "setMaterialBaseColor" => {
            let rgba = js_vec::<4>(ctx, value, "material base color must be [r, g, b, a]")?;
            BaseColor(validate_base_color(rgba).ok_or_else(|| Exception::throw_range(ctx, "material base color must be finite"))?)
        }
        "setMaterialMetallic" => Metallic(
            validate_unit_scalar(scalar(&value)?)
                .ok_or_else(|| Exception::throw_range(ctx, "material metallic must be finite"))?,
        ),
        "setMaterialRoughness" => Roughness(
            validate_unit_scalar(scalar(&value)?)
                .ok_or_else(|| Exception::throw_range(ctx, "material roughness must be finite"))?,
        ),
        "setMaterialEmissive" => {
            let obj = Object::from_js(ctx, value)?;
            let rgb = js_vec::<3>(ctx, obj.get("color")?, "material emissive color must be [r, g, b]")?;
            let intensity = scalar(&obj.get("intensity")?)?;
            let (color, intensity) = validate_emissive(rgb, intensity)
                .ok_or_else(|| Exception::throw_range(ctx, "material emissive must be finite"))?;
            Emissive { color, intensity }
        }
        "setMaterialAlphaCutoff" => AlphaCutoff(
            validate_unit_scalar(scalar(&value)?)
                .ok_or_else(|| Exception::throw_range(ctx, "material alpha cutoff must be finite"))?,
        ),
        "setMaterialUvTransform" => {
            let obj = Object::from_js(ctx, value)?;
            let tiling = validate_finite_vec(js_vec::<2>(ctx, obj.get("tiling")?, "material uv tiling must be [x, y]")?)
                .ok_or_else(|| Exception::throw_range(ctx, "material uv tiling must be finite"))?;
            let offset = validate_finite_vec(js_vec::<2>(ctx, obj.get("offset")?, "material uv offset must be [x, y]")?)
                .ok_or_else(|| Exception::throw_range(ctx, "material uv offset must be finite"))?;
            UvTransform { tiling, offset }
        }
        "setMaterialFloat" => {
            let obj = Object::from_js(ctx, value)?;
            let id = parse_js_property_id(ctx, obj.get("id")?)?;
            let val = validate_finite_f32(scalar(&obj.get("value")?)?)
                .ok_or_else(|| Exception::throw_range(ctx, "material float property must be finite"))?;
            PropertyFloat { id, value: val }
        }
        "setMaterialColor" => {
            let obj = Object::from_js(ctx, value)?;
            let id = parse_js_property_id(ctx, obj.get("id")?)?;
            let val = validate_finite_vec(js_vec::<4>(ctx, obj.get("value")?, "material color property must be [r, g, b, a]")?)
                .ok_or_else(|| Exception::throw_range(ctx, "material color property must be finite"))?;
            PropertyColor { id, value: val }
        }
        "setMaterialVec4" => {
            let obj = Object::from_js(ctx, value)?;
            let id = parse_js_property_id(ctx, obj.get("id")?)?;
            let val = validate_finite_vec(js_vec::<4>(ctx, obj.get("value")?, "material vec4 property must be [x, y, z, w]")?)
                .ok_or_else(|| Exception::throw_range(ctx, "material vec4 property must be finite"))?;
            PropertyVec4 { id, value: val }
        }
        "clearMaterialPropertyBlock" => ClearPropertyBlock,
        _ => return Err(Exception::throw_type(ctx, "unknown material operation")),
    })
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn parse_write_web(op: &str, value: &JsValue) -> Result<ScriptMaterialCommand, JsValue> {
    use crate::web_value::{get, number, range_error, string, type_error};
    use js_sys::Array;
    use ScriptMaterialCommand::*;

    fn vec<const N: usize>(value: &JsValue, label: &str) -> Result<[f64; N], JsValue> {
        if !Array::is_array(value) || get(value, "length")?.as_f64() != Some(N as f64) {
            return Err(range_error(label));
        }
        let array = Array::from(value);
        let mut out = [0.0; N];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = number(&array.get(i as u32))?;
        }
        Ok(out)
    }

    fn prop_id(value: &JsValue) -> Result<PropertyId, JsValue> {
        if let Some(raw) = value.as_string() {
            return resolve_property_id_str(&raw).ok_or_else(|| range_error("invalid shader property id"));
        }
        if let Some(n) = value.as_f64() {
            if !n.is_finite() || n < 0.0 || n.fract() != 0.0 || n > 9_007_199_254_740_991.0 {
                return Err(range_error("shader property id number must be a safe non-negative integer"));
            }
            return Ok(PropertyId(n as u64));
        }
        if value.is_object() {
            let raw = string(&get(value, "id")?)?;
            return parse_property_id_decimal(&raw)
                .ok_or_else(|| range_error("shader property id must be an unsigned 64-bit decimal integer"));
        }
        Err(type_error("expected shader property name or id"))
    }

    Ok(match op {
        "setMaterialBaseColor" => BaseColor(
            validate_base_color(vec::<4>(value, "material base color must be [r, g, b, a]")?)
                .ok_or_else(|| range_error("material base color must be finite"))?,
        ),
        "setMaterialMetallic" => Metallic(
            validate_unit_scalar(number(value)?).ok_or_else(|| range_error("material metallic must be finite"))?,
        ),
        "setMaterialRoughness" => Roughness(
            validate_unit_scalar(number(value)?).ok_or_else(|| range_error("material roughness must be finite"))?,
        ),
        "setMaterialEmissive" => {
            let (color, intensity) = validate_emissive(
                vec::<3>(&get(value, "color")?, "material emissive color must be [r, g, b]")?,
                number(&get(value, "intensity")?)?,
            )
            .ok_or_else(|| range_error("material emissive must be finite"))?;
            Emissive { color, intensity }
        }
        "setMaterialAlphaCutoff" => AlphaCutoff(
            validate_unit_scalar(number(value)?).ok_or_else(|| range_error("material alpha cutoff must be finite"))?,
        ),
        "setMaterialUvTransform" => {
            let tiling = validate_finite_vec(vec::<2>(&get(value, "tiling")?, "material uv tiling must be [x, y]")?)
                .ok_or_else(|| range_error("material uv tiling must be finite"))?;
            let offset = validate_finite_vec(vec::<2>(&get(value, "offset")?, "material uv offset must be [x, y]")?)
                .ok_or_else(|| range_error("material uv offset must be finite"))?;
            UvTransform { tiling, offset }
        }
        "setMaterialFloat" => {
            let id = prop_id(&get(value, "id")?)?;
            let val = validate_finite_f32(number(&get(value, "value")?)?)
                .ok_or_else(|| range_error("material float property must be finite"))?;
            PropertyFloat { id, value: val }
        }
        "setMaterialColor" => {
            let id = prop_id(&get(value, "id")?)?;
            let val = validate_finite_vec(vec::<4>(&get(value, "value")?, "material color property must be [r, g, b, a]")?)
                .ok_or_else(|| range_error("material color property must be finite"))?;
            PropertyColor { id, value: val }
        }
        "setMaterialVec4" => {
            let id = prop_id(&get(value, "id")?)?;
            let val = validate_finite_vec(vec::<4>(&get(value, "value")?, "material vec4 property must be [x, y, z, w]")?)
                .ok_or_else(|| range_error("material vec4 property must be finite"))?;
            PropertyVec4 { id, value: val }
        }
        "clearMaterialPropertyBlock" => ClearPropertyBlock,
        _ => return Err(type_error("unknown material operation")),
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{
        ScriptComponents, ScriptHostAdapter, ScriptRuntimeCommand, ScriptSessionOptions, ScriptSlot,
        begin_play_session, call_canvas_entity_click,
    };
    use me_ecs::{Entity, LocalTransform, Resource, World};

    #[derive(Resource, Default)]
    struct RecordedMaterial {
        base_color: Option<[f32; 4]>,
        commands: Vec<(Entity, ScriptMaterialCommand)>,
    }

    struct RecordingMaterialAdapter;

    impl ScriptHostAdapter for RecordingMaterialAdapter {
        fn get_material_base_color(&self, world: &World, _entity: Entity) -> Option<[f32; 4]> {
            world.get_resource::<RecordedMaterial>()?.base_color
        }

        fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
            if let ScriptRuntimeCommand::Material(material) = command {
                let mut recorded = world.get_resource_or_init::<RecordedMaterial>();
                if let ScriptMaterialCommand::BaseColor(color) = material {
                    recorded.base_color = Some(color);
                }
                recorded.commands.push((entity, material));
            }
        }
    }

    struct TempProject(std::path::PathBuf);
    impl TempProject {
        fn new(source: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("me_script_material_test_{}_{}", std::process::id(), id));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("assets")).expect("create assets dir");
            std::fs::write(dir.join("assets/mat.js"), source).expect("write mat.js");
            Self(dir)
        }
    }
    impl Drop for TempProject {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn property_id_validation_and_resolution_match_me_asset() {
        assert_eq!(property_id_from_name("").raw(), 0xcbf2_9ce4_8422_2325);
        assert_eq!(resolve_property_id_str("_BaseColor"), Some(PropertyId::from_name("_BaseColor")));
        let decimal = PropertyId::from_name("_BaseColor").raw().to_string();
        assert_eq!(parse_property_id_decimal(&decimal), Some(PropertyId::from_name("_BaseColor")));
        assert_eq!(parse_property_id_decimal("007"), None);
        assert_eq!(parse_property_id_decimal("18446744073709551616"), None);
        assert_eq!(validate_base_color([2.0, -0.5, 0.25, 1.0]), Some([1.0, 0.0, 0.25, 1.0]));
        assert_eq!(validate_base_color([f64::NAN, 0.0, 0.0, 1.0]), None);
        assert_eq!(validate_emissive([-1.0, 2.5, 0.5], -3.0), Some(([0.0, 2.5, 0.5], 0.0)));
        assert_eq!(validate_emissive([1.0, f64::INFINITY, 0.0], 1.0), None);
    }

    #[test]
    fn quickjs_shader_property_to_id_and_material_commands_match_rust() {
        let names = ["", "_BaseColor", "_Metallic", "_Roughness", "TintColor", "中文属性🎨", "_HitFlash"];
        let expected_ids: Vec<String> = names.iter().map(|n| PropertyId::from_name(n).raw().to_string()).collect();
        let names_js = names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
        let expected_js = expected_ids.iter().map(|id| format!("\"{id}\"")).collect::<Vec<_>>().join(", ");

        let source = format!(r#"
            export default {{
                onCanvasClick(ctx) {{
                    const names = [{names_js}];
                    const expected = [{expected_js}];
                    for (let i = 0; i < names.length; ++i) {{
                        const got = ctx.Shader.propertyToId(names[i]);
                        if (got !== expected[i]) throw new Error(`FNV mismatch for ${{names[i]}}: ${{got}} !== ${{expected[i]}}`);
                        if (ME.Shader.propertyToId(names[i]) !== expected[i]) throw new Error("ME.Shader mismatch");
                    }}
                    const initial = ctx.getMaterialBaseColor(ctx.entity);
                    if (!initial || Math.abs(initial[0] - 0.2) > 1e-5) throw new Error("unexpected initial baseColor");
                    ctx.setMaterialBaseColor(ctx.entity, 1.5, -0.2, 0.5, 0.75);
                    ctx.setMaterialMetallic(ctx.entity, 0.8);
                    ctx.setMaterialRoughness(ctx.entity, 0.35);
                    ctx.setMaterialEmissive(ctx.entity, 1.0, 0.5, 0.25, 4.0);
                    ctx.setMaterialAlphaCutoff(ctx.entity, 0.45);
                    ctx.setMaterialUvTransform(ctx.entity, 2.0, -3.0, 0.1, 0.2);
                    const hitId = ctx.Shader.propertyToId("_HitFlash");
                    ctx.setMaterialFloat(ctx.entity, hitId, 0.9);
                    ctx.setMaterialColor(ctx.entity, "_TintHDR", 2.0, 1.5, 0.5, 1.0);
                    ctx.setMaterialVec4(ctx.entity, BigInt(hitId), 1.0, 2.0, 3.0, 4.0);
                    ctx.Material.clearPropertyBlock(ctx.entity);
                }}
            }};
        "#);

        let project = TempProject::new(&source);
        let mut world = World::new();
        world.insert_resource(RecordedMaterial { base_color: Some([0.2, 0.4, 0.6, 1.0]), commands: Vec::new() });
        let slot = ScriptSlot {
            slot_id: 1,
            enabled: true,
            script_path: "assets/mat.js".into(),
            ..Default::default()
        };
        let entity = world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot], 2))).id();
        begin_play_session(
            &mut world,
            ScriptSessionOptions::editor(&project.0, None).with_adapter(RecordingMaterialAdapter),
        ).expect("begin play session");
        call_canvas_entity_click(&mut world, entity, 1);

        let recorded = world.get_resource::<RecordedMaterial>().expect("recorded");
        let hit_id = PropertyId::from_name("_HitFlash");
        let tint_id = PropertyId::from_name("_TintHDR");
        let cmds: Vec<ScriptMaterialCommand> = recorded.commands.iter().map(|(_, c)| *c).collect();
        assert_eq!(cmds, vec![
            ScriptMaterialCommand::BaseColor([1.0, 0.0, 0.5, 0.75]),
            ScriptMaterialCommand::Metallic(0.8),
            ScriptMaterialCommand::Roughness(0.35),
            ScriptMaterialCommand::Emissive { color: [1.0, 0.5, 0.25], intensity: 4.0 },
            ScriptMaterialCommand::AlphaCutoff(0.45),
            ScriptMaterialCommand::UvTransform { tiling: [2.0, -3.0], offset: [0.1, 0.2] },
            ScriptMaterialCommand::PropertyFloat { id: hit_id, value: 0.9 },
            ScriptMaterialCommand::PropertyColor { id: tint_id, value: [2.0, 1.5, 0.5, 1.0] },
            ScriptMaterialCommand::PropertyVec4 { id: hit_id, value: [1.0, 2.0, 3.0, 4.0] },
            ScriptMaterialCommand::ClearPropertyBlock,
        ]);
        assert_eq!(recorded.base_color, Some([1.0, 0.0, 0.5, 0.75]));
        assert!(recorded.commands.iter().all(|(e, _)| *e == entity));
    }
}
