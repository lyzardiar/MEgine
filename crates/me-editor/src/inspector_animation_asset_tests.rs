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

#[test]
fn shared_asset_fields_compare_data_and_apply_one_transaction_including_each_pose() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let project = p.project();
        let pair = [p.entity, p.object("Rig")];
        let timeline = TimelinePlayer { duration: 4.0, time: 1.0, curve_mode: CurveInterpMode::Linear, translation_keys: vec![(0.0, Vec3::ZERO), (2.0, Vec3::splat(6.0))], ..Default::default() };
        let controller = AnimatorController { controller_name: "Walk".into(), ..Default::default() };
        let mut old = AnimatorController::default();
        let mut originals = Vec::new();
        for (i, e) in pair.into_iter().enumerate() {
            old.states[0].name = format!("State{i}");
            let clip = TimelinePlayer { duration: 4.0 + i as f32, ..Default::default() };
            p.app.world.entity_mut(e).insert((clip.clone(), old.clone()));
            p.app.world.get_mut::<LocalTransform>(e).unwrap().scale = [2.0 + i as f32; 3];
            originals.push((clip, old.clone(), p.transform(e)));
        }
        fs::write(project.0.join("assets/Walk.timeline.ron"), ron::to_string(&timeline).unwrap()).unwrap();
        fs::write(project.0.join("assets/Walk.controller.ron"), ron::to_string(&controller).unwrap()).unwrap();
        p.state.refresh_assets();
        p.state.select_entities(crate::selection::Selection::group(pair.to_vec()), &p.app);
        let tree = p.tree();
        for id in ["TimelinePickBtn::lbl", "AnimatorPickBtn::lbl"] { assert!(matches!(&node(&tree, id).kind, WidgetKind::Label { text, .. } if text == "—")); }
        let before = p.history().0;
        for (i, id) in ["TimelinePickBtn", "AnimatorPickBtn"].into_iter().enumerate() {
            for _ in 0..2 {
                p.click(id);
                p.input.handle_ime_commit("Walk", &mut p.state);
                p.tap(KeyCode::Enter);
                assert_eq!(p.history(), (before + 1 + i, 0));
            }
        }
        let check = |p: &Probe, e, scale, expected_timeline: &TimelinePlayer| {
            assert_eq!(p.app.world.get::<AnimatorController>(e), Some(&controller));
            assert_eq!(p.app.world.get::<TimelinePlayer>(e), Some(expected_timeline));
            assert_eq!(p.transform(e).translation, [3.0; 3]);
            assert_eq!(p.transform(e).scale, scale);
        };
        for (i, e) in pair.into_iter().enumerate() { check(&p, e, originals[i].2.scale, &timeline); }
        p.undo();
        p.undo();
        for (i, e) in pair.into_iter().enumerate() {
            assert_eq!(p.app.world.get::<TimelinePlayer>(e), Some(&originals[i].0));
            assert_eq!(p.app.world.get::<AnimatorController>(e), Some(&originals[i].1));
            assert_eq!(p.transform(e), originals[i].2);
        }
        p.redo();
        p.redo();
        p.save_reload("Rig");
        // Opening a saved scene starts timelines with a stopped preview clock at 0.0.
        let reloaded = TimelinePlayer { time: 0.0, ..timeline.clone() };
        check(&p, p.entity, originals[1].2.scale, &reloaded);
        p.state.select_by_name(&mut p.app, "Edit Target");
        check(&p, p.state.selected.unwrap(), originals[0].2.scale, &reloaded);
    }
}

#[test]
fn shared_animation_drop_keeps_pinned_targets_and_rejects_stale_or_locked_groups() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let pair = [p.entity, p.object("Rig")];
    let other = p.object("Third");
    let ctrl = AnimatorController { controller_name: "Run".into(), ..Default::default() };
    let file = project.0.join("assets/Run.controller.ron");
    fs::write(&file, ron::to_string(&ctrl).unwrap()).unwrap();
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    for e in [pair[0], pair[1], other] { p.app.world.entity_mut(e).insert(AnimatorController::default()); }
    let select = |p: &mut Probe, first| p.state.select_entities(crate::selection::Selection::group(vec![first, pair[1]]), &p.app);
    select(&mut p, pair[0]);
    let before = p.history();
    project_drag(&mut p, &file, "AnimatorPickBtn");
    select(&mut p, other);
    p.release();
    select(&mut p, pair[0]);
    p.click("AnimatorPickBtn");
    select(&mut p, other);
    assert_eq!(p.state.open_menu, OpenMenu::None);
    select(&mut p, pair[0]);
    p.state.locked_entities.insert(pair[1].to_bits());
    let apply = |p: &mut Probe| p.state.apply_animation(pair[1], CompKind::Animator, &file, &mut p.app, Destination::Field);
    assert!(apply(&mut p).is_err());
    p.state.locked_entities.clear();
    p.app.world.entity_mut(pair[0]).remove::<AnimatorController>();
    assert!(apply(&mut p).is_err());
    p.app.world.entity_mut(pair[0]).insert(AnimatorController::default());
    assert_eq!(p.history(), before);
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    project_drag(&mut p, &file, "AnimatorPickBtn");
    assert_eq!(node(&p.tree(), "AnimatorPickBtn").style.border_color, pk::OK);
    p.release();
    assert_eq!(p.history(), (before.0 + 1, 0));
    for e in pair { assert_eq!(p.app.world.get::<AnimatorController>(e), Some(&ctrl)); }
    assert_eq!(p.app.world.get::<AnimatorController>(other), Some(&AnimatorController::default()));
    p.undo();
    for e in pair { assert_eq!(p.app.world.get::<AnimatorController>(e), Some(&AnimatorController::default())); }
}

#[cfg(windows)]
#[test]
fn save_authored_accepts_existing_lowercase_directories_on_windows() {
    let mut p = timeline();
    let project = p.project();
    let animations = project.0.join("assets/animations");
    let materials = project.0.join("assets/materials");
    fs::create_dir(&animations).unwrap();
    fs::create_dir(&materials).unwrap();
    p.app.world.entity_mut(p.entity).insert((
        me_scene::SceneName("Lowercase".into()),
        AnimatorController { controller_name: "LowerCtrl".into(), ..Default::default() },
        me_render::MeshRenderer::default(),
    ));
    p.command("TlSaveAssetBtn");
    let tl = p.state.selected_asset.clone().unwrap();
    assert_eq!(tl, animations.join("Lowercase.timeline.ron"));
    assert_eq!(meta(&tl).importer, ImporterKind::Raw);
    p.command("AnimSaveAssetBtn");
    let ctrl = p.state.selected_asset.clone().unwrap();
    assert_eq!(ctrl, animations.join("LowerCtrl.controller.ron"));
    assert_eq!(meta(&ctrl).importer, ImporterKind::AnimatorController);
    p.state.save_material_from_entity(&p.app);
    let mat = p.state.selected_asset.clone().unwrap();
    assert_eq!(mat, materials.join("Lowercase.mat.ron"));
    assert_eq!(meta(&mat).importer, ImporterKind::Material);
    assert!(!p.state.console_logs.iter().any(|entry| {
        entry.message.contains("Invalid Animations directory") || entry.message.contains("Invalid Materials directory")
    }));
}
