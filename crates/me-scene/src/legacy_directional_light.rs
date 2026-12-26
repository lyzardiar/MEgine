//! Shared decoder for directional lights in legacy JSON scenes.

use me_render::DirectionalLight;
use serde::{Deserialize, Deserializer, de::Error};

#[derive(Deserialize)]
struct LegacyDirectionalLight {
    #[serde(default, deserialize_with = "present")]
    color: Option<[f32; 4]>,
    #[serde(default, deserialize_with = "present")]
    intensity: Option<f32>,
    #[serde(default = "default_true")]
    cast_shadows: bool,
    shadow_strength: Option<f32>,
    shadow_distance: Option<f32>,
    shadow_bias: Option<f32>,
    shadow_normal_bias: Option<f32>,
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Option<T>, D::Error> { T::deserialize(deserializer).map(Some) }
fn default_true() -> bool { true }

impl LegacyDirectionalLight {
    fn into_light(self, color: [f32; 4], intensity: f32) -> DirectionalLight {
        let [r, g, b, _] = color;
        DirectionalLight {
            color: [r, g, b], intensity, cast_shadows: self.cast_shadows, shadow_strength: self.shadow_strength, shadow_distance: self.shadow_distance,
            shadow_bias: self.shadow_bias, shadow_normal_bias: self.shadow_normal_bias,
        }.normalized_shadows()
    }
}

pub fn deserialize_editor<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<DirectionalLight>, D::Error> {
    Ok(Option::<LegacyDirectionalLight>::deserialize(deserializer)?.map(|light| {
        let color = light.color.unwrap_or([1.0; 4]);
        let intensity = light.intensity.unwrap_or(3.0);
        light.into_light(color, intensity)
    }))
}

pub fn deserialize_player<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<DirectionalLight>, D::Error> {
    Option::<LegacyDirectionalLight>::deserialize(deserializer)?.map(|light| {
        let color = light.color.ok_or_else(|| D::Error::missing_field("color"))?;
        let intensity = light.intensity.ok_or_else(|| D::Error::missing_field("intensity"))?;
        Ok(light.into_light(color, intensity))
    }).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_preserves_missing_field_defaults_and_explicit_zero() {
        let missing = deserialize_editor(&mut serde_json::Deserializer::from_str("{}")).unwrap().unwrap();
        assert_eq!(missing, DirectionalLight { color: [1.0; 3], intensity: 3.0, ..Default::default() });
        let source = r#"{"cast_shadows":false,"shadow_strength":0,"shadow_distance":0,"shadow_bias":0,"shadow_normal_bias":0}"#;
        let zero = deserialize_editor(&mut serde_json::Deserializer::from_str(source)).unwrap().unwrap();
        assert_eq!(zero, DirectionalLight { cast_shadows: false, shadow_strength: Some(0.0), shadow_distance: Some(0.0), shadow_bias: Some(0.0), shadow_normal_bias: Some(0.0), ..missing });
    }

    #[test]
    fn player_requires_color_and_intensity_and_normalizes_shadows() {
        for source in ["{}", r#"{"color":[1,1,1,1]}"#, r#"{"intensity":3}"#] {
            assert!(deserialize_player(&mut serde_json::Deserializer::from_str(source)).is_err());
        }
        let source = r#"{"color":[0.25,0.5,0.75,0],"intensity":4,"shadow_strength":2,"shadow_distance":200,"shadow_bias":9,"shadow_normal_bias":-1}"#;
        let light = deserialize_player(&mut serde_json::Deserializer::from_str(source)).unwrap().unwrap();
        assert_eq!(light, DirectionalLight { color: [0.25, 0.5, 0.75], intensity: 4.0, cast_shadows: true, shadow_strength: Some(1.0), shadow_distance: Some(160.0), shadow_bias: Some(0.05), shadow_normal_bias: Some(0.0) });
    }

    #[test]
    fn incompatible_legacy_field_types_are_rejected() {
        for source in [r#"{"color":null,"intensity":3}"#, r#"{"color":[1,1,1,1],"intensity":null}"#, r#"{"color":[1,1,1,1],"intensity":3,"shadow_bias":"0.001"}"#] {
            assert!(deserialize_editor(&mut serde_json::Deserializer::from_str(source)).is_err());
            assert!(deserialize_player(&mut serde_json::Deserializer::from_str(source)).is_err());
        }
    }
}
