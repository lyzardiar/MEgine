//! Shared decoder for the Camera3D component in legacy JSON scenes.

use me_render::{Camera3D, CameraClearFlags};
use serde::{Deserialize, Deserializer};

#[derive(Deserialize)]
#[serde(default)]
struct LegacyCamera {
    fov_y_degrees: f32,
    near: f32,
    far: f32,
    primary: bool,
    active: bool,
    clear_flags: String,
    clear_color: Option<[f32; 4]>,
}

impl Default for LegacyCamera {
    fn default() -> Self {
        Self { fov_y_degrees: 60.0, near: 0.15, far: 600.0, primary: true, active: true, clear_flags: String::new(), clear_color: None }
    }
}

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Camera3D>, D::Error> {
    Ok(Option::<LegacyCamera>::deserialize(deserializer)?.map(|camera| {
        let mut decoded = Camera3D::default();
        decoded.fov_y_degrees = camera.fov_y_degrees;
        decoded.near = camera.near;
        decoded.far = camera.far;
        decoded.active = camera.primary && camera.active;
        let (clear_flags, clear_color) = match camera.clear_flags.as_str() {
            "solid_color" => (CameraClearFlags::SolidColor, decoded.clear_color),
            // Transparent background pixels allow tonemapping to composite the sky.
            _ => (CameraClearFlags::Skybox, [0.0; 4]),
        };
        decoded.clear_flags = clear_flags;
        decoded.clear_color = camera.clear_color.unwrap_or(clear_color);
        decoded
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Components {
        #[serde(rename = "Camera3D", default, deserialize_with = "deserialize")]
        camera: Option<Camera3D>,
    }

    fn camera(input: &str) -> Camera3D { deserialize(&mut serde_json::Deserializer::from_str(input)).unwrap().unwrap() }

    #[test]
    fn absent_camera_stays_absent() {
        assert!(serde_json::from_str::<Components>("{}").unwrap().camera.is_none());
        assert!(serde_json::from_str::<Components>(r#"{"Camera3D":null}"#).unwrap().camera.is_none());
    }

    #[test]
    fn skybox_defaults_preserve_legacy_perspective_and_composite_the_sky() {
        let expected = Camera3D { near: 0.15, far: 600.0, clear_color: [0.0; 4], ..Default::default() };
        assert_eq!(camera("{}"), expected);
        assert_eq!(camera(r#"{"clear_flags":"skybox"}"#), expected);
        assert_eq!(camera(r#"{"clear_flags":"unknown"}"#), expected);
    }

    #[test]
    fn explicit_projection_values_and_clear_color_are_preserved() {
        let source = r#"{"fov_y_degrees":70,"near":0.25,"far":1000,"clear_color":[0.1,0.2,0.3,0.4]}"#;
        let decoded = camera(source);
        assert_eq!((decoded.fov_y_degrees, decoded.near, decoded.far), (70.0, 0.25, 1000.0));
        assert_eq!(decoded.clear_flags, CameraClearFlags::Skybox);
        assert_eq!(decoded.clear_color, [0.1, 0.2, 0.3, 0.4]);
    }

    #[test]
    fn solid_color_uses_the_engine_default_only_when_omitted() {
        let decoded = camera(r#"{"clear_flags":"solid_color"}"#);
        assert_eq!(decoded.clear_flags, CameraClearFlags::SolidColor);
        assert_eq!(decoded.clear_color, Camera3D::default().clear_color);
        assert_eq!(camera(r#"{"clear_flags":"solid_color","clear_color":[0,0.5,1,1]}"#).clear_color, [0.0, 0.5, 1.0, 1.0]);
    }

    #[test]
    fn active_camera_must_be_enabled_and_primary() {
        assert!(camera(r#"{"active":true,"primary":true}"#).active);
        assert!(!camera(r#"{"active":false}"#).active);
        assert!(!camera(r#"{"primary":false}"#).active);
    }
}
