//! Headless acceptance inputs and observations shared by the two screen hosts.

use crate::{CanvasOwner, CanvasRuntime, ScreenCameraTargets2D, canvas_replay::{CanvasEvent, parse_event_script}};
use bevy_ecs::prelude::{Entity, World};
use me_render::{Camera3D, CameraStack2D, ScreenCameraTarget2D};
use me_scene::{InputContentType, SceneName, UiButton, UiImage, UiInputField, UiRawImage, scene_record_id};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Deserialize)]
pub struct CameraStackProbe { pub frames: Vec<ProbeFrame> }

#[derive(Deserialize)]
pub struct ProbeFrame {
    #[serde(default)]
    pub before: Vec<ProbeEdit>,
    #[serde(default)]
    input: String,
}

#[derive(Deserialize)]
pub enum ProbeEdit {
    OverlayOrder(String, Vec<usize>),
    CameraActive(String, bool),
    StackEnabled(String, bool),
    Target(String, ProbeTarget),
    Raycast(String, bool),
    ImageFrom(String, String),
    RawImageTextureFrom(String, String),
}

#[derive(Deserialize)]
pub enum ProbeTarget { Screen, AuxiliaryPresented, AuxiliaryUnavailable }

impl ProbeFrame {
    pub fn events(&self, path: &Path) -> Result<Vec<CanvasEvent>, String> {
        Ok(parse_event_script(if self.input.is_empty() { "[]" } else { &self.input }, path)?.into_iter().flatten().collect())
    }
}

impl ProbeEdit {
    pub fn apply(self, world: &mut World) -> Result<(), String> {
        let name = match &self {
            Self::OverlayOrder(name, _) | Self::CameraActive(name, _) | Self::StackEnabled(name, _) | Self::Target(name, _) | Self::Raycast(name, _) => name,
            Self::ImageFrom(name, _) | Self::RawImageTextureFrom(name, _) => name,
        };
        let mut query = world.query::<(Entity, &SceneName)>();
        let mut matches = query.iter(world).filter(|(_, candidate)| candidate.0 == *name);
        let entity = match (matches.next(), matches.next()) {
            (Some((entity, _)), None) => entity,
            _ => return Err(format!("expected exactly one probe entity named {name}")),
        };
        match self {
            Self::OverlayOrder(name, order) => {
                let mut stack = world.get_mut::<CameraStack2D>(entity).ok_or_else(|| format!("missing CameraStack2D on {name}"))?;
                let mut indices = order.clone();
                indices.sort_unstable();
                if indices.into_iter().ne(0..stack.overlays.len()) { return Err(format!("invalid overlay slot permutation on {name}")); }
                stack.overlays = order.into_iter().map(|index| stack.overlays[index]).collect();
            }
            Self::CameraActive(name, active) => world.get_mut::<Camera3D>(entity).ok_or_else(|| format!("missing Camera3D on {name}"))?.active = active,
            Self::StackEnabled(name, enabled) => world.get_mut::<CameraStack2D>(entity).ok_or_else(|| format!("missing CameraStack2D on {name}"))?.enabled = enabled,
            Self::Target(_, target) => {
                let target = match target { ProbeTarget::Screen => ScreenCameraTarget2D::Screen, ProbeTarget::AuxiliaryPresented => ScreenCameraTarget2D::AuxiliaryPresented,
                    ProbeTarget::AuxiliaryUnavailable => ScreenCameraTarget2D::AuxiliaryUnavailable };
                world.get_resource_or_insert_with(ScreenCameraTargets2D::default).set(entity, target);
            }
            Self::Raycast(name, enabled) => world.get_mut::<UiImage>(entity).ok_or_else(|| format!("missing UiImage on {name}"))?.raycast_target = enabled,
            Self::ImageFrom(_, ref source) => {
                let mut candidates = query.iter(world).filter(|(_, candidate)| candidate.0 == *source);
                let source_entity = match (candidates.next(), candidates.next()) {
                    (Some((entity, _)), None) => entity,
                    _ => return Err(format!("expected exactly one Image replay source {source}")),
                };
                let image = world.get::<UiImage>(source_entity).ok_or_else(|| format!("missing UiImage on {source}"))?.clone();
                *world.get_mut::<UiImage>(entity).ok_or_else(|| format!("missing UiImage on {name}"))? = image;
            }
            Self::RawImageTextureFrom(_, ref source) => {
                let mut candidates = query.iter(world).filter(|(_, candidate)| candidate.0 == *source);
                let source_entity = match (candidates.next(), candidates.next()) {
                    (Some((entity, _)), None) => entity,
                    _ => return Err(format!("expected exactly one RawImage replay source {source}")),
                };
                let texture = world.get::<UiRawImage>(source_entity).ok_or("missing source RawImage")?.texture.clone();
                world.get_mut::<UiRawImage>(entity).ok_or("missing runtime RawImage")?.texture = texture;
            }
        }
        Ok(())
    }
}

pub fn snapshot(world: &mut World, size: [u32; 2], step: usize) -> Value {
    let mut controls = world.query_filtered::<Entity, bevy_ecs::query::Or<(bevy_ecs::query::With<UiButton>, bevy_ecs::query::With<UiInputField>)>>();
    let runtime = world.resource::<CanvasRuntime>();
    let frame = runtime.frame();
    let name = |entity| world.get::<SceneName>(entity).map_or("", |name| name.0.as_str());
    let rect = |entity| frame.clipped_screen_rect(entity).map(|rect| [rect.x, rect.y, rect.width, rect.height]);
    let camera = |entity| json!({"name": name(entity), "id": scene_record_id(world, entity)});
    let members: Vec<_> = frame.screen.iter().flat_map(|plan| plan.cameras()).map(|member| {
        json!({"camera": member.entity.map(camera), "layer_mask": member.layer_mask})
    }).collect();
    let roots: Vec<_> = frame.roots.iter().map(|root| {
        let owner = match root.owner { CanvasOwner::Camera(entity) => Some(camera(entity)), _ => None };
        json!({"name": name(root.entity), "mode": format!("{:?}", root.mode), "camera": owner})
    }).collect();
    let mut entities: Vec<_> = controls.iter(world).collect();
    entities.sort_unstable_by_key(|&entity| (scene_record_id(world, entity), entity.to_bits()));
    let controls: Vec<_> = entities.into_iter().map(|entity| {
        let mut row = json!({"name": name(entity), "rect": rect(entity)});
        if world.get::<UiButton>(entity).is_some() { row["clicks"] = json!(runtime.click_count(entity)); }
        if let Some(field) = world.get::<UiInputField>(entity).filter(|field| field.content_type != InputContentType::Password) {
            row["text"] = json!(field.text);
            row["value_changes"] = json!(runtime.input_history(world, entity).value_changed);
        }
        row
    }).collect();
    let issues: Vec<_> = frame.diagnostics().iter().map(|issue| json!({"canvas": name(issue.canvas), "reason": format!("{:?}", issue.reason)})).collect();
    json!({"step": step, "size": size, "members": members, "roots": roots, "controls": controls, "focus": runtime.focused_entity().map(name), "issues": issues})
}
