use super::*;
use me_anim::anim2d::ControllerRef;
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};
use std::{fs, path::Path};

const PATH: &str = "assets/Missing.controller.ron";
const CREATE_BUTTONS: [&str; 2] = ["AddComp_Animator", "AddComp_AnimatorExample"];

fn project() -> (me_project::StagingDir, EditorState) {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/animator-missing-controller");
    fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch).unwrap();
    let assets = project.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(project.path().into(), assets);
    (project, state)
}

fn panel(app: &App, state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    build_animator_body(&mut tree, app, state, 350.0, 240.0);
    tree
}

fn shows(tree: &UiTree, text: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text: actual, .. } if actual == text))
}

#[test]
fn missing_animator_asset_offers_relink_and_preserves_the_binding() {
    let (_project, mut state) = project();
    let mut app = App::new();
    let reference = ControllerRef { guid: AssetGuid::from_bytes([1; 16]), path: PATH.into() };
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Animator(reference.clone());
    let entity = app.world.spawn(player).id();
    state.selected = Some(entity);
    doc::sync_controller(&mut state, &app);
    assert_eq!(state.animator2d.active.as_ref(), Some(&reference));
    assert!(doc::controller(&state, &app).is_none());

    let tree = panel(&app, &state);
    for text in ["Cannot load 2D Animator Controller", PATH, "Inspector → Animation Player 2D", "Controller → Relink Asset…"] {
        assert!(shows(&tree, text), "{text}");
    }
    for id in CREATE_BUTTONS { assert!(crate::workspace::find_rect(&tree, id).is_none(), "{id}"); }

    state.is_playing = true;
    let tree = panel(&app, &state);
    assert!(shows(&tree, "Stop Play Mode to relink the asset."));
    assert!(!shows(&tree, "Controller → Relink Asset…"));
    for id in CREATE_BUTTONS { assert!(crate::workspace::find_rect(&tree, id).is_none(), "{id}"); }
    assert_eq!(app.world.get::<AnimationPlayer2D>(entity).unwrap().driver, AnimationDriver2D::Animator(reference));
    assert!(app.world.get::<AnimatorController>(entity).is_none());
}

#[test]
fn unreadable_animator_asset_displays_its_guid_without_a_path_hint() {
    let (project, mut state) = project();
    let asset = project.path().join(PATH);
    let meta = AssetMeta::create_asset(&asset, PATH, ImporterKind::AnimatorController, b"(").unwrap();
    let mut app = App::new();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Animator(ControllerRef { guid: meta.guid, path: String::new() });
    state.selected = Some(app.world.spawn(player).id());
    doc::sync_controller(&mut state, &app);
    assert_eq!(state.animator2d.active.as_ref().map(|asset| asset.guid), Some(meta.guid));
    assert!(doc::controller(&state, &app).is_none());

    let tree = panel(&app, &state);
    assert!(shows(&tree, &meta.guid.to_string()));
    assert!(shows(&tree, "Controller → Relink Asset…"));
    for id in CREATE_BUTTONS { assert!(crate::workspace::find_rect(&tree, id).is_none(), "{id}"); }
}

#[test]
fn unassigned_object_can_create_either_embedded_animator() {
    let (_project, mut state) = project();
    let mut app = App::new();
    state.selected = Some(app.world.spawn(AnimationPlayer2D::default()).id());
    doc::sync_controller(&mut state, &app);

    let tree = panel(&app, &state);
    for id in CREATE_BUTTONS { assert!(crate::workspace::find_rect(&tree, id).is_some(), "{id}"); }
}
