//! Screen-door cross-fade planning for adjacent LOD levels.

use super::{ExtractedMeshDraw, GroupCandidate, LodSelection, LodSelectionStatus};
#[cfg(all(feature = "anim", feature = "assets"))]
use crate::skinning_3d::SkinPaletteStatus;
use me_ecs::Entity;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LodFadeMode {
    #[default]
    None,
    CrossFade,
}

pub(super) struct SelectedMember {
    pub selection_index: usize,
    pub member_stable_id: u64,
    pub effective_level: usize,
    pub visible: bool,
    pub fade_factor: f32,
}

/// Returns outgoing retention in `(1e-4, 1.0 - 1e-4)` when `level` is inside its cross-fade band.
pub(super) fn cross_fade_keep(group: &GroupCandidate, selection: &LodSelection, level: usize) -> Option<f32> {
    if group.fade_mode != LodFadeMode::CrossFade
        || selection.preview.is_some()
        || !selection.issues.is_empty()
        || selection.status != LodSelectionStatus::Selected
    {
        return None;
    }
    let coverage = selection.coverage?;
    let t_i = f64::from(group.levels[level].threshold);
    let upper_i = if level == 0 { 1.0 } else { f64::from(group.levels[level - 1].threshold) };
    let w = f64::from(group.levels[level].fade_transition_width.clamp(0.0, 1.0));
    let band = (upper_i - t_i) * w;
    if !(w.is_finite() && w > 0.0 && band > 1e-6 && coverage >= t_i && coverage < t_i + band) {
        return None;
    }
    let keep = ((coverage - t_i) / band).clamp(0.0, 1.0) as f32;
    (keep > 1e-4 && keep < 1.0 - 1e-4).then_some(keep)
}

fn member_visible(entity: Entity, sphere_visible: bool, candidates: &HashMap<Entity, &ExtractedMeshDraw>) -> bool {
    #[cfg(all(feature = "anim", feature = "assets"))]
    {
        sphere_visible || candidates.get(&entity).is_some_and(|draw| draw.skin.is_some_and(|skin| skin.status() == SkinPaletteStatus::Skinned))
    }
    #[cfg(not(all(feature = "anim", feature = "assets")))]
    {
        let _ = (entity, candidates);
        sphere_visible
    }
}

pub(super) fn collect_group_draws(
    group: &GroupCandidate,
    selection_index: usize,
    selection: &mut LodSelection,
    candidates: &HashMap<Entity, &ExtractedMeshDraw>,
    selected: &mut HashMap<Entity, SelectedMember>,
) {
    let Some(level) = selection.effective_level else { return; };
    let sphere_visible = selection.color_visible.unwrap_or(true);
    let fade_keep = cross_fade_keep(group, selection, level);
    let next = level + 1;
    let fade_to_culled = next >= group.levels.len();
    let fade_to_next = !fade_to_culled && selection.levels[next].is_usable();
    let active_keep = fade_keep.filter(|_| fade_to_culled || fade_to_next);
    let outgoing_fade = active_keep.unwrap_or(0.0);
    for member in &group.levels[level].members {
        let entity = member.state.expect("usable level owns every member");
        let visible = member_visible(entity, sphere_visible, candidates);
        if !sphere_visible && visible { selection.color_visible = Some(true); }
        selected.insert(entity, SelectedMember {
            selection_index,
            member_stable_id: member.stable_id,
            effective_level: level,
            visible,
            fade_factor: outgoing_fade,
        });
    }
    let Some(keep) = active_keep else { return; };
    if !fade_to_next { return; }
    for member in &group.levels[next].members {
        if let Ok(entity) = member.state {
            if let Some(existing) = selected.get_mut(&entity) {
                existing.fade_factor = 0.0;
                continue;
            }
            let visible = member_visible(entity, sphere_visible, candidates);
            if !sphere_visible && visible { selection.color_visible = Some(true); }
            selected.insert(entity, SelectedMember {
                selection_index,
                member_stable_id: member.stable_id,
                effective_level: next,
                visible,
                fade_factor: -keep,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::{CameraProjection, ExtractedCamera, MeshRenderer};
    use crate::lod_group::{LodGroup, LodLevel, LodMemberRef, LodMeshIdentity, LodPlanResources, LodQueries, LodScenePreviewOverride, LodViewPlan, plan_view};
    use crate::ExtractedScene;
    use me_base::{Mat4, Vec3};
    use me_ecs::{ParentEntity, SceneHierarchy, SceneRecordId, World, WorldTransform, bevy_ecs::system::RunSystemOnce};
    use std::sync::Arc;

    fn extract(queries: LodQueries, hierarchy: SceneHierarchy) -> crate::lod_group::ExtractedLodGroups {
        queries.extract(&hierarchy, None)
    }

    fn ortho_camera(half_height: f32) -> ExtractedCamera {
        ExtractedCamera {
            view: Mat4::IDENTITY,
            proj: glam::camera::rh::proj::directx::orthographic(-half_height, half_height, -half_height, half_height, 1.0, 20.0),
            position: Vec3::ZERO,
            projection: CameraProjection::Orthographic,
            ..Default::default()
        }
    }

    /// Build a 2-level scene (`t0 = 0.5, t1 = 0.25`) with diameter `2.0`, so `coverage = 1.0 / half_height`.
    fn scene_with_fade(fade_mode: LodFadeMode, widths: [f32; 2], shared_member: bool) -> (ExtractedScene, Entity, [Entity; 2]) {
        let mut world = World::new();
        let group = world.spawn((SceneRecordId(100), WorldTransform { matrix: Mat4::from_translation(Vec3::new(0.0, 0.0, -5.0)).to_cols_array() })).id();
        let draw = ExtractedScene::material_preview(None, 1.0).draws[0].clone();
        let e0 = world.spawn((SceneRecordId(1), MeshRenderer { mesh_id: 1, ..Default::default() }, WorldTransform::IDENTITY, ParentEntity(group))).id();
        let e1 = if shared_member { e0 } else {
            world.spawn((SceneRecordId(2), MeshRenderer { mesh_id: 2, ..Default::default() }, WorldTransform::IDENTITY, ParentEntity(group))).id()
        };
        let levels = vec![
            LodLevel { min_screen_height: 0.5, fade_transition_width: widths[0], members: vec![LodMemberRef::Resolved { entity: e0, stable_id: 1 }] },
            LodLevel { min_screen_height: 0.25, fade_transition_width: widths[1], members: vec![LodMemberRef::Resolved { entity: e1, stable_id: if shared_member { 1 } else { 2 } }] },
        ];
        world.entity_mut(group).insert(LodGroup { local_center: [0.0; 3], local_diameter: 2.0, fade_mode, levels });
        let lod_groups = world.run_system_once(extract).unwrap();
        let mut draws = vec![ExtractedMeshDraw { entity: e0, mesh_id: 1, ..draw.clone() }];
        if !shared_member { draws.push(ExtractedMeshDraw { entity: e1, mesh_id: 2, ..draw }); }
        let scene = ExtractedScene { camera: ortho_camera(2.0), lod_groups, draws, ..Default::default() };
        (scene, group, [e0, e1])
    }

    fn plan_at(scene: &mut ExtractedScene, coverage: f64, preview: Option<LodScenePreviewOverride>) -> LodViewPlan {
        scene.camera = ortho_camera((1.0 / coverage) as f32);
        plan_view(scene, [400, 400], 4096, LodPlanResources { generation: Arc::new(()), mesh_slots: 4 }, preview, |_| None, |id| LodMeshIdentity(u64::from(id)))
    }

    #[test]
    fn none_mode_and_zero_or_nan_width_perform_hard_cut() {
        let (mut none_scene, _, [e0, _]) = scene_with_fade(LodFadeMode::None, [0.5, 0.5], false);
        let plan = plan_at(&mut none_scene, 0.6, None);
        assert_eq!(plan.draws().len(), 1);
        assert_eq!(plan.draw_source(e0).unwrap().0.fade_factor, 0.0);

        for width in [0.0, f32::NAN] {
            let (mut scene, _, [e0, _]) = scene_with_fade(LodFadeMode::CrossFade, [width, width], false);
            let plan = plan_at(&mut scene, 0.55, None);
            assert_eq!(plan.draws().len(), 1);
            assert_eq!(plan.draw_source(e0).unwrap().0.fade_factor, 0.0);
        }
    }

    #[test]
    fn cross_fade_emits_complementary_pair_inside_band_and_solid_outside() {
        // Level 0: t0 = 0.5, upper0 = 1.0, w = 0.5 => band = 0.25, active on [0.5, 0.75).
        let (mut scene, _, [e0, e1]) = scene_with_fade(LodFadeMode::CrossFade, [0.5, 0.4], false);

        // Inside band at coverage = 0.625 => keep = 0.5.
        let plan = plan_at(&mut scene, 0.625, None);
        assert_eq!(plan.draws().len(), 2);
        let out = plan.draw_source(e0).unwrap().0;
        let inc = plan.draw_source(e1).unwrap().0;
        assert_eq!(out.effective_level, 0);
        assert_eq!(inc.effective_level, 1);
        assert!((out.fade_factor - 0.5).abs() < 1e-4);
        assert!((inc.fade_factor + 0.5).abs() < 1e-4);
        assert_eq!(out.fade_factor, -inc.fade_factor);

        // Above band (coverage = 0.8 >= 0.75) => solid level 0 only.
        let above = plan_at(&mut scene, 0.8, None);
        assert_eq!(above.draws().len(), 1);
        assert_eq!(above.draw_source(e0).unwrap().0.fade_factor, 0.0);

        // Below t0, above level 1 band (t1 = 0.25, upper1 = 0.5, w = 0.4 => band = 0.1, [0.25, 0.35)).
        let solid_l1 = plan_at(&mut scene, 0.4, None);
        assert_eq!(solid_l1.draws().len(), 1);
        assert_eq!(solid_l1.draw_source(e1).unwrap().0.fade_factor, 0.0);

        // Near band edge (keep <= 1e-4) does not split into a pair.
        let edge = plan_at(&mut scene, 0.5 + 1e-6, None);
        assert_eq!(edge.draws().len(), 1);
        assert_eq!(edge.draw_source(e0).unwrap().0.fade_factor, 0.0);
    }

    #[test]
    fn last_level_fades_out_toward_culled() {
        // Level 1: t1 = 0.25, upper1 = 0.5, w = 0.4 => band = 0.1, active on [0.25, 0.35).
        let (mut scene, _, [_, e1]) = scene_with_fade(LodFadeMode::CrossFade, [0.0, 0.4], false);
        let plan = plan_at(&mut scene, 0.3, None);
        assert_eq!(plan.draws().len(), 1);
        let out = plan.draw_source(e1).unwrap().0;
        assert_eq!(out.effective_level, 1);
        assert!((out.fade_factor - 0.5).abs() < 1e-4);

        let culled = plan_at(&mut scene, 0.2, None);
        assert!(culled.draws().is_empty());
    }

    #[test]
    fn scene_preview_override_disables_cross_fade() {
        let (mut scene, group, [e0, _]) = scene_with_fade(LodFadeMode::CrossFade, [0.5, 0.5], false);
        let preview = Some(LodScenePreviewOverride::Level { group, level: 0 });
        let plan = plan_at(&mut scene, 0.625, preview);
        assert_eq!(plan.draws().len(), 1);
        assert_eq!(plan.draw_source(e0).unwrap().0.fade_factor, 0.0);
    }

    #[test]
    fn unusable_next_level_keeps_outgoing_solid_without_dissolve() {
        let (mut scene, _, [e0, _]) = scene_with_fade(LodFadeMode::CrossFade, [0.5, 0.0], false);
        scene.lod_groups.groups[0].levels[1].members.clear();
        let plan = plan_at(&mut scene, 0.625, None);
        assert_eq!(plan.draws().len(), 1);
        assert_eq!(plan.draw_source(e0).unwrap().0.fade_factor, 0.0);
    }

    #[test]
    fn shared_entity_across_adjacent_levels_is_emitted_once_solid() {
        // Extracted scene reports level 1 member as Duplicate; cross-fade must deduplicate to solid 0.0.
        let (mut scene, _, [e0, _]) = scene_with_fade(LodFadeMode::CrossFade, [0.5, 0.0], true);
        let plan = plan_at(&mut scene, 0.625, None);
        assert_eq!(plan.draws().len(), 1);
        assert_eq!(plan.draw_source(e0).unwrap().0.fade_factor, 0.0);

        // Also verify direct GroupCandidate overlap where both levels contain Ok(entity).
        let mut group = scene.lod_groups.groups[0].clone();
        group.levels[1].members[0].state = Ok(e0);
        let mut selection = LodSelection {
            group: group.entity, group_stable_id: group.stable_id, world_sphere: group.sphere, coverage: Some(0.625),
            pixel_height: Some(250.0), requested_level: Some(0), effective_level: Some(0), color_visible: Some(true),
            preview: None, status: LodSelectionStatus::Selected, issues: Vec::new(),
            levels: plan.selections()[0].levels.iter().map(|lvl| crate::lod_group::LodLevelAvailability {
                min_screen_height: lvl.min_screen_height, empty: lvl.empty, member_issues: Vec::new(),
            }).collect(),
        };
        let mut selected = HashMap::new();
        collect_group_draws(&group, 0, &mut selection, &HashMap::new(), &mut selected);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[&e0].fade_factor, 0.0);
    }
}
