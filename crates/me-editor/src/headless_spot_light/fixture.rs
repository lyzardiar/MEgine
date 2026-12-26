//! Derive every camera capture from the shipped scene document.

use super::{Result, require};
use me_base::{Quat, Vec3};
use me_scene::{EntityRecord, SceneAsset, format::{SerializedDirLight, SerializedPointLight}};
use serde::{Deserialize, Serialize};
use std::{f32::consts::FRAC_PI_2, path::Path};

pub(super) const PACK: &str = "assets/spot-light-3d";
pub(super) const MAIN: &str = "scenes/Main.mscene.ron";
pub(super) const LEGACY: &str = "scenes/LegacySpotNamedPointV19.mscene.bin";
pub(super) const SHOWCASE: &str = "assets/pbr-showcase/scenes/Main.mscene";
pub(super) const CASES: &[&str] = &[
    "Main", "Point", "Rotated", "Near", "Far", "BeyondRange", "Shadow",
    "ShadowsOff", "HardEdge", "Scaled", "Degenerate", "ClampedRange",
    "Angle160", "Angle170", "Angle170Off", "Angle170Pair", "ParentOff", "Disabled",
    "PointParentOff", "Directional", "DirectionalParentOff",
];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub(super) struct Spot {
    pub enabled: bool,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub inner_angle_deg: f32,
    pub outer_angle_deg: f32,
    pub cast_shadows: bool,
    pub shadow_bias: f32,
    pub shadow_near: f32,
}

pub(super) fn record<'a>(scene: &'a SceneAsset, name: &str) -> Result<&'a EntityRecord> {
    scene.entities.iter().find(|record| record.name == name).ok_or_else(|| format!("Missing entity {name}").into())
}

pub(super) fn record_mut<'a>(scene: &'a mut SceneAsset, name: &str) -> Result<&'a mut EntityRecord> {
    scene.entities.iter_mut().find(|record| record.name == name).ok_or_else(|| format!("Missing entity {name}").into())
}

pub(super) fn spot(entity: &EntityRecord) -> Result<Option<Spot>> {
    let data = serde_json::to_value(entity)?;
    data.get("spot_light").filter(|field| !field.is_null()).map(|field| serde_json::from_value(field.clone()).map_err(Into::into)).transpose()
}

pub(super) fn hero(scene: &SceneAsset) -> Result<Spot> {
    spot(record(scene, "HeroSpot")?)?.ok_or_else(|| "HeroSpot did not deserialize as SpotLight".into())
}

fn set_spot(entity: &mut EntityRecord, spot: Option<Spot>) -> Result {
    let mut data = serde_json::to_value(&*entity)?;
    data["spot_light"] = serde_json::to_value(spot)?;
    *entity = serde_json::from_value(data)?;
    require(self::spot(entity)? == spot, "scene codec did not preserve the authored SpotLight payload")
}

pub(super) fn rotation() -> Quat {
    Quat::from_rotation_z(35_f32.to_radians()) * Quat::from_rotation_x(-FRAC_PI_2)
}

pub(super) fn verify_source(scene: &SceneAsset) -> Result {
    use me_render::{CameraClearFlags, CameraProjection};
    let camera = record(scene, "MeasureCam")?;
    let lens = camera.camera.as_ref().ok_or("MeasureCam lacks its camera")?;
    let ground = record(scene, "GroundPlane")?;
    let mesh = ground.mesh.as_ref().ok_or("GroundPlane lacks its mesh")?;
    let blocker = record(scene, "ShadowBox")?;
    let light = record(scene, "HeroSpot")?;
    require(camera.translation == [0.0, 10.0, 0.0] && lens.projection == CameraProjection::Orthographic &&
        lens.orthographic_size == 4.5 && lens.clear_flags == CameraClearFlags::SolidColor && lens.clear_color == [0.0, 0.0, 0.0, 1.0] &&
        (Quat::from_array(camera.rotation) * Vec3::NEG_Z).distance(Vec3::NEG_Y) < 1e-5, "measurement camera calibration changed")?;
    require(ground.translation == [0.0; 3] && ground.scale == [1.0; 3] && mesh.mesh_id == 2 &&
        mesh.base_color == [0.85, 0.85, 0.85, 1.0] && mesh.metallic == 0.0 && mesh.roughness == 1.0 && mesh.receive_shadows,
        "diffuse receiver calibration changed")?;
    require(!blocker.active && blocker.translation == [0.4, 2.0, 0.0] && blocker.scale == [0.3, 0.2, 0.3] &&
        blocker.mesh.as_ref().is_some_and(|mesh| mesh.mesh_id == 0 && mesh.cast_shadows == 1), "shadow caster calibration changed")?;
    require(light.translation == [0.0, 4.0, 0.0] && light.parent_id == Some(record(scene, "LightRig")?.stable_id) &&
        (Quat::from_array(light.rotation) * Vec3::NEG_Z).distance(Vec3::NEG_Y) < 1e-5 && hero(scene)? == Spot {
            enabled: true, color: [1.0; 3], intensity: 24.0, range: 10.0, inner_angle_deg: 30.0,
            outer_angle_deg: 60.0, cast_shadows: true, shadow_bias: 0.002, shadow_near: 0.2,
        } && scene.entities.iter().all(|entity| entity.dir_light.is_none() && entity.point_light.is_none()), "HeroSpot calibration changed")
}

pub(super) fn variant(source: &SceneAsset, case: &str) -> Result<SceneAsset> {
    let mut scene = source.clone();
    scene.name = case.into();
    record_mut(&mut scene, "LightRig")?.active = !matches!(case, "ParentOff" | "PointParentOff" | "DirectionalParentOff");
    record_mut(&mut scene, "ShadowBox")?.active = matches!(case, "Shadow" | "ShadowsOff" | "Angle160" | "Angle170" | "Angle170Off" | "Angle170Pair");
    let light = record_mut(&mut scene, "HeroSpot")?;
    let mut spot = self::spot(light)?.ok_or("source has no SpotLight")?;
    match case {
        "Point" | "PointParentOff" => light.point_light = Some(SerializedPointLight { color: spot.color, intensity: spot.intensity, range: spot.range }),
        "Directional" | "DirectionalParentOff" => light.dir_light = Some(SerializedDirLight { color: spot.color, intensity: 1.5, cast_shadows: true, ..Default::default() }),
        "Rotated" => light.rotation = rotation().to_array(),
        "Near" => light.translation[1] = 2.5,
        "Far" => light.translation[1] = 7.0,
        "BeyondRange" => spot.range = 3.5,
        "ShadowsOff" => spot.cast_shadows = false,
        "HardEdge" => spot.inner_angle_deg = spot.outer_angle_deg,
        "Scaled" => light.scale = [3.5, 0.25, 5.0],
        "Degenerate" => light.scale = [1.0, 1.0, 1e-8],
        "ClampedRange" => spot.range = -12.0,
        "Angle160" => spot.outer_angle_deg = 160.0,
        "Angle170" | "Angle170Off" | "Angle170Pair" => { spot.outer_angle_deg = 170.0; spot.cast_shadows = case != "Angle170Off"; }
        "Disabled" => spot.enabled = false,
        "Main" | "Shadow" | "ParentOff" => {}
        _ => return Err(format!("unknown SpotLight capture case {case}").into()),
    }
    set_spot(light, (light.point_light.is_none() && light.dir_light.is_none()).then_some(spot))?;
    if case == "Angle170Pair" {
        let mut peer = light.clone();
        peer.stable_id = 6;
        peer.name = "SecondWideSpot".into();
        peer.translation[0] = 5.0;
        spot.intensity = 0.1;
        set_spot(&mut peer, Some(spot))?;
        scene.entities.push(peer);
    }
    Ok(scene)
}

pub(super) fn legacy(path: &Path) -> Result<SceneAsset> {
    require(std::fs::read(path)?.starts_with(b"MSCENE19"), "legacy point fixture must retain the original MSCENE19 header")?;
    let scene = me_scene::load_scene_bin(path)?;
    let old = record(&scene, "SpotLight_0")?;
    require(old.point_light.as_ref().is_some_and(|point| point.color == [0.75, 0.88, 1.0] && point.intensity == 18.0 && point.range == 18.0) &&
        old.dir_light.is_none() && spot(old)?.is_none(), "historical SpotLight_0 was not preserved as a PointLight")?;
    Ok(scene)
}
