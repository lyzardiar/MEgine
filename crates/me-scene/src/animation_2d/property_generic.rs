//! Read/write adapters for the 24 generic component properties animated by 2D/3D clips.

use super::AnimationValue2D;
use crate::{EntityRecord, RectTransform};
use bevy_ecs::prelude::*;
use me_anim::anim2d::GenericProperty;
use me_audio::AudioSource;
use me_base::{EulerRot, Quat};
use me_ecs::LocalTransform;
use me_render::{Camera3D, DirectionalLight, Light2D, MeshRenderer, PointLight, PostProcessVolume3D, SpotLight};

pub(super) fn clamp_value(prop: GenericProperty, value: &AnimationValue2D) -> Option<AnimationValue2D> {
    match (prop, value) {
        (_, AnimationValue2D::Scalar(v)) => Some(AnimationValue2D::Scalar(prop.clamp_scalar(*v))),
        (_, AnimationValue2D::Vec2(v)) => Some(AnimationValue2D::Vec2(v.map(|x| prop.clamp_scalar(x)))),
        (_, AnimationValue2D::Vec3(v)) => Some(AnimationValue2D::Vec3(v.map(|x| prop.clamp_scalar(x)))),
        _ => None,
    }
}

fn normalized_quat(raw: [f32; 4]) -> Quat {
    let q = Quat::from_array(raw);
    if q.is_finite() && q.length_squared() > 1e-12 { q.normalize() } else { Quat::IDENTITY }
}

pub(super) fn read(world: &World, target: Entity, prop: GenericProperty) -> Option<AnimationValue2D> {
    use AnimationValue2D::*;
    use GenericProperty::*;
    Some(match prop {
        LocalScale => Vec3(world.get::<LocalTransform>(target)?.scale),
        LocalRotationZ => {
            let rot = world.get::<LocalTransform>(target)?.rotation;
            let (_, _, z) = normalized_quat(rot).to_euler(EulerRot::YXZ);
            Scalar(z.to_degrees())
        }
        RectSizeDelta => Vec2(world.get::<RectTransform>(target)?.size_delta),
        MeshBaseColor => {
            let c = world.get::<MeshRenderer>(target)?.base_color;
            Vec3([c[0], c[1], c[2]])
        }
        MeshOpacity => Scalar(world.get::<MeshRenderer>(target)?.base_color[3]),
        MeshMetallic => Scalar(world.get::<MeshRenderer>(target)?.metallic),
        MeshRoughness => Scalar(world.get::<MeshRenderer>(target)?.roughness),
        MeshEmissive => Vec3(world.get::<MeshRenderer>(target)?.emissive),
        PointLightColor => Vec3(world.get::<PointLight>(target)?.color),
        PointLightIntensity => Scalar(world.get::<PointLight>(target)?.intensity),
        PointLightRange => Scalar(world.get::<PointLight>(target)?.range),
        DirLightColor => Vec3(world.get::<DirectionalLight>(target)?.color),
        DirLightIntensity => Scalar(world.get::<DirectionalLight>(target)?.intensity),
        SpotLightColor => Vec3(world.get::<SpotLight>(target)?.color),
        SpotLightIntensity => Scalar(world.get::<SpotLight>(target)?.intensity),
        SpotLightRange => Scalar(world.get::<SpotLight>(target)?.range),
        Light2DColor => Vec3(world.get::<Light2D>(target)?.color),
        Light2DIntensity => Scalar(world.get::<Light2D>(target)?.intensity),
        Light2DRadius => Scalar(world.get::<Light2D>(target)?.outer_radius),
        CameraFov => Scalar(world.get::<Camera3D>(target)?.fov_y_degrees),
        CameraOrthoSize => Scalar(world.get::<Camera3D>(target)?.orthographic_size),
        AudioVolume => Scalar(world.get::<AudioSource>(target)?.volume),
        AudioPitch => Scalar(world.get::<AudioSource>(target)?.pitch as f32),
        PostProcessWeight => Scalar(world.get::<PostProcessVolume3D>(target)?.weight),
    })
}

fn same_value(a: &AnimationValue2D, b: &AnimationValue2D) -> bool {
    match (a, b) {
        (AnimationValue2D::Scalar(x), AnimationValue2D::Scalar(y)) => x.to_bits() == y.to_bits(),
        (AnimationValue2D::Vec2(x), AnimationValue2D::Vec2(y)) => x.map(f32::to_bits) == y.map(f32::to_bits),
        (AnimationValue2D::Vec3(x), AnimationValue2D::Vec3(y)) => x.map(f32::to_bits) == y.map(f32::to_bits),
        _ => false,
    }
}

pub(crate) fn write(world: &mut World, target: Entity, prop: GenericProperty, value: &AnimationValue2D) {
    use AnimationValue2D::*;
    use GenericProperty::*;
    let Some(clamped) = clamp_value(prop, value) else { return };
    let Some(current) = read(world, target, prop) else { return };
    if same_value(&current, &clamped) { return; }
    match (prop, clamped) {
        (LocalScale, Vec3(scale)) => world.get_mut::<LocalTransform>(target).unwrap().scale = scale,
        (LocalRotationZ, Scalar(deg)) => {
            let mut tr = world.get_mut::<LocalTransform>(target).unwrap();
            let (y, x, _) = normalized_quat(tr.rotation).to_euler(EulerRot::YXZ);
            tr.rotation = Quat::from_euler(EulerRot::YXZ, y, x, deg.to_radians()).normalize().to_array();
        }
        (RectSizeDelta, Vec2(size)) => world.get_mut::<RectTransform>(target).unwrap().size_delta = size,
        (MeshBaseColor, Vec3(rgb)) => world.get_mut::<MeshRenderer>(target).unwrap().base_color[..3].copy_from_slice(&rgb),
        (MeshOpacity, Scalar(a)) => world.get_mut::<MeshRenderer>(target).unwrap().base_color[3] = a,
        (MeshMetallic, Scalar(v)) => world.get_mut::<MeshRenderer>(target).unwrap().metallic = v,
        (MeshRoughness, Scalar(v)) => world.get_mut::<MeshRenderer>(target).unwrap().roughness = v,
        (MeshEmissive, Vec3(rgb)) => world.get_mut::<MeshRenderer>(target).unwrap().emissive = rgb,
        (PointLightColor, Vec3(rgb)) => world.get_mut::<PointLight>(target).unwrap().color = rgb,
        (PointLightIntensity, Scalar(v)) => world.get_mut::<PointLight>(target).unwrap().intensity = v,
        (PointLightRange, Scalar(v)) => world.get_mut::<PointLight>(target).unwrap().range = v,
        (DirLightColor, Vec3(rgb)) => world.get_mut::<DirectionalLight>(target).unwrap().color = rgb,
        (DirLightIntensity, Scalar(v)) => world.get_mut::<DirectionalLight>(target).unwrap().intensity = v,
        (SpotLightColor, Vec3(rgb)) => world.get_mut::<SpotLight>(target).unwrap().color = rgb,
        (SpotLightIntensity, Scalar(v)) => world.get_mut::<SpotLight>(target).unwrap().intensity = v,
        (SpotLightRange, Scalar(v)) => world.get_mut::<SpotLight>(target).unwrap().range = v,
        (Light2DColor, Vec3(rgb)) => world.get_mut::<Light2D>(target).unwrap().color = rgb,
        (Light2DIntensity, Scalar(v)) => world.get_mut::<Light2D>(target).unwrap().intensity = v,
        (Light2DRadius, Scalar(v)) => {
            let mut light = world.get_mut::<Light2D>(target).unwrap();
            light.outer_radius = v;
            light.inner_radius = light.inner_radius.min(v);
        }
        (CameraFov, Scalar(v)) => world.get_mut::<Camera3D>(target).unwrap().fov_y_degrees = v,
        (CameraOrthoSize, Scalar(v)) => world.get_mut::<Camera3D>(target).unwrap().orthographic_size = v,
        (AudioVolume, Scalar(v)) => world.get_mut::<AudioSource>(target).unwrap().volume = v,
        (AudioPitch, Scalar(v)) => world.get_mut::<AudioSource>(target).unwrap().pitch = f64::from(v),
        (PostProcessWeight, Scalar(v)) => world.get_mut::<PostProcessVolume3D>(target).unwrap().weight = v,
        _ => {}
    }
}

pub(super) fn write_record(record: &mut EntityRecord, prop: GenericProperty, value: &AnimationValue2D) {
    use AnimationValue2D::*;
    use GenericProperty::*;
    let Some(clamped) = clamp_value(prop, value) else { return };
    match (prop, clamped) {
        (LocalScale, Vec3(scale)) => record.scale = scale,
        (LocalRotationZ, Scalar(deg)) => {
            let (y, x, _) = normalized_quat(record.rotation).to_euler(EulerRot::YXZ);
            record.rotation = Quat::from_euler(EulerRot::YXZ, y, x, deg.to_radians()).normalize().to_array();
        }
        (RectSizeDelta, Vec2(size)) => {
            if let Some(rect) = &mut record.rect_transform { rect.size_delta = size; }
        }
        (MeshBaseColor, Vec3(rgb)) => {
            if let Some(mesh) = &mut record.mesh { mesh.base_color[..3].copy_from_slice(&rgb); }
        }
        (MeshOpacity, Scalar(a)) => {
            if let Some(mesh) = &mut record.mesh { mesh.base_color[3] = a; }
        }
        (MeshMetallic, Scalar(v)) => {
            if let Some(mesh) = &mut record.mesh { mesh.metallic = v; }
        }
        (MeshRoughness, Scalar(v)) => {
            if let Some(mesh) = &mut record.mesh { mesh.roughness = v; }
        }
        (MeshEmissive, Vec3(rgb)) => {
            if let Some(mesh) = &mut record.mesh { mesh.emissive = rgb; }
        }
        (PointLightColor, Vec3(rgb)) => {
            if let Some(light) = &mut record.point_light { light.color = rgb; }
        }
        (PointLightIntensity, Scalar(v)) => {
            if let Some(light) = &mut record.point_light { light.intensity = v; }
        }
        (PointLightRange, Scalar(v)) => {
            if let Some(light) = &mut record.point_light { light.range = v; }
        }
        (DirLightColor, Vec3(rgb)) => {
            if let Some(light) = &mut record.dir_light { light.color = rgb; }
        }
        (DirLightIntensity, Scalar(v)) => {
            if let Some(light) = &mut record.dir_light { light.intensity = v; }
        }
        (SpotLightColor, Vec3(rgb)) => {
            if let Some(light) = &mut record.spot_light { light.color = rgb; }
        }
        (SpotLightIntensity, Scalar(v)) => {
            if let Some(light) = &mut record.spot_light { light.intensity = v; }
        }
        (SpotLightRange, Scalar(v)) => {
            if let Some(light) = &mut record.spot_light { light.range = v; }
        }
        (Light2DColor, Vec3(rgb)) => {
            if let Some(light) = &mut record.light_2d { light.color = rgb; }
        }
        (Light2DIntensity, Scalar(v)) => {
            if let Some(light) = &mut record.light_2d { light.intensity = v; }
        }
        (Light2DRadius, Scalar(v)) => {
            if let Some(light) = &mut record.light_2d {
                light.outer_radius = v;
                light.inner_radius = light.inner_radius.min(v);
            }
        }
        (CameraFov, Scalar(v)) => {
            if let Some(camera) = &mut record.camera { camera.fov_y_degrees = v; }
        }
        (CameraOrthoSize, Scalar(v)) => {
            if let Some(camera) = &mut record.camera { camera.orthographic_size = v; }
        }
        (AudioVolume, Scalar(v)) => {
            if let Some(audio) = &mut record.audio_source { audio.volume = v; }
        }
        (AudioPitch, Scalar(v)) => {
            if let Some(audio) = &mut record.audio_source { audio.pitch = v; }
        }
        (PostProcessWeight, Scalar(v)) => {
            if let Some(volume) = &mut record.post_process_volume_3d { volume.weight = v; }
        }
        _ => {}
    }
}
