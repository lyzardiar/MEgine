use super::*;
use crate::inspector_2d::canvas_renderer::{CULL_ROW, FOLD, MASK_ROW};
use crate::inspector_2d_actions::handle_command;
use me_ecs::{ParentEntity, SceneRecordId};
use me_scene::{
    CanvasRendererSettings, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, RectTransform, UiImage,
    UiRawImage, UiText,
};

const RECORD: u64 = 41_325;

fn id(row: &str, owner: Entity) -> String {
    format!("{row}_{}", owner.to_bits())
}

fn values(p: &Probe, entity: Entity) -> Option<(bool, bool)> {
    p.app
        .world
        .get::<CanvasRendererSettings>(entity)
        .map(|v| (v.cull_transparent_mesh, v.maskable))
}

fn fixture(width: f32) -> Probe {
    let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
    p.entity = p
        .app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            SceneRecordId(RECORD),
            RectTransform::default(),
            UiImage::default(),
        ))
        .id();
    p.state.select_entity(Some(p.entity), &p.app);
    p
}

#[test]
fn canvas_renderer_shared_graphic_fold_click_history_and_scene_roundtrip() {
    let mut p = fixture(200.0);
    let owner = p.entity;
    let cull = id(CULL_ROW, owner);
    let mask = id(MASK_ROW, owner);
    let initial = p.history();
    for graphic in ["Fold_UiImage", "Fold_UiText", "Fold_UiRawImage"] {
        let tree = p.tree();
        assert_eq!(tree.iter().filter(|(_, n)| n.name == FOLD).count(), 1);
        assert!(bottom(rect(&tree, "Fold_RectBody")) <= rect(&tree, FOLD).y + 0.5);
        assert!(bottom(rect(&tree, "Fold_CanvasRendererBody")) <= rect(&tree, graphic).y + 0.5);
        near(rect(&tree, &cull).x, rect(&tree, &mask).x);
        for button in [&cull, &mask] {
            assert!(rect(&tree, button).width >= 19.0);
            assert!(crate::workspace::find_rect(&tree, &format!("{button}::ck")).is_some());
        }
        match graphic {
            "Fold_UiImage" => {
                p.app.world.entity_mut(owner).insert(UiText::default());
            }
            "Fold_UiText" => {
                p.app
                    .world
                    .entity_mut(owner)
                    .remove::<(UiText, UiImage)>()
                    .insert(UiRawImage::default());
            }
            _ => {}
        }
    }
    p.click(FOLD);
    assert!(crate::workspace::find_rect(&p.tree(), &mask).is_none());
    assert!(handle_command(&mask, &mut p.state, &mut p.app));
    p.click(FOLD);
    assert_eq!(values(&p, owner), None);
    assert_eq!(p.history(), initial);
    assert!(!p.state.scene_dirty);

    p.click(&cull);
    assert_eq!(values(&p, owner), Some((false, true)));
    p.click(&mask);
    assert_eq!(values(&p, owner), Some((false, false)));
    assert_eq!(p.history().0, initial.0 + 2);
    assert!(p.state.scene_dirty);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(values(&p, owner), Some((false, true)));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(values(&p, owner), None);
    p.state.redo(&mut p.app).unwrap();
    p.state.redo(&mut p.app).unwrap();
    assert_eq!(values(&p, owner), Some((false, false)));

    let base = p
        .state
        .project_root
        .join("tmp/docs-artifacts/editor-wave2/finrenderer/checks");
    std::fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let path = stage.path().join("renderer.mscene.ron");
    let mut scene = me_scene::capture_scene_document(&mut p.app.world, "Renderer");
    scene.entities.retain(|record| record.stable_id == RECORD);
    me_scene::save_scene_ron(&path, &scene).unwrap();
    let loaded = me_scene::load_scene_ron(&path).unwrap();
    let restored = me_scene::restore_scene_snapshot(&mut p.app.world, &loaded)[&RECORD];
    assert_eq!(values(&p, restored), Some((false, false)));
    p.state.select_entity(Some(restored), &p.app);
    let tree = p.tree();
    for row in [CULL_ROW, MASK_ROW] {
        let button = id(row, restored);
        assert!(crate::workspace::find_rect(&tree, &button).is_some());
        assert!(crate::workspace::find_rect(&tree, &format!("{button}::ck")).is_none());
    }
}

#[test]
fn canvas_renderer_rejects_stale_or_locked_clicks_and_respects_inspector_pin() {
    let mut p = fixture(368.0);
    let owner = p.entity;
    let other = p
        .app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            RectTransform::default(),
            UiText::default(),
        ))
        .id();
    p.app.world.entity_mut(owner).insert(ParentEntity(other));
    let mask = id(MASK_ROW, owner);
    let before = p.history();
    let original = p.tree();
    let point = center(rect(&original, &mask));
    p.state.select_entity(Some(other), &p.app);
    p.click_point(&original, point, &mask);
    assert_eq!(values(&p, other), None);
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(owner);
    for blocked in [other, owner] {
        p.state.locked_entities.insert(blocked.to_bits());
        assert!(node(&p.tree(), &mask).style.hit_test_transparent);
        assert!(handle_command(&mask, &mut p.state, &mut p.app));
        p.state.locked_entities.remove(&blocked.to_bits());
    }
    p.state.is_playing = true;
    assert!(node(&p.tree(), &mask).style.hit_test_transparent);
    assert!(handle_command(&mask, &mut p.state, &mut p.app));
    p.state.is_playing = false;
    p.state.is_paused = true;
    assert!(handle_command(&mask, &mut p.state, &mut p.app));
    p.state.is_paused = false;
    p.app.world.entity_mut(owner).remove::<UiImage>();
    assert!(crate::workspace::find_rect(&p.tree(), FOLD).is_none());
    assert!(handle_command(&mask, &mut p.state, &mut p.app));
    assert_eq!(p.history(), before);
    assert_eq!(values(&p, owner), None);
    p.app.world.entity_mut(owner).insert(UiImage::default());
    p.click(&mask);
    assert_eq!(values(&p, owner), Some((true, false)));
    assert_eq!(values(&p, other), None);
}

#[test]
fn canvas_renderer_prefab_marks_and_reverts_only_the_selected_property() {
    let mut p = fixture(368.0);
    p.app
        .world
        .entity_mut(p.entity)
        .insert(CanvasRendererSettings::default());
    let record = me_scene::capture_scene_document(&mut p.app.world, "Graphic")
        .entities
        .into_iter()
        .find(|r| r.stable_id == RECORD)
        .unwrap();
    let prefab = PrefabAsset {
        schema_version: me_scene::SCENE_SCHEMA_VERSION,
        name: "Graphic".into(),
        entities: vec![record],
    };
    let source = PrefabSourceRef {
        guid: None,
        path: "assets/Graphic.prefab.ron".into(),
    };
    let owner = me_scene::instantiate_linked_prefab(&mut p.app.world, &prefab, source, me_base::Vec3::ZERO)
        .unwrap()[0];
    p.state.select_entity(Some(owner), &p.app);
    p.click(&id(CULL_ROW, owner));
    p.click(&id(MASK_ROW, owner));
    let tree = p.tree();
    for row in [FOLD, CULL_ROW, MASK_ROW] {
        assert!(crate::workspace::find_rect(&tree, &format!("{row}::ovr_bar")).is_some());
    }
    p.click("RevertField_canvas_renderer.maskable");
    assert_eq!(values(&p, owner), Some((false, true)));
    let keys = &p
        .app
        .world
        .get::<PrefabInstanceNode>(owner)
        .unwrap()
        .overridden_fields;
    assert!(keys.contains("canvas_renderer.cull_transparent_mesh"));
    assert!(!keys.contains("canvas_renderer.maskable"));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(values(&p, owner), Some((false, false)));
}
