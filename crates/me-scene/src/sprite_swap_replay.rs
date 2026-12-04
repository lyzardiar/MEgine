//! Shared fixture schedule and evidence for the two native Sprite swap replay routes.

use crate::{animation_2d::AnimationRuntime2D, sprite_parts_2d::{SpritePartRuntime2D, SpritePartSlot2D}};
use me_ecs::{Entity, World};
use me_render::{ExtractedScene, SceneRenderer};
use serde_json::{Value, json};
use std::{fs::{self, File}, io::{self, Write}, path::Path};

pub const FLAG: &str = "--verify-sprite-skinning-2d-swap";
pub const SIZE: [u32; 2] = [320, 180];
pub const FRAMES: [u32; 6] = [0, 14, 15, 16, 17, 30];
pub const ROOT: u64 = 2;
pub const SLEEVE: u32 = 20;
pub const SLOT: SpritePartSlot2D = SpritePartSlot2D { group_root_id: ROOT, category_id: SLEEVE };

pub fn request(world: &mut World, category: u32, part: u32) -> Result<(), String> {
    SpritePartRuntime2D::enqueue(world, ROOT, category, part).then_some(()).ok_or_else(|| format!("cannot queue part {part} for category {category} outside Play"))
}

pub fn interleave(world: &mut World) -> Result<(), String> {
    for (category, part) in [(SLEEVE, 201), (SLEEVE, 101), (SLEEVE, 202), (SLEEVE, 202), (99, 202)] {
        request(world, category, part)?;
    }
    Ok(())
}

pub fn queue_case(world: &mut World, frame: u32) -> Result<(), String> {
    let parts: &[u32] = match frame {
        31 => &[202, 101, 201, 101],
        32 => &[201, 201],
        33 => &[202],
        _ => return Err(format!("unknown queue case F{frame}")),
    };
    for &part in parts { request(world, SLEEVE, part)?; }
    Ok(())
}

pub fn root(world: &mut World) -> Result<Entity, String> {
    world.query::<(Entity, &me_ecs::SceneRecordId)>().iter(world).map(|(entity, _)| entity)
        .find(|&entity| crate::scene_record_id(world, entity) == Some(ROOT)).ok_or_else(|| "Swap Root stable ID 2 is missing".into())
}

pub fn step(world: &World, root: Entity, scene: &ExtractedScene, renderer: &SceneRenderer) -> Result<Value, String> {
    let animation = world.get_resource::<AnimationRuntime2D>().ok_or("animation session missing")?;
    let runtime = world.get_resource::<SpritePartRuntime2D>().ok_or("shared part runtime missing")?;
    let mut members = Vec::new();
    for category_id in [10, SLEEVE] {
        let slot = SpritePartSlot2D { group_root_id: ROOT, category_id };
        let status = runtime.status(slot).ok_or_else(|| format!("category {category_id}: no status"))?;
        let part = runtime.frame(slot).ok_or_else(|| format!("category {category_id}: no active render part"))?;
        let draw = scene.sprites.iter().find(|draw| draw.entity == part.member).ok_or_else(|| format!("member {}: no extracted sprite", part.member_id))?;
        if (draw.sprite_guid, draw.sprite_slice_id) != (part.sprite.guid, part.sprite.slice_id) {
            return Err(format!("member {}: runtime and extracted slice differ", part.member_id));
        }
        let geometry = renderer.evaluate_sprite_skin(scene, part.member).ok_or_else(|| format!("member {}: no evaluated skin", part.member_id))?;
        let vertices = geometry.vertices.iter().map(|v| v.world_position.to_array()).collect::<Vec<_>>();
        let sleeve_tip = if category_id == SLEEVE {
            let [_, top, bottom, _] = vertices.as_slice() else { return Err("expected four Sleeve vertices".into()); };
            Some([(top[0] + bottom[0]) * 0.5, (top[1] + bottom[1]) * 0.5])
        } else { None };
        members.push(json!({"category_id": category_id, "member_id": part.member_id, "author_part_id": status.author_part_id,
            "part_id": part.part_id, "pending_part_id": status.pending_part_id, "source_guid": draw.sprite_guid.map(|id| id.to_string()),
            "source_slice_id": draw.sprite_slice_id, "vertices": vertices, "sleeve_tip": sleeve_tip}));
    }
    Ok(json!({"step": animation.steps(), "tick": animation.frame(root).and_then(|frame| frame.tick),
        "group_root_id": ROOT, "matrix_evaluations": runtime.matrix_evaluations(ROOT), "members": members, "rejections": runtime.rejections()}))
}

pub fn output(path: &Path) -> io::Result<File> {
    fs::create_dir_all(path)?;
    File::options().write(true).create_new(true).open(path.join("steps.jsonl"))
}

pub fn record(log: &mut File, kind: &str, view: Value) -> io::Result<()> {
    serde_json::to_writer(&mut *log, &json!({"kind": kind, "data": view}))?;
    writeln!(log)
}
