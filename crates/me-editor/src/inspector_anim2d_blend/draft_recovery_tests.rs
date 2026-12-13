use super::*;

fn action(fx: &Fixture, prefix: &str) -> String {
    let tree = fx.layout();
    tree.iter().find(|(_, node)| node.name.starts_with(prefix)).map(|(_, node)| node.name.clone()).unwrap()
}

#[test]
fn blend_guard_two_states_keep_independent_drafts_and_reject_stale_actions() {
    let mut fx = Fixture::new();
    fx.click("AnimBtEnable");
    fx.clip(1, "Once.anim2d.ron");
    let first = fx.state.animator2d.blend.draft.clone().unwrap();
    fx.state.tools.anim_selected = AnimatorSelection::State(1);
    fx.click("AnimBtApply");
    assert!(controller(&fx.state, &fx.app).unwrap().states[1].blend_tree_1d.is_none());
    fx.state.tools.anim_selected = AnimatorSelection::State(0);
    fx.click("AnimState_1");
    fx.click("AnimBtDirEnable");
    let second = fx.state.animator2d.blend.directional.draft.clone().unwrap();
    fx.click("AnimState_0");
    let stale = action(&fx, "AnimBtDiscard@");
    fx.click("AnimBtEnable");
    fx.click("AnimBtApply");
    assert!(fx.tree().is_none());
    fx.click(&action(&fx, "AnimBtResume@"));
    assert_eq!(fx.state.animator2d.blend.draft.as_ref(), Some(&first));
    fx.click("AnimState_1");
    fx.click(&stale);
    fx.click(&action(&fx, "AnimBtResume@"));
    assert_eq!(fx.state.animator2d.blend.directional.draft.as_ref(), Some(&second));
    fx.click("AnimBtCancel");
    fx.click("AnimState_0");
    fx.click(&stale);
    fx.click(&action(&fx, "AnimBtResume@"));
    fx.click("AnimBtApply");
    assert_eq!(fx.tree(), Some(&first));
    assert_eq!(doc::controller_history_lengths(&fx.state), Some((1, 0)));
    assert!(!fx.state.animator2d.blend.has_unapplied_tree());
    fx.history(false);
    assert!(fx.tree().is_none());
    fx.history(true);
    assert_eq!(fx.tree(), Some(&first));
}

#[test]
fn blend_guard_same_state_name_in_two_controllers_and_external_refresh() {
    use me_asset::{AssetMeta, ImporterKind};
    let mut fx = Fixture::new();
    let owner = fx.state.selected.unwrap();
    let other_path = fx.graph.with_file_name("Other.controller.ron");
    let relative = format!("{FIXTURES}/Other.controller.ron");
    let meta = AssetMeta::for_path(&relative, ImporterKind::AnimatorController);
    let original = fs::read_to_string(&fx.graph).unwrap();
    fs::write(&other_path, &original).unwrap();
    meta.write(&other_path).unwrap();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Animator(ControllerRef { guid: meta.guid, path: relative });
    let other = fx.app.world.spawn((player, me_scene::SceneName("Second".into()))).id();
    fx.state.refresh_assets();
    fx.click("AnimBtEnable");
    fx.clip(1, "Alert.anim2d.ron");
    let first = fx.state.animator2d.blend.draft.clone().unwrap();
    fx.state.select_entity(Some(other), &fx.app);
    fx.click("AnimState_0");
    assert!(drafts::pending(&fx.state).is_none());
    fx.click("AnimBtDirEnable");
    let changed = format!("// changed by another editor\n{original}");
    fs::write(&fx.graph, &changed).unwrap();
    fx.state.refresh_assets();
    fx.state.select_entity(Some(owner), &fx.app);
    fx.click("AnimState_0");
    fx.click(&action(&fx, "AnimBtResume@"));
    assert_eq!(fx.state.animator2d.blend.draft.as_ref(), Some(&first));
    fx.click("AnimBtApply");
    fx.click("AnimSaveAssetBtn");
    assert_eq!(fs::read_to_string(&fx.graph).unwrap(), changed);
    assert!(doc::controller_dirty(&fx.state));
    fx.state.select_entity(Some(other), &fx.app);
    fx.click("AnimState_0");
    fx.click(&action(&fx, "AnimBtDiscard@"));
    assert!(!fx.state.animator2d.blend.has_unapplied_tree());
    assert!(!doc::controller_dirty(&fx.state));
    assert!(fx.tree().is_none());
    assert_eq!(fs::read_to_string(other_path).unwrap(), original);
}

#[test]
fn blend_guard_partial_child_survives_history_and_state_deletion_attempts() {
    let mut fx = Fixture::new();
    fx.enable();
    let before = fx.tree().unwrap().clone();
    fx.click("AnimBtAdd");
    fx.clip(2, "Once.anim2d.ron");
    let pending = fx.state.animator2d.blend.draft.clone().unwrap();
    fx.history(false);
    assert_eq!(doc::controller_history_lengths(&fx.state), Some((1, 0)));
    assert_eq!(fx.tree(), Some(&before));
    fx.click("AnimDelStateBtn");
    assert_eq!(controller(&fx.state, &fx.app).unwrap().states.len(), 2);
    fx.click("AnimState_0");
    fx.click(&action(&fx, "AnimBtResume@"));
    assert_eq!(fx.state.animator2d.blend.draft.as_ref(), Some(&pending));
    fx.field("Input_AnimBtThreshold_2", "7");
    assert_eq!(fx.tree().unwrap().children.len(), 3);
    assert_eq!(doc::controller_history_lengths(&fx.state), Some((2, 0)));
}
