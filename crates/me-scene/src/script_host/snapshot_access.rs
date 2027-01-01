//! Scene-backed adapter reads that require a specific ECS component.
//! Solver mass properties use a separate capture-wide hint.
use bevy_ecs::{
    archetype::Archetype,
    prelude::{Component, World},
};
use me_script::ScriptSnapshotAccess;

fn has<T: Component>(world: &World, archetype: &Archetype) -> bool {
    world
        .component_id::<T>()
        .is_some_and(|id| archetype.contains(id))
}

pub(super) fn fields(world: &World, arch: &Archetype) -> ScriptSnapshotAccess {
    ScriptSnapshotAccess {
        rect: has::<crate::RectTransform>(world, arch),
        canvas: has::<crate::UiCanvas>(world, arch),
        image: has::<crate::UiImage>(world, arch),
        button: has::<crate::UiButton>(world, arch),
        mesh_renderer: has::<me_render::MeshRenderer>(world, arch),
        text: has::<crate::UiText>(world, arch),
        sprite: has::<me_render::SpriteRenderer>(world, arch),
        drag_source: has::<crate::UiDragSource>(world, arch),
        drop_zone: has::<crate::UiDropZone>(world, arch),
        sorting_group: has::<me_render::SortingGroup>(world, arch),
        canvas_group: has::<crate::CanvasGroup>(world, arch),
        animation: has::<crate::AnimationPlayer2D>(world, arch),
        navigation: has::<crate::NavAgent3D>(world, arch),
        slider: has::<crate::UiSlider>(world, arch),
        toggle: has::<crate::UiToggle>(world, arch),
        dropdown: has::<crate::UiDropdown>(world, arch),
        input_field: has::<crate::UiInputField>(world, arch),
        progress_bar: has::<crate::UiProgressBar>(world, arch),
        body_motion: has::<me_physics::RigidBody2D>(world, arch),
        one_way: has::<me_physics::Collider2D>(world, arch)
            || has::<me_physics::TilemapCollider2D>(world, arch),
        collision_mask: has::<me_physics::Collider3D>(world, arch),
        fixed_joint: has::<me_physics::FixedJoint2D>(world, arch),
        hinge_joint: has::<me_physics::HingeJoint2D>(world, arch),
        distance_joint_2d: has::<me_physics::DistanceJoint2D>(world, arch),
        spring_joint_2d: has::<me_physics::SpringJoint2D>(world, arch),
        prismatic_joint_2d: has::<me_physics::PrismaticJoint2D>(world, arch),
        fixed_joint_3d: has::<me_physics::FixedJoint3D>(world, arch),
        hinge_joint_3d: has::<me_physics::HingeJoint3D>(world, arch),
        distance_joint_3d: has::<me_physics::DistanceJoint3D>(world, arch),
        spring_joint_3d: has::<me_physics::SpringJoint3D>(world, arch),
        prismatic_joint_3d: has::<me_physics::PrismaticJoint3D>(world, arch),
        configurable_joint_3d: has::<me_physics::ConfigurableJoint3D>(world, arch),
        animator_state_3d: has::<me_anim::AnimatorController>(world, arch),
    }
}
