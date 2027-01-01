//! Unity-aligned Component Preset storage and world capture/apply helpers.
//!
//! Presets are stored as pretty-printed RON under:
//! `<project_root>/Library/ComponentPresets/<kind_slug>/<safe_name>.ron`

use crate::theme_ext::{euler_deg_to_quat, quat_to_euler_deg};
use me_app::App;
use me_audio::AudioSource;
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, DirectionalLight, PointLight, SpotLight};
use me_scene::{CanvasComponentEdit, SceneOp, SerializedAudioSource, UiImage, UiText};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_NAME_LEN: usize = 64;
const MAX_PRESET_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComponentPreset {
    pub kind: String,
    pub name: String,
    pub values: PresetPayload,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PresetPayload {
    Transform {
        position: [f32; 3],
        rotation_deg: [f32; 3],
        scale: [f32; 3],
    },
    DirectionalLight {
        color: [f32; 3],
        intensity: f32,
        cast_shadows: bool,
    },
    PointLight {
        color: [f32; 3],
        intensity: f32,
        range: f32,
    },
    SpotLight {
        color: [f32; 3],
        intensity: f32,
        range: f32,
        inner_angle_deg: f32,
        outer_angle_deg: f32,
        cast_shadows: bool,
    },
    Camera3D {
        fov_y_degrees: f32,
        near: f32,
        far: f32,
        clear_color: [f32; 4],
    },
    AudioSource {
        volume: f32,
        pitch: f32,
        looping: bool,
        spatial_blend: f32,
        min_distance: f32,
        max_distance: f32,
    },
    UiText {
        font_size: f32,
        color: [f32; 4],
        character_spacing: f32,
        word_spacing: f32,
        paragraph_spacing: f32,
    },
    UiImage {
        color: [f32; 4],
        flip_x: bool,
        flip_y: bool,
    },
    Custom {
        fields: Vec<(String, String)>,
    },
}

/// Strictly validate and normalize a preset or kind-slug segment.
/// Rejects path traversal (`..`), separators (`/`, `\`, `:`), control characters,
/// Windows reserved device names, empty strings, leading/trailing dots, and names > 64 chars.
pub fn sanitize_preset_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Preset name cannot be empty.".into());
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(format!("Preset name exceeds {MAX_NAME_LEN} characters."));
    }
    if trimmed.contains("..") || trimmed.starts_with('.') || trimmed.ends_with('.') {
        return Err("Preset name cannot contain '..' or start/end with '.'.".into());
    }
    for ch in trimmed.chars() {
        if matches!(ch, '/' | '\\' | ':' | '\0' | '*' | '?' | '"' | '<' | '>' | '|') || ch.is_control() {
            return Err(format!("Preset name contains forbidden character: {ch:?}."));
        }
    }
    let stem = trimmed.split('.').next().unwrap_or(trimmed).trim_end();
    let upper = stem.to_ascii_uppercase();
    let is_reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| {
            upper.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
            })
        });
    if is_reserved {
        return Err(format!("Preset name cannot be a reserved device name: {trimmed:?}."));
    }
    Ok(trimmed.to_owned())
}

fn reject_symlink_if_exists(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || me_project::cache_paths::is_reparse_or_symlink(&meta) {
                return Err(format!("Refusing symlink or reparse point: {}", path.display()));
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Failed to inspect preset path: {err}")),
    }
}

fn reject_preset_chain(project_root: &Path, kind_slug: &str, name: Option<&str>) -> Result<PathBuf, String> {
    let safe_kind = sanitize_preset_name(kind_slug)?;
    let lib = project_root.join("Library");
    reject_symlink_if_exists(&lib)?;
    let presets = lib.join("ComponentPresets");
    reject_symlink_if_exists(&presets)?;
    let kind_dir = presets.join(safe_kind);
    reject_symlink_if_exists(&kind_dir)?;
    if let Some(raw_name) = name {
        let safe_name = sanitize_preset_name(raw_name)?;
        let file = kind_dir.join(format!("{safe_name}.ron"));
        reject_symlink_if_exists(&file)?;
        Ok(file)
    } else {
        Ok(kind_dir)
    }
}

fn all_finite(vals: &[f32]) -> bool {
    vals.iter().all(|v| v.is_finite())
}

fn validate_preset(preset: &ComponentPreset, expected_kind: &str) -> Result<(), String> {
    sanitize_preset_name(&preset.name)?;
    sanitize_preset_name(&preset.kind)?;
    if preset.kind != expected_kind {
        return Err(format!("Preset kind mismatch: expected '{expected_kind}', got '{}'.", preset.kind));
    }
    let valid = match (&preset.values, expected_kind) {
        (PresetPayload::Transform { position, rotation_deg, scale }, "Transform") => {
            all_finite(position) && all_finite(rotation_deg) && all_finite(scale)
        }
        (PresetPayload::DirectionalLight { color, intensity, .. }, "DirectionalLight") => {
            all_finite(color) && color.iter().all(|&c| c >= 0.0) && intensity.is_finite() && *intensity >= 0.0
        }
        (PresetPayload::PointLight { color, intensity, range }, "PointLight") => {
            all_finite(color) && color.iter().all(|&c| c >= 0.0)
                && intensity.is_finite() && *intensity >= 0.0
                && range.is_finite() && *range >= 0.0
        }
        (PresetPayload::SpotLight { color, intensity, range, inner_angle_deg, outer_angle_deg, .. }, "SpotLight") => {
            all_finite(color) && color.iter().all(|&c| c >= 0.0)
                && intensity.is_finite() && *intensity >= 0.0
                && range.is_finite() && *range >= 0.0
                && inner_angle_deg.is_finite() && (0.0..=179.0).contains(inner_angle_deg)
                && outer_angle_deg.is_finite() && (1.0..=179.0).contains(outer_angle_deg)
                && *outer_angle_deg >= *inner_angle_deg
        }
        (PresetPayload::Camera3D { fov_y_degrees, near, far, clear_color }, "Camera3D") => {
            fov_y_degrees.is_finite() && (1.0..=179.0).contains(fov_y_degrees)
                && near.is_finite() && *near > 0.0
                && far.is_finite() && *far > *near
                && all_finite(clear_color)
        }
        (PresetPayload::AudioSource { volume, pitch, spatial_blend, min_distance, max_distance, .. }, "AudioSource") => {
            volume.is_finite() && *volume >= 0.0
                && pitch.is_finite() && *pitch > 0.0
                && spatial_blend.is_finite() && (0.0..=1.0).contains(spatial_blend)
                && min_distance.is_finite() && *min_distance >= 0.0
                && max_distance.is_finite() && *max_distance >= *min_distance
        }
        (PresetPayload::UiText { font_size, color, character_spacing, word_spacing, paragraph_spacing }, "UiText") => {
            font_size.is_finite() && *font_size > 0.0
                && all_finite(color)
                && character_spacing.is_finite()
                && word_spacing.is_finite()
                && paragraph_spacing.is_finite()
        }
        (PresetPayload::UiImage { color, .. }, "UiImage") => all_finite(color),
        (PresetPayload::Custom { .. }, _) => true,
        _ => return Err(format!("Preset payload does not match kind '{expected_kind}'.")),
    };
    if !valid {
        return Err(format!("Preset '{expected_kind}/{}' contains non-finite or out-of-range values.", preset.name));
    }
    Ok(())
}

/// Allocate the next unused `<kind_slug>_<n>` preset name without overwriting existing presets.
pub fn next_preset_name(project_root: &Path, kind_slug: &str) -> String {
    let existing = list_presets(project_root, kind_slug);
    let prefix = format!("{kind_slug}_");
    let mut next_num = existing
        .iter()
        .filter_map(|name| name.strip_prefix(&prefix)?.parse::<u32>().ok())
        .max()
        .map_or(1, |m| m.saturating_add(1));
    while existing.contains(&format!("{kind_slug}_{next_num}")) {
        next_num = next_num.saturating_add(1);
    }
    format!("{kind_slug}_{next_num}")
}

#[cfg(test)]
fn preset_dir(project_root: &Path, kind_slug: &str) -> Result<PathBuf, String> {
    let safe_kind = sanitize_preset_name(kind_slug)?;
    Ok(project_root.join("Library").join("ComponentPresets").join(safe_kind))
}

/// List saved preset names (without `.ron` extension) for `kind_slug`.
pub fn list_presets(project_root: &Path, kind_slug: &str) -> Vec<String> {
    let Ok(dir) = reject_preset_chain(project_root, kind_slug, None) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if reject_symlink_if_exists(&path).is_err() {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("ron") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && sanitize_preset_name(stem).is_ok()
        {
            names.push(stem.to_owned());
        }
    }
    names.sort();
    names
}

/// Serialize and persist `preset` atomically to `<project_root>/Library/ComponentPresets/<kind>/<name>.ron`.
pub fn save_preset(project_root: &Path, preset: &ComponentPreset) -> Result<PathBuf, String> {
    validate_preset(preset, &preset.kind)?;
    let path = reject_preset_chain(project_root, &preset.kind, Some(&preset.name))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create preset dir: {e}"))?;
    }
    reject_preset_chain(project_root, &preset.kind, Some(&preset.name))?;
    let body = ron::ser::to_string_pretty(preset, ron::ser::PrettyConfig::default())
        .map_err(|e| format!("Failed to serialize preset: {e}"))?;
    if body.len() as u64 > MAX_PRESET_BYTES {
        return Err("Serialized preset exceeds 64 KiB limit.".into());
    }
    let tmp = path.with_extension("ron.tmp");
    reject_symlink_if_exists(&tmp)?;
    fs::write(&tmp, body).map_err(|e| format!("Failed to write preset temp file: {e}"))?;
    reject_symlink_if_exists(&path)?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed to finalize preset file: {e}")
    })?;
    Ok(path)
}

/// Load a preset from disk, enforcing strict path/symlink/range validation and a 64 KiB cap.
pub fn load_preset(project_root: &Path, kind_slug: &str, name: &str) -> Result<ComponentPreset, String> {
    let path = reject_preset_chain(project_root, kind_slug, Some(name))?;
    let safe_kind = sanitize_preset_name(kind_slug)?;
    let safe_name = sanitize_preset_name(name)?;
    if let Ok(canon_root) = project_root.canonicalize() {
        let rel = PathBuf::from("Library")
            .join("ComponentPresets")
            .join(&safe_kind)
            .join(format!("{safe_name}.ron"));
        me_project::contained_file(&canon_root, &rel, "PresetNotFound")
            .map_err(|e| format!("Preset path containment check failed: {e}"))?;
    }
    let meta = fs::symlink_metadata(&path).map_err(|e| format!("Failed to stat preset: {e}"))?;
    if meta.file_type().is_symlink() || me_project::cache_paths::is_reparse_or_symlink(&meta) {
        return Err("Refusing symlink preset file.".into());
    }
    if meta.len() > MAX_PRESET_BYTES {
        return Err("Preset file exceeds 64 KiB limit.".into());
    }
    let file = File::open(&path).map_err(|e| format!("Failed to open preset: {e}"))?;
    let mut text = String::new();
    file.take(MAX_PRESET_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("Failed to read preset: {e}"))?;
    if text.len() as u64 > MAX_PRESET_BYTES {
        return Err("Preset file exceeds 64 KiB limit.".into());
    }
    let preset = ron::from_str::<ComponentPreset>(&text)
        .map_err(|e| format!("Failed to parse preset RON: {e}"))?;
    validate_preset(&preset, &safe_kind)?;
    Ok(preset)
}

/// Delete a saved preset from disk.
#[cfg(test)]
pub fn delete_preset(project_root: &Path, kind_slug: &str, name: &str) -> Result<(), String> {
    let path = reject_preset_chain(project_root, kind_slug, Some(name))?;
    fs::remove_file(&path).map_err(|e| format!("Failed to delete preset: {e}"))
}

/// Capture a built-in component snapshot from `app.world` by kind name.
pub fn capture_from_world(app: &App, entity: Entity, kind: &str) -> Option<ComponentPreset> {
    let world = &app.world;
    let normalized = kind.trim();
    let (canonical_kind, values) = match normalized.to_ascii_lowercase().as_str() {
        "transform" => {
            let tr = world.get::<LocalTransform>(entity)?;
            (
                "Transform",
                PresetPayload::Transform {
                    position: tr.translation,
                    rotation_deg: quat_to_euler_deg(tr.rotation),
                    scale: tr.scale,
                },
            )
        }
        "directionallight" | "directional_light" | "directional light" => {
            let l = world.get::<DirectionalLight>(entity)?;
            (
                "DirectionalLight",
                PresetPayload::DirectionalLight {
                    color: l.color,
                    intensity: l.intensity,
                    cast_shadows: l.cast_shadows,
                },
            )
        }
        "pointlight" | "point_light" | "point light" => {
            let l = world.get::<PointLight>(entity)?;
            (
                "PointLight",
                PresetPayload::PointLight {
                    color: l.color,
                    intensity: l.intensity,
                    range: l.range,
                },
            )
        }
        "spotlight" | "spot_light" | "spot light" => {
            let l = world.get::<SpotLight>(entity)?;
            (
                "SpotLight",
                PresetPayload::SpotLight {
                    color: l.color,
                    intensity: l.intensity,
                    range: l.range,
                    inner_angle_deg: l.inner_angle_deg,
                    outer_angle_deg: l.outer_angle_deg,
                    cast_shadows: l.cast_shadows,
                },
            )
        }
        "camera3d" | "camera" => {
            let c = world.get::<Camera3D>(entity)?;
            (
                "Camera3D",
                PresetPayload::Camera3D {
                    fov_y_degrees: c.fov_y_degrees,
                    near: c.near,
                    far: c.far,
                    clear_color: c.clear_color,
                },
            )
        }
        "audiosource" | "audio_source" | "audio source" => {
            let s = world.get::<AudioSource>(entity)?;
            (
                "AudioSource",
                PresetPayload::AudioSource {
                    volume: s.volume,
                    pitch: s.pitch as f32,
                    looping: s.looping,
                    spatial_blend: if s.spatial { 1.0 } else { 0.0 },
                    min_distance: s.min_distance,
                    max_distance: s.max_distance,
                },
            )
        }
        "uitext" | "ui_text" | "text" => {
            let t = world.get::<UiText>(entity)?;
            (
                "UiText",
                PresetPayload::UiText {
                    font_size: t.font_size,
                    color: t.color,
                    character_spacing: t.character_spacing,
                    word_spacing: t.word_spacing,
                    paragraph_spacing: t.paragraph_spacing,
                },
            )
        }
        "uiimage" | "ui_image" | "image" => {
            let img = world.get::<UiImage>(entity)?;
            (
                "UiImage",
                PresetPayload::UiImage {
                    color: img.color,
                    flip_x: img.flip_x,
                    flip_y: img.flip_y,
                },
            )
        }
        _ => return None,
    };
    Some(ComponentPreset {
        kind: canonical_kind.into(),
        name: "Preset".into(),
        values,
    })
}

/// Convert a preset into transactional `SceneOp` edits targeting `entity`.
/// Skips entities that do not already carry the target component.
pub fn apply_to_world_ops(app: &App, entity: Entity, preset: &ComponentPreset) -> Vec<SceneOp> {
    if validate_preset(preset, &preset.kind).is_err() {
        return Vec::new();
    }
    let entity_bits = entity.to_bits();
    let world = &app.world;
    match &preset.values {
        PresetPayload::Transform { position, rotation_deg, scale } => {
            if world.get::<LocalTransform>(entity).is_none() {
                return Vec::new();
            }
            vec![SceneOp::SetTransform {
                entity_bits,
                translation: *position,
                rotation: euler_deg_to_quat(*rotation_deg),
                scale: *scale,
            }]
        }
        PresetPayload::DirectionalLight { color, intensity, cast_shadows } => {
            let Some(mut l) = world.get::<DirectionalLight>(entity).copied() else {
                return Vec::new();
            };
            l.color = *color;
            l.intensity = *intensity;
            l.cast_shadows = *cast_shadows;
            vec![canvas_op(entity_bits, CanvasComponentEdit::DirectionalLight(Some(l)))]
        }
        PresetPayload::PointLight { color, intensity, range } => {
            let Some(mut l) = world.get::<PointLight>(entity).copied() else {
                return Vec::new();
            };
            l.color = *color;
            l.intensity = *intensity;
            l.range = *range;
            vec![canvas_op(entity_bits, CanvasComponentEdit::PointLight(Some(l)))]
        }
        PresetPayload::SpotLight { color, intensity, range, inner_angle_deg, outer_angle_deg, cast_shadows } => {
            let Some(mut l) = world.get::<SpotLight>(entity).copied() else {
                return Vec::new();
            };
            l.color = *color;
            l.intensity = *intensity;
            l.range = *range;
            l.inner_angle_deg = *inner_angle_deg;
            l.outer_angle_deg = *outer_angle_deg;
            l.cast_shadows = *cast_shadows;
            vec![canvas_op(entity_bits, CanvasComponentEdit::SpotLight(Some(l)))]
        }
        PresetPayload::Camera3D { fov_y_degrees, near, far, clear_color } => {
            let Some(mut c) = world.get::<Camera3D>(entity).copied() else {
                return Vec::new();
            };
            c.fov_y_degrees = *fov_y_degrees;
            c.near = *near;
            c.far = *far;
            c.clear_color = *clear_color;
            vec![canvas_op(entity_bits, CanvasComponentEdit::Camera(Some(c)))]
        }
        PresetPayload::AudioSource { volume, pitch, looping, spatial_blend, min_distance, max_distance } => {
            let Some(src) = world.get::<AudioSource>(entity) else {
                return Vec::new();
            };
            let mut s = SerializedAudioSource::from(src);
            s.volume = *volume;
            s.pitch = *pitch;
            s.looping = *looping;
            s.spatial = *spatial_blend >= 0.5;
            s.min_distance = *min_distance;
            s.max_distance = *max_distance;
            vec![SceneOp::SetAudioSource { entity_bits, value: Some(s) }]
        }
        PresetPayload::UiText { font_size, color, character_spacing, word_spacing, paragraph_spacing } => {
            let Some(mut t) = world.get::<UiText>(entity).cloned() else {
                return Vec::new();
            };
            t.font_size = *font_size;
            t.color = *color;
            t.character_spacing = *character_spacing;
            t.word_spacing = *word_spacing;
            t.paragraph_spacing = *paragraph_spacing;
            vec![canvas_op(entity_bits, CanvasComponentEdit::Text(Some(t)))]
        }
        PresetPayload::UiImage { color, flip_x, flip_y } => {
            let Some(mut img) = world.get::<UiImage>(entity).cloned() else {
                return Vec::new();
            };
            img.color = *color;
            img.flip_x = *flip_x;
            img.flip_y = *flip_y;
            vec![canvas_op(entity_bits, CanvasComponentEdit::Image(Some(img)))]
        }
        PresetPayload::Custom { .. } => Vec::new(),
    }
}

fn canvas_op(entity_bits: u64, edit: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits, component: Box::new(edit) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("me_inspector_presets_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitize_rejects_traversal_and_invalid_chars() {
        assert_eq!(sanitize_preset_name("Hero Light").unwrap(), "Hero Light");
        assert_eq!(sanitize_preset_name("  Key_01  ").unwrap(), "Key_01");
        for bad in ["", "   ", ".", "..", "../evil", "a/b", "a\\b", "c:bad", ".hidden", "trail.", "nul\0byte"] {
            assert!(sanitize_preset_name(bad).is_err(), "expected error for {bad:?}");
        }
        let too_long = "a".repeat(65);
        assert!(sanitize_preset_name(&too_long).is_err());
    }

    #[test]
    fn save_list_load_delete_roundtrip() {
        let root = temp_root("crud");
        let preset = ComponentPreset {
            kind: "PointLight".into(),
            name: "WarmLamp".into(),
            values: PresetPayload::PointLight {
                color: [1.0, 0.7, 0.4],
                intensity: 12.5,
                range: 18.0,
            },
        };
        let path = save_preset(&root, &preset).unwrap();
        assert!(path.exists());
        assert_eq!(list_presets(&root, "PointLight"), vec!["WarmLamp"]);
        let loaded = load_preset(&root, "PointLight", "WarmLamp").unwrap();
        assert_eq!(loaded, preset);
        delete_preset(&root, "PointLight", "WarmLamp").unwrap();
        assert!(list_presets(&root, "PointLight").is_empty());
        assert!(load_preset(&root, "../PointLight", "WarmLamp").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn load_rejects_oversized_preset_file() {
        let root = temp_root("oversized");
        let dir = preset_dir(&root, "Transform").unwrap();
        fs::create_dir_all(&dir).unwrap();
        let big = dir.join("Big.ron");
        fs::write(&big, vec![b' '; (MAX_PRESET_BYTES as usize) + 16]).unwrap();
        assert!(load_preset(&root, "Transform", "Big").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn capture_and_apply_roundtrip_on_world() {
        let mut app = App::new();
        let tr = LocalTransform::from_trs(
            me_base::Vec3::new(1.0, 2.0, 3.0),
            me_base::Quat::from_array(euler_deg_to_quat([0.0, 90.0, 0.0])),
            me_base::Vec3::new(2.0, 2.0, 2.0),
        );
        let e = app.world.spawn((
            tr,
            PointLight { color: [0.2, 0.4, 0.8], intensity: 5.5, range: 20.0 },
            Camera3D { fov_y_degrees: 75.0, near: 0.2, far: 800.0, ..Default::default() },
            AudioSource { volume: 0.6, pitch: 1.25, looping: true, spatial: false, min_distance: 2.0, max_distance: 50.0, ..Default::default() },
            UiText { font_size: 18.0, character_spacing: 1.5, ..Default::default() },
            UiImage { color: [1.0, 0.5, 0.2, 0.9], flip_x: true, ..Default::default() },
        )).id();

        let tr_preset = capture_from_world(&app, e, "Transform").unwrap();
        let ops = apply_to_world_ops(&app, e, &tr_preset);
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], SceneOp::SetTransform { translation, scale, .. }
            if translation == [1.0, 2.0, 3.0] && scale == [2.0, 2.0, 2.0]));

        for kind in ["PointLight", "Camera3D", "AudioSource", "UiText", "UiImage"] {
            let p = capture_from_world(&app, e, kind).expect(kind);
            assert_eq!(apply_to_world_ops(&app, e, &p).len(), 1, "{kind}");
        }
        assert!(capture_from_world(&app, e, "NonExistent").is_none());
    }

    #[test]
    fn sanitize_rejects_windows_reserved_device_names() {
        for bad in ["CON", "con", "PRN", "aux", "NUL", "COM1", "com9", "LPT1", "lpt9", "CON.preset", "NUL.foo"] {
            assert!(sanitize_preset_name(bad).is_err(), "expected reserved rejection for {bad:?}");
        }
        assert!(sanitize_preset_name("CONSOLE").is_ok());
        assert!(sanitize_preset_name("COM10").is_ok());
    }

    #[test]
    fn load_rejects_non_finite_and_kind_mismatch_presets() {
        let root = temp_root("validate");
        let dir = preset_dir(&root, "PointLight").unwrap();
        fs::create_dir_all(&dir).unwrap();

        let nan_ron = r#"(kind:"PointLight",name:"Bad",values:PointLight(color:(1.0,1.0,1.0),intensity:NaN,range:10.0))"#;
        fs::write(dir.join("Bad.ron"), nan_ron).unwrap();
        assert!(load_preset(&root, "PointLight", "Bad").is_err());

        let inf_ron = r#"(kind:"PointLight",name:"Inf",values:PointLight(color:(1.0,1.0,1.0),intensity:inf,range:10.0))"#;
        fs::write(dir.join("Inf.ron"), inf_ron).unwrap();
        assert!(load_preset(&root, "PointLight", "Inf").is_err());

        let mismatch_ron = r#"(kind:"Camera3D",name:"Wrong",values:Camera3D(fov_y_degrees:60.0,near:0.1,far:100.0,clear_color:(0.0,0.0,0.0,1.0)))"#;
        fs::write(dir.join("Wrong.ron"), mismatch_ron).unwrap();
        assert!(load_preset(&root, "PointLight", "Wrong").is_err());

        let bad_cam = ComponentPreset {
            kind: "Camera3D".into(),
            name: "BadCam".into(),
            values: PresetPayload::Camera3D { fov_y_degrees: 60.0, near: 10.0, far: 5.0, clear_color: [0.0; 4] },
        };
        assert!(save_preset(&root, &bad_cam).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_skips_missing_components_and_next_suffix_does_not_overwrite() {
        let mut app = App::new();
        let bare = app.world.spawn_empty().id();
        let light_preset = ComponentPreset {
            kind: "PointLight".into(),
            name: "Warm".into(),
            values: PresetPayload::PointLight { color: [1.0, 1.0, 1.0], intensity: 2.0, range: 5.0 },
        };
        assert!(apply_to_world_ops(&app, bare, &light_preset).is_empty());

        let tr_preset = ComponentPreset {
            kind: "Transform".into(),
            name: "Origin".into(),
            values: PresetPayload::Transform { position: [0.0; 3], rotation_deg: [0.0; 3], scale: [1.0; 3] },
        };
        assert!(apply_to_world_ops(&app, bare, &tr_preset).is_empty());

        let root = temp_root("suffix");
        assert_eq!(next_preset_name(&root, "PointLight"), "PointLight_1");
        let p1 = ComponentPreset { name: "PointLight_1".into(), ..light_preset.clone() };
        save_preset(&root, &p1).unwrap();
        let p3 = ComponentPreset { name: "PointLight_3".into(), ..light_preset };
        save_preset(&root, &p3).unwrap();
        assert_eq!(next_preset_name(&root, "PointLight"), "PointLight_4");
        let _ = fs::remove_dir_all(&root);
    }
}
