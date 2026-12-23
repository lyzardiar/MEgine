use super::*;
use super::super::project_maps::project_drag;
use crate::asset_db::animation::Destination;
use me_anim::AnimatorController;
use me_asset::{AssetMeta, ImporterKind};
use std::fs;

fn meta(path: &Path) -> AssetMeta {
    assert!(AssetMeta::sidecar_path(path).is_file());
    AssetMeta::read(path, "unused", ImporterKind::Raw).unwrap()
}

#[test]
fn timeline_and_controller_save_as_create_unique_pairs_and_keep_extensions() {
    let mut p = timeline();
    let project = p.project();
    let folder = project.0.join("assets/Animations");
    fs::create_dir(&folder).unwrap();
    let orphan = folder.join("_CON.timeline.ron");
    fs::write(AssetMeta::sidecar_path(&orphan), "reserved").unwrap();
    let ctrl = AnimatorController { controller_name: "../Walk:*?.controller.ron".into(), ..Default::default() };
    p.app.world.entity_mut(p.entity).insert((me_scene::SceneName("CON".into()), ctrl.clone()));
    let other = p.object("Other");
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    let before = p.history();
    for (cmd, stem, suffix, importer) in [
        ("TlSaveAssetBtn", "_CON 2", ".timeline.ron", ImporterKind::Raw),
        ("AnimSaveAssetBtn", "_Walk___", ".controller.ron", ImporterKind::AnimatorController),
    ] {
        p.command(cmd);
        let first = p.state.selected_asset.clone().unwrap();
        assert_eq!(first, folder.join(format!("{stem}{suffix}")));
        let bytes = fs::read(&first).unwrap();
        let original = meta(&first);
        assert_eq!(original.importer, importer);
        if importer == ImporterKind::Raw { assert_eq!(ron::de::from_bytes::<TimelinePlayer>(&bytes).unwrap(), *p.tl()); }
        else { assert_eq!(ron::de::from_bytes::<AnimatorController>(&bytes).unwrap(), ctrl); }
        p.command(cmd);
        let second = p.state.selected_asset.clone().unwrap();
        assert_ne!(meta(&second).guid, original.guid);
        assert_eq!(fs::read(&first).unwrap(), bytes);
        p.state.selected_asset = Some(first.clone());
        p.state.begin_rename_selected_asset();
        assert_eq!(p.state.asset_rename_draft, stem);
        p.state.asset_rename_draft = format!("动作{suffix}");
        assert!(p.state.commit_asset_rename());
        let renamed = p.state.selected_asset.clone().unwrap();
        assert_eq!(renamed, folder.join(format!("动作{suffix}")));
        assert!(!first.exists() && !AssetMeta::sidecar_path(&first).exists());
        assert_eq!(meta(&renamed).guid, original.guid);
        p.state.duplicate_selected_asset();
        let copy = p.state.selected_asset.as_ref().unwrap();
        assert_eq!(copy, &folder.join(format!("动作_Copy1{suffix}")));
        assert_ne!(meta(copy).guid, original.guid);
        assert_eq!(meta(copy).importer, importer);
        assert_eq!(fs::read(copy).unwrap(), bytes);
    }
    assert_eq!(fs::read_to_string(AssetMeta::sidecar_path(&orphan)).unwrap(), "reserved");
    p.state.create_asset_file("timeline");
    let template = p.state.selected_asset.as_ref().unwrap();
    assert_eq!(meta(template).importer, ImporterKind::Raw);
    ron::de::from_bytes::<TimelinePlayer>(&fs::read(template).unwrap()).unwrap().validate_asset().unwrap();
    assert_eq!(p.history(), before);
}

#[test]
fn malformed_asset_or_missing_component_cannot_replace_graph_pose_or_document() {
    let mut p = timeline();
    let project = p.project();
    let file = project.0.join("assets/Test.timeline.ron");
    let graph = project.0.join("assets/Test.controller.ron");
    let timeline = p.tl().clone();
    let original = AnimatorController::default();
    p.app.world.entity_mut(p.entity).insert(original.clone());
    p.command("AnimSaveAssetBtn");
    let active = me_anim::anim2d::ControllerRef { guid: meta(p.state.selected_asset.as_ref().unwrap()).guid, path: "ready".into() };
    p.state.animator2d.active = Some(active.clone());
    let selection = p.state.selected_asset.clone();
    let before = p.history();
    for text in ["broken", "(duration:NaN)", "(time:8.0,duration:2.0)", "(translation_keys:[(0.0,(0.0,1.0,2.0)),(0.0,(0.0,1.0,2.0))])", &ron::to_string(&original).unwrap()] {
        fs::write(&file, text).unwrap();
        assert!(p.state.apply_animation(p.entity, CompKind::Timeline, &file, &mut p.app, Destination::Open).is_err());
    }
    for mut bad in [original.clone(), original.clone()] {
        if !graph.exists() { bad.active_transition = Some((999, 0.0)); }
        else { bad.states[0].name = bad.states[1].name.clone(); }
        fs::write(&graph, ron::to_string(&bad).unwrap()).unwrap();
        assert!(p.state.apply_animation(p.entity, CompKind::Animator, &graph, &mut p.app, Destination::Open).is_err());
    }
    fs::write(&file, "(duration:9.0)").unwrap();
    p.state.locked_entities.insert(p.entity.to_bits());
    assert!(p.state.apply_animation(p.entity, CompKind::Timeline, &file, &mut p.app, Destination::Field).is_err());
    p.state.locked_entities.clear();
    p.state.is_playing = true;
    assert!(p.state.apply_animation(p.entity, CompKind::Timeline, &file, &mut p.app, Destination::Open).is_err());
    p.state.is_playing = false;
    assert_eq!(p.tl(), &timeline);
    assert_eq!(p.app.world.get::<AnimatorController>(p.entity), Some(&original));
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    p.app.world.entity_mut(p.entity).remove::<TimelinePlayer>();
    assert!(p.state.apply_animation(p.entity, CompKind::Timeline, &file, &mut p.app, Destination::Field).is_err());
    assert!(p.app.world.get::<TimelinePlayer>(p.entity).is_none());
    assert_eq!(p.state.animator2d.active, Some(active));
    assert_eq!(p.state.selected_asset, selection);
    assert_eq!(p.state.focus_panel, FocusPanel::Timeline);
    assert_eq!(p.history(), before);
}

#[test]
fn animation_picker_searches_paths_and_applies_timeline_and_pose_as_one_edit() {
    let mut p = timeline();
    let project = p.project();
    let original = p.tl().clone();
    let mut clip = original.clone();
    clip.time = 2.0;
    let ctrl = AnimatorController { controller_name: "Alternate".into(), ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(AnimatorController::default());
    let dir = project.0.join("assets/角色");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("Walk.timeline.ron"), format!("\u{feff}{}", ron::to_string(&clip).unwrap())).unwrap();
    fs::write(dir.join("Walk.controller.ron"), ron::to_string(&ctrl).unwrap()).unwrap();
    fs::write(project.0.join("assets/Walk.timeline.ron"), "(duration:8.0)").unwrap();
    let other = p.object("Other");
    p.state.refresh_assets();
    p.click("TimelinePickBtn");
    assert_eq!(p.state.open_menu, OpenMenu::AnimationPick(CompKind::Timeline));
    assert_eq!(crate::component_search::entries(&p.state, &p.app).0.len(), 2);
    p.state.select_entity(Some(other), &p.app);
    assert_eq!(p.state.open_menu, OpenMenu::None);
    p.state.select_entity(Some(p.entity), &p.app);
    p.click("AnimatorPickBtn");
    p.state.refresh_assets();
    assert_eq!(p.state.open_menu, OpenMenu::None);
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    let h = p.history().0;
    for _ in 0..2 {
        p.click("TimelinePickBtn");
        p.input.handle_ime_commit("角色 walk", &mut p.state);
        assert_eq!(crate::component_search::entries(&p.state, &p.app).0.len(), 1);
        p.tap(KeyCode::Enter);
        assert_eq!(p.tl(), &clip);
        assert_eq!(p.transform(p.entity).translation, [6.0; 3]);
        assert_eq!(p.history(), (h + 1, 0));
    }
    p.click("AnimatorPickBtn");
    assert_eq!(p.state.open_menu, OpenMenu::AnimationPick(CompKind::Animator));
    p.input.handle_ime_commit("WALK", &mut p.state);
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<AnimatorController>(p.entity), Some(&ctrl));
    assert_eq!(p.history(), (h + 2, 0));
    assert!(p.app.world.get::<AnimatorController>(other).is_none() && p.app.world.get::<TimelinePlayer>(other).is_none());
    p.undo();
    assert_eq!(p.app.world.get::<AnimatorController>(p.entity), Some(&AnimatorController::default()));
    p.undo();
    assert_eq!(p.tl(), &original);
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    p.redo();
    assert_eq!(p.tl(), &clip);
    assert_eq!(p.transform(p.entity).translation, [6.0; 3]);
}

#[test]
fn animation_drag_respects_type_selection_revision_lock_and_hierarchy_target() {
    let mut p = timeline();
    let project = p.project();
    let other = p.object("Other");
    p.app.world.entity_mut(p.entity).insert(AnimatorController::default());
    let ctrl = AnimatorController { controller_name: "New".into(), ..Default::default() };
    let graph = project.0.join("assets/Drop.controller.ron");
    let clip = project.0.join("assets/Drop.timeline.ron");
    fs::write(&graph, ron::to_string(&ctrl).unwrap()).unwrap();
    fs::write(&clip, "(duration:3.5)").unwrap();
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    let h = p.history();
    project_drag(&mut p, &graph, "TimelinePickBtn");
    assert_eq!(node(&p.tree(), "TimelinePickBtn").style.border_color, pk::ERR);
    p.release();
    project_drag(&mut p, &clip, "TimelinePickBtn");
    p.state.refresh_assets();
    p.release();
    assert!(p.state.status_message.contains("Project contents changed"));
    project_drag(&mut p, &graph, "AnimatorPickBtn");
    p.state.select_entity(Some(other), &p.app);
    p.release();
    p.state.select_entity(Some(p.entity), &p.app);
    p.state.locked_entities.insert(p.entity.to_bits());
    project_drag(&mut p, &graph, "AnimatorPickBtn");
    p.release();
    p.state.locked_entities.clear();
    assert_eq!(p.history(), h);
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(p.entity);
    p.state.select_entity(Some(other), &p.app);
    project_drag(&mut p, &graph, "AnimatorPickBtn");
    assert_eq!(node(&p.tree(), "AnimatorPickBtn").style.border_color, pk::OK);
    p.release();
    assert_eq!(p.app.world.get::<AnimatorController>(p.entity), Some(&ctrl));
    assert!(p.app.world.get::<AnimatorController>(other).is_none());
    project_drag(&mut p, &clip, "TimelinePickBtn");
    p.release();
    assert_eq!(p.tl().duration, 3.5);
    let row = format!("EntityRow_{}", other.to_bits());
    project_drag(&mut p, &graph, &row);
    p.release();
    assert_eq!(p.app.world.get::<AnimatorController>(other), Some(&ctrl));
    assert_eq!(p.state.inspected_entity(), Some(p.entity));
    assert_eq!(p.state.selected, Some(other));
    assert_eq!(p.history(), (h.0 + 3, 0));
    p.undo();
    assert!(p.app.world.get::<AnimatorController>(other).is_none());
    p.undo();
    p.undo();
    assert_eq!(p.tl().duration, 4.0);
    assert_eq!(p.app.world.get::<AnimatorController>(p.entity), Some(&AnimatorController::default()));
}
