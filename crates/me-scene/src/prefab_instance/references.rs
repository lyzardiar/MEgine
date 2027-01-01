//! Traverse the authored entity references shared by export and instantiation.

use crate::{AnimationTarget2D, CanvasEntityBinding, EntityRecord};
use me_physics::SerializedBodyBinding;
use me_render::SceneEntityBinding;
use me_script::model::ScriptEntityRef;
use std::collections::{HashMap, HashSet};

/// A missing reference stays missing even when the same number exists in the remap.
pub(crate) fn map_references(record: &mut EntityRecord, mut map: impl FnMut(&str, u64, bool) -> Option<(u64, bool)>) {
    let mut canvas = |key: &str, binding: &mut CanvasEntityBinding| {
        let (id, missing) = match *binding {
            CanvasEntityBinding::Entity(id) => (id, false),
            CanvasEntityBinding::Missing(id) => (id, true),
            CanvasEntityBinding::Unassigned => return,
        };
        *binding = match map(key, id, missing) {
            Some((id, false)) => CanvasEntityBinding::Entity(id),
            Some((id, true)) => CanvasEntityBinding::Missing(id),
            None => CanvasEntityBinding::Unassigned,
        };
    };
    if let Some(value) = &mut record.ui_canvas {
        canvas("ui_canvas.camera_binding", &mut value.camera_binding);
        canvas("ui_canvas.first_selected", &mut value.first_selected);
    }
    if let Some(value) = &mut record.ui_navigation {
        canvas("ui_navigation.select_on_up", &mut value.select_on_up);
        canvas("ui_navigation.select_on_down", &mut value.select_on_down);
        canvas("ui_navigation.select_on_left", &mut value.select_on_left);
        canvas("ui_navigation.select_on_right", &mut value.select_on_right);
    }
    if let Some(value) = &mut record.ui_scroll_rect {
        canvas("ui_scroll_rect.viewport", &mut value.viewport);
        canvas("ui_scroll_rect.content", &mut value.content);
    }
    if let Some(value) = &mut record.ui_virtual_list {
        canvas("ui_virtual_list.scroll_rect", &mut value.scroll_rect);
        canvas("ui_virtual_list.row_template", &mut value.row_template);
    }
    if let Some(value) = &mut record.ui_scrollbar {
        canvas("ui_scrollbar.handle_rect", &mut value.handle_rect);
        canvas("ui_scrollbar.scroll_rect", &mut value.scroll_rect);
    }
    if let Some(value) = &mut record.ui_progress_bar {
        canvas("ui_progress_bar.fill_rect", &mut value.fill_rect);
        canvas("ui_progress_bar.label_text", &mut value.label_text);
    }
    if let Some(value) = &mut record.ui_input_field {
        canvas("ui_input_field.text_entity", &mut value.text_entity);
        canvas("ui_input_field.placeholder_entity", &mut value.placeholder_entity);
    }
    if let Some(value) = &mut record.ui_slider {
        canvas("ui_slider.fill_rect", &mut value.fill_rect);
        canvas("ui_slider.handle_rect", &mut value.handle_rect);
        canvas("ui_slider.target_graphic", &mut value.target_graphic);
    }
    if let Some(value) = &mut record.ui_toggle {
        canvas("ui_toggle.group", &mut value.group);
        canvas("ui_toggle.graphic", &mut value.graphic);
        canvas("ui_toggle.target_graphic", &mut value.target_graphic);
    }
    if let Some(value) = &mut record.ui_dropdown {
        canvas("ui_dropdown.caption_text", &mut value.caption_text);
        canvas("ui_dropdown.caption_image", &mut value.caption_image);
        canvas("ui_dropdown.target_graphic", &mut value.target_graphic);
    }
    if let Some(source) = &mut record.ui_drag_source {
        canvas("ui_drag_source.preview_entity", &mut source.preview_entity);
        if let Some(target) = source.on_drag_event.target_mut() { canvas("ui_drag_source.on_drag_event", target); }
    }
    if let Some(zone) = &mut record.ui_drop_zone {
        canvas("ui_drop_zone.target_graphic", &mut zone.target_graphic);
        if let Some(target) = zone.on_drop_event.target_mut() { canvas("ui_drop_zone.on_drop_event", target); }
    }
    if let Some(trigger) = &mut record.ui_event_trigger {
        for (kind, field) in crate::CanvasTriggerKind::ALL.into_iter().zip(["pointer_enter", "pointer_exit", "pointer_click", "focus_gained", "focus_lost"]) {
            for (index, row) in trigger.bindings_mut(kind).iter_mut().enumerate() {
                canvas(&format!("ui_event_trigger.{field}.{index}.target"), &mut row.target);
            }
        }
    }
    if let Some(follow) = &mut record.camera_follow_2d {
        let target = match follow.target {
            SceneEntityBinding::Entity(id) => Some((id, false)),
            SceneEntityBinding::Missing(id) => Some((id, true)),
            SceneEntityBinding::Unassigned => None,
        };
        if let Some((id, missing)) = target {
            follow.target = match map("camera_follow_2d.target", id, missing) {
                Some((id, false)) => SceneEntityBinding::Entity(id),
                Some((id, true)) => SceneEntityBinding::Missing(id),
                None => SceneEntityBinding::Unassigned,
            };
        }
    }
    if let Some(member) = record.sprite_skin_2d.as_mut().and_then(|skin| skin.shared_member.as_mut())
        && let Some((id, false)) = map("sprite_skin_2d.binding", member.group_root_id, false)
    {
        member.group_root_id = id;
    }
    if let Some(ik) = &mut record.sprite_ik_2d {
        use me_render::SerializedIkTargetBinding::*;
        for chain in &mut ik.solvers {
            let (id, missing) = match chain.target {
                Entity(id) => (id, false),
                Missing(id) => (id, true),
                Unassigned => continue,
            };
            chain.target = match map("sprite_ik_2d.solvers", id, missing) {
                Some((id, false)) => Entity(id),
                Some((id, true)) => Missing(id),
                None => Missing(id),
            };
        }
    }
    if let Some(stack) = &mut record.camera_stack_2d {
        for row in &mut stack.overlays {
            let (id, missing) = match row.camera {
                SceneEntityBinding::Entity(id) => (id, false),
                SceneEntityBinding::Missing(id) => (id, true),
                SceneEntityBinding::Unassigned => continue,
            };
            row.camera = match map("camera_stack_2d.overlays", id, missing) {
                Some((id, false)) => SceneEntityBinding::Entity(id),
                Some((id, true)) => SceneEntityBinding::Missing(id),
                None => SceneEntityBinding::Missing(id),
            };
        }
    }
    if let Some(rig) = &mut record.virtual_camera_rig_2d {
        for binding in &mut rig.cameras {
            let (id, missing) = match *binding {
                SceneEntityBinding::Entity(id) => (id, false),
                SceneEntityBinding::Missing(id) => (id, true),
                SceneEntityBinding::Unassigned => continue,
            };
            *binding = match map("virtual_camera_rig_2d.cameras", id, missing) {
                Some((id, false)) => SceneEntityBinding::Entity(id),
                Some((id, true)) => SceneEntityBinding::Missing(id),
                None => SceneEntityBinding::Missing(id),
            };
        }
    }
    if let Some(group) = &mut record.lod_group {
        group.map_members(&mut map);
    }
    if let Some(animation) = &mut record.animation_player_2d {
        animation.bindings.retain_mut(|binding| {
            let (id, missing) = match binding.target {
                AnimationTarget2D::Entity(id) => (id, false),
                AnimationTarget2D::Missing(id) => (id, true),
            };
            let Some((id, missing)) = map(&format!("animation_player_2d.bindings.{}", binding.slot), id, missing) else { return false; };
            binding.target = if missing { AnimationTarget2D::Missing(id) } else { AnimationTarget2D::Entity(id) };
            true
        });
    }
    for slot in &mut record.scripts {
        for field in &mut slot.fields {
            let references = field.value.entity_refs_mut();
            if references.is_empty() { continue; }
            let key = format!("scripts.{}.{}", slot.slot_id, field.name);
            for reference in references {
                let (id, missing) = match *reference {
                    ScriptEntityRef::Entity(id) | ScriptEntityRef::Bound { stable_id: id, .. } => (id, false),
                    ScriptEntityRef::Missing(id) => (id, true),
                    ScriptEntityRef::Unassigned => continue,
                };
                *reference = match map(&key, id, missing) {
                    Some((id, true)) => ScriptEntityRef::Missing(id),
                    Some((id, false)) => ScriptEntityRef::Entity(id),
                    None => ScriptEntityRef::Unassigned,
                };
            }
        }
    }
    if let Some(particle) = &mut record.particle_system_2d { crate::particle_references::map_slots(particle, &mut map); }
    if let Some(member) = &mut record.composite_member_2d {
        if let SerializedBodyBinding::Entity(id) | SerializedBodyBinding::Missing(id) = member.group {
            member.group = match map(crate::format::composite_2d::GROUP_FIELD, id, matches!(member.group, SerializedBodyBinding::Missing(_))) {
                Some((id, false)) => SerializedBodyBinding::Entity(id),
                Some((id, true)) => SerializedBodyBinding::Missing(id),
                None => SerializedBodyBinding::Missing(id),
            };
        }
    }
    let mut body = |key, binding: &mut SerializedBodyBinding| {
        let (id, missing) = match *binding {
            SerializedBodyBinding::Entity(id) => (id, false),
            SerializedBodyBinding::Missing(id) => (id, true),
            SerializedBodyBinding::Unassigned => return,
        };
        *binding = match map(key, id, missing) {
            Some((id, false)) => SerializedBodyBinding::Entity(id),
            Some((id, true)) => SerializedBodyBinding::Missing(id),
            None => SerializedBodyBinding::Unassigned,
        };
    };
    if let Some(value) = &mut record.fixed_joint_2d { body("fixed_joint_2d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.hinge_joint_2d { body("hinge_joint_2d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.distance_joint_2d { body("distance_joint_2d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.spring_joint_2d { body("spring_joint_2d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.prismatic_joint_2d { body("prismatic_joint_2d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.fixed_joint_3d { body("fixed_joint_3d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.hinge_joint_3d { body("hinge_joint_3d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.distance_joint_3d { body("distance_joint_3d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.spring_joint_3d { body("spring_joint_3d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.prismatic_joint_3d { body("prismatic_joint_3d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.configurable_joint_3d { body("configurable_joint_3d.connected_body", &mut value.connected_body); }
    if let Some(value) = &mut record.relative_joint_2d {
        use crate::format::SerializedRelativeBodyBinding2D::*;
        let (id, missing) = match value.connected_body {
            Entity(id) => (id, false),
            Missing(id) => (id, true),
            World => return,
        };
        value.connected_body = match map(crate::format::relative_joint_2d::BINDING_FIELD, id, missing) {
            Some((id, false)) => Entity(id),
            Some((id, true)) => Missing(id),
            None => Missing(id),
        };
    }
}

pub(crate) fn reserve_missing_record_ids(records: Vec<EntityRecord>, occupied: &mut HashSet<u64>) {
    for mut record in records {
        map_references(&mut record, |_, id, missing| {
            if missing { occupied.insert(id); }
            Some((id, missing))
        });
    }
}

/// Project all live template-local references onto one instance.
pub fn remap_prefab_record_references(record: &mut EntityRecord, ids: &HashMap<u64, u64>) {
    record.parent_id = record.parent_id.and_then(|id| ids.get(&id).copied());
    map_references(record, |key, id, missing| Some(match ids.get(&id) {
        Some(&mapped) if !missing || crate::particle_references::is_slot(key) => (mapped, missing),
        _ => (id, true),
    }));
}
