use super::*;

#[test]
fn external_preview_drag_projects_parent_axes_through_fitted_camera_viewport() {
    let (source, assets, mut scene) = fixture();
    let mut prepared = prepare(&scene, &assets, &source, &mut TextureCache::default());
    let camera = prepared.camera.as_mut().unwrap();
    camera.design_resolution = [320.0, 240.0];
    camera.viewport = [0.125, 0.25, 0.75, 0.5];
    camera.half_height = 60.0;
    camera.view = Mat4::from_rotation_x(60.0_f32.to_radians());

    let child = scene
        .nodes
        .iter()
        .find(|n| n.name == "ChildSprite")
        .unwrap()
        .object_index;
    let parent = scene
        .nodes
        .iter_mut()
        .find(|n| n.name == "ParentSprite")
        .unwrap();
    parent.world = Mat4::from_translation(Vec3::splat(50.0))
        * Mat4::from_rotation_z(90.0_f32.to_radians())
        * Mat4::from_scale(Vec3::new(-2.0, 3.0, 1.0));
    // The square frame fits the 4:3 design into 640x480. The viewport is
    // 240 pixels high across 120 camera units. Local (4,3) becomes world
    // (-9,-8), then camera (-9,-4), then pixel (-18,+8).
    let local = prepared
        .local_position_delta(&scene, child, [640, 640], [-18.0, 8.0])
        .unwrap();
    assert!((local[0] - 4.0).abs() < 1e-5 && (local[1] - 3.0).abs() < 1e-5);
}

#[test]
fn external_preview_drag_translates_children_without_copying_textures_or_changing_saved_geometry() {
    let (source, assets, scene) = fixture();
    let saved = prepare(&scene, &assets, &source, &mut TextureCache::default());
    let owner = |name: &str| {
        scene
            .nodes
            .iter()
            .find(|node| node.name == name)
            .unwrap()
            .object_index
    };
    let parent = owner("ParentSprite");
    let child = owner("ChildSprite");
    let source_matrix = scene
        .node(scene.node(parent).unwrap().parent.unwrap())
        .unwrap()
        .world;
    let delta = source_matrix.transform_vector3(Vec3::new(15., -8., 0.));
    let moved = saved.moved_subtree(&scene, parent, [15., -8.]).unwrap();
    let mut seen = [false; 2];
    for ((a, b), &id) in saved
        .sprites
        .iter()
        .zip(moved.sprites.iter())
        .zip(saved.owners.iter())
    {
        if id == parent {
            seen[0] = true;
        }
        if id == child {
            seen[1] = true;
        }
        if id == parent || id == child {
            assert!(
                (b.world.w_axis.truncate() - a.world.w_axis.truncate()).abs_diff_eq(delta, 0.001)
            );
        }
        assert!(Arc::ptr_eq(&a.frame.image, &b.frame.image));
    }
    assert_eq!(seen, [true, true]);
    assert!(!Arc::ptr_eq(&saved.coverage, &moved.coverage));
}

#[test]
fn external_preview_drag_declines_degenerate_axes_framing_nodes_and_invalid_inputs() {
    let (source, assets, mut scene) = fixture();
    let prepared = prepare(&scene, &assets, &source, &mut TextureCache::default());
    let owner = |name: &str| {
        scene
            .nodes
            .iter()
            .find(|node| node.name == name)
            .unwrap()
            .object_index
    };
    let child = owner("ChildSprite");
    let parent = owner("ParentSprite");
    for index in [scene.root, owner("Canvas"), owner("Camera"), usize::MAX] {
        assert_eq!(
            prepared.local_position_delta(&scene, index, [320, 240], [1.0; 2]),
            None
        );
    }
    assert_eq!(
        prepared.local_position_delta(&scene, child, [0, 240], [1.0; 2]),
        None
    );
    assert_eq!(
        prepared.local_position_delta(&scene, child, [320, 240], [f32::NAN, 1.0]),
        None
    );
    for transform in [
        Mat4::from_scale(Vec3::new(0.0, 1.0, 1.0)),
        Mat4::from_rotation_y(90.0_f32.to_radians()),
        Mat4::from_translation(Vec3::splat(f32::INFINITY)),
    ] {
        scene
            .nodes
            .iter_mut()
            .find(|node| node.object_index == parent)
            .unwrap()
            .world = transform;
        assert_eq!(
            prepared.local_position_delta(&scene, child, [320, 240], [1.0; 2]),
            None
        );
    }
}
