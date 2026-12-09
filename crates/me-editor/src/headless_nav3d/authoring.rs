use super::{Editor, Result, SCENE, replay::bake_banner, require};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_physics::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D};
use me_render::{MeshRenderer, ShadowCastingMode, gizmo::PickMeshData};
use me_scene::{NavAgent3D, NavMeshAssetStatus3D as Asset, NavMeshSurface3D, SceneStatic, transaction::TransactionLog};
use me_ui::{UiTree, WidgetKind};
use std::fs;

pub(super) fn labels(tree: &UiTree, id: &str) -> String {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id || node.name.strip_prefix(id).is_some_and(|suffix| suffix.starts_with("::line_")) => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

pub(super) fn panel(editor: &Editor) -> UiTree {
    let mut tree = UiTree::new();
    crate::nav_panel::build(&mut tree, &editor.app, &editor.state, 440.0, 640.0);
    tree
}

fn depth(editor: &Editor) -> usize { editor.app.world.resource::<TransactionLog>().undo_len() }

pub(super) fn safe_voxels(editor: &mut Editor, surface: Entity) -> Result {
    let tree = panel(editor);
    require(tree.iter().any(|(_, node)| node.name == "NavApplySafeCellBtn" && matches!(node.kind, WidgetKind::Button { .. }) && !node.style.hit_test_transparent)
        && labels(&tree, "NavVoxelLimitBanner").contains("VoxelGridAxisExceeded"), "oversize grid did not expose the safe voxel button and diagnostic")?;
    let settings = |editor: &Editor| editor.app.world.get::<NavMeshSurface3D>(surface).unwrap().settings;
    let before = settings(editor);
    let transactions = depth(editor);
    editor.command("NavApplySafeCellBtn")?;
    let safe = settings(editor);
    let panel = panel(editor);
    require(safe.cell_size > before.cell_size && safe.world_bounds_override == before.world_bounds_override
        && depth(editor) == transactions + 1
        && crate::nav_actions::estimate(&editor.app, &editor.state, surface).is_some_and(|grid| !grid.exceeds_limit())
        && labels(&panel, "NavVoxelLimitBanner").is_empty() && editor.state.nav.error.is_none()
        && labels(&panel, "NavVoxelEstimate::lbl").contains("voxels")
        && labels(&panel, "NavCorridorHint::lbl").contains("guaranteed"), "safe voxel action did not resolve the axis limit and update grid feedback in one transaction")?;
    editor.state.undo(&mut editor.app);
    require(settings(editor) == before && depth(editor) == transactions, "Undo safe voxel did not restore the original settings")?;
    editor.state.redo(&mut editor.app);
    require(settings(editor) == safe && depth(editor) == transactions + 1, "Redo safe voxel did not restore the corrected settings")?;
    editor.state.undo(&mut editor.app);
    println!("NVU-03 · safe voxel {:.4} → {:.4} m · axis diagnostic cleared · Undo/Redo", before.cell_size, safe.cell_size);
    Ok(())
}

pub(super) fn verify(editor: &mut Editor) -> Result {
    editor.command("Win_Navigation")?;
    let marker = editor.entity(24)?;
    editor.state.selected = Some(marker);
    let crate::menu_engine::MenuEntry::Submenu { children, .. } = crate::nav_actions::component_menu(&editor.app, &editor.state, Some(marker)) else {
        return Err("Navigation Add Component AI submenu missing".into());
    };
    for id in ["NavAddSurfaceBtn", "NavAddAgentBtn"] {
        require(children.iter().any(|item| matches!(item, crate::menu_engine::MenuEntry::Item { id: name, enabled: true, .. } if name == id)), format!("{id} is not enabled in the AI menu"))?;
        let attached = |editor: &Editor| (
            editor.app.world.get::<NavMeshSurface3D>(marker).cloned(),
            editor.app.world.get::<NavAgent3D>(marker).copied(),
        );
        let expected = if id == "NavAddSurfaceBtn" { (Some(NavMeshSurface3D::default()), None) } else { (None, Some(NavAgent3D::default())) };
        let before = depth(editor);
        require(attached(editor) == (None, None), format!("{id} target already has a navigation component"))?;
        editor.command(id)?;
        require(attached(editor) == expected && depth(editor) == before + 1, format!("{id} did not attach its default component in one transaction"))?;
        editor.state.undo(&mut editor.app);
        require(attached(editor) == (None, None) && depth(editor) == before, format!("{id} Undo failed"))?;
        editor.state.redo(&mut editor.app);
        require(attached(editor) == expected && depth(editor) == before + 1, format!("{id} Redo failed"))?;
        editor.state.undo(&mut editor.app);
        println!("NVU-02 · {id} · attach/defaults/Undo/Redo");
    }
    editor.state.selected = None;
    let path = editor.state.project_root.join(SCENE);
    let original = fs::read(&path)?;
    let saved = (|| -> Result {
        editor.state.scene_dirty = true;
        editor.command("SaveSceneBtn")?;
        require(!editor.state.scene_dirty && editor.registry().status == Asset::Ready, "saving the fixture lost Ready status or did not persist")?;
        editor.state.open_scene_document(&path, &mut editor.app)?;
        editor.refresh();
        require(editor.registry().status == Asset::Ready, "reopening a saved fixture changed Ready status")?;
        bake_banner(editor, "Ready")
    })();
    fs::write(&path, original)?;
    saved?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    editor.state.cam_target += Vec3::new(5., 2., -3.);
    editor.state.cam_yaw += 0.4;
    editor.refresh();
    require(editor.registry().status == Asset::Ready, "moving the Scene camera changed Ready status")?;
    bake_banner(editor, "Ready")?;
    println!("NVU-09 · Save/Reopen and Scene camera move kept Ready");
    object_sources(editor)
}

fn object_sources(editor: &mut Editor) -> Result {
    editor.command("Win_Navigation")?;
    editor.command("NavTab_Object")?;
    let inactive = editor.app.world.spawn((SceneActive(false), LocalTransform::default())).id();
    let plane = MeshRenderer { mesh_id: 2, ..Default::default() };
    let cube = MeshRenderer::default();
    let shadows = MeshRenderer { cast_shadows: ShadowCastingMode::ShadowsOnly, ..cube };
    let imported = MeshRenderer { mesh_id: 6, ..cube };
    let collider = Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::splat(0.5) }, ..Default::default() };
    let mut mesh = me_render::primitives::create_plane_mesh(1.0);
    mesh.indices.extend_from_slice(&[0, 1, 2]);
    let cooked = PickMeshData::from_cooked(&mesh);
    let cases = [
        ("NavObjMesh", "MeshRenderer · included", 200, 0),
        ("NavObjMesh", "MeshRenderer · included", 200, 0),
        ("NavObjHierarchy", "Entity is inactive", 0, 0),
        ("NavObjStatic", "Excluded · Not Static", 0, 0),
        ("NavObjBody", "Non-fixed RigidBody3D", 0, 0),
        ("NavObjBody", "Non-fixed RigidBody3D", 0, 0),
        ("NavObjMesh", "(ShadowsOnly)", 0, 0),
        ("NavObjMesh", "(ShadowsOnly)", 0, 12),
        ("NavObjCollider", "Collider3D · included", 0, 12),
        ("NavObjCollider", "(sensor)", 0, 0),
        ("NavObjMesh", "MeshRenderer · disabled", 0, 0),
        ("NavObjMesh", "MeshRenderer · included", 200, 0),
        ("NavObjMesh", "MeshRenderer · included", 200, 0),
        ("NavObjTransform", "non-finite world transform", 0, 0),
    ];
    for (case, (id, expected, mesh_count, proxies)) in (1..=14).zip(cases) {
        let mut owner = editor.app.world.spawn((SceneStatic(case != 4), LocalTransform::default(), WorldTransform::IDENTITY));
        match case {
            1 => { owner.insert(plane); }
            2 => { owner.insert((RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }, imported)); }
            3 => { owner.insert((ParentEntity(inactive), cube, collider)); }
            4 => { owner.insert((cube, collider)); }
            5 => { owner.insert((RigidBody3D::default(), cube, collider)); }
            6 => { owner.insert((RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() }, cube, collider)); }
            7 => { owner.insert(shadows); }
            8 => { owner.insert((shadows, collider)); }
            9 => { owner.insert(collider); }
            10 => { owner.insert(Collider3D { is_sensor: true, ..collider }); }
            11 => { owner.insert(MeshRenderer { enabled: false, ..cube }); }
            12 => { owner.insert((plane, LocalTransform { scale: [-1., 1., 1.], ..Default::default() })); }
            13 => { owner.insert(imported); }
            14 => { owner.insert((cube, collider, LocalTransform { translation: [f32::NAN, 0., 0.], ..Default::default() })); }
            _ => unreachable!(),
        }
        let entity = owner.id();
        editor.app.tick_edit_only();
        editor.state.selected = Some(entity);
        crate::nav_panel::refresh_object_geometry(&mut editor.app, &mut editor.state, |mesh_id| (mesh_id == 6).then_some(&cooked));
        let tree = panel(editor);
        let feedback = labels(&tree, id);
        let counts = labels(&tree, "NavObjSourceCount");
        require(feedback.contains(expected) && counts == format!("{mesh_count} mesh triangles · {proxies} collider proxy triangles"),
            format!("NVU-04 F-{case:02}: {feedback} / {counts}"))?;
        if case == 8 { require(labels(&tree, "NavObjCollider").contains("included"), "F-08 did not show the included collider")?; }
        println!("NVU-04 F-{case:02} · {feedback} · {counts}");
        editor.app.world.despawn(entity);
    }
    editor.app.world.despawn(inactive);
    editor.state.selected = None;
    editor.state.nav.object_geometry = None;
    editor.refresh();
    Ok(())
}
