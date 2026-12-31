use super::*;

#[test]
fn animator_cartesian_blend_points_apply_undo_and_preserve_author_order() {
    let mut fx = Fixture::new();
    choose_animation_blend_row(&mut fx, "AnimBtMotion", "AnimBtDirEnable");
    directional_clip_choice(&mut fx, "AnimBtDirCenter", "AnimBtDirSetCenter", "Once.anim2d.ron");
    fx.click("AnimBtDirApply");
    let directional = fx.node().blend_tree_2d_directional.clone().unwrap();
    let history = doc::controller_history_lengths(&fx.state).unwrap();
    let disk = fs::read(&fx.graph).unwrap();

    fx.click("AnimTab_Params");
    let ui = fx.layout_at(170.0);
    assert!(find_rect(&ui, "AnimBtMotion").is_some());
    fx.click("AnimBtMotion");
    fx.key(KeyCode::ArrowUp);
    assert!(picker_focused(&fx.state, "AnimBtCartEnable"));
    fx.key(KeyCode::Enter);
    let ui = fx.layout_at(170.0);
    let view = find_rect(&ui, "AnimatorSidebar").unwrap();
    let axis = find_rect(&ui, "AnimBtDirAxis_0").unwrap();
    assert!(contains(view, axis));
    assert_eq!(crate::controls_ctx::hover_name(&ui, axis.x + axis.width * 0.5, axis.y + axis.height * 0.5), "AnimBtDirAxis_0");
    assert!(find_rect(&ui, "AnimBtDirCenter").is_none());
    fx.key(KeyCode::Escape);
    assert!(fx.state.animator2d.blend.directional.draft.is_none());
    assert_eq!(fx.node().blend_tree_2d_directional.as_ref(), Some(&directional));
    assert_eq!(doc::controller_history_lengths(&fx.state), Some(history));
    assert_eq!(fs::read(&fx.graph).unwrap(), disk);

    choose_animation_blend_row(&mut fx, "AnimBtMotion", "AnimBtCartEnable");
    fx.field("Input_AnimBtDirX_1", "1");
    fx.field("Input_AnimBtDirY_1", "0");
    fx.click("AnimBtDirApply");
    assert!(fx.state.animator2d.blend.error.as_ref().unwrap().1.contains("duplicates"));
    assert!(fx.node().blend_tree_2d_cartesian.is_none());
    assert_eq!(doc::controller_history_lengths(&fx.state), Some(history));
    fx.field("Input_AnimBtDirX_1", "2");
    fx.click("AnimBtDirApply");

    let cartesian = fx.node().blend_tree_2d_cartesian.clone().unwrap();
    assert_eq!(cartesian.points.iter().map(|point| [point.x, point.y]).collect::<Vec<_>>(), [[1.0, 0.0], [2.0, 0.0], [0.0, 0.0]]);
    assert_eq!(cartesian.points[2].clip, *directional.center.as_ref().unwrap());
    assert_eq!(fx.node().blend_tree_2d_directional, None);
    assert_eq!(doc::controller_history_lengths(&fx.state), Some((history.0 + 1, 0)));
    fx.history(false);
    assert_eq!(fx.node().blend_tree_2d_directional.as_ref(), Some(&directional));
    fx.history(true);
    assert_eq!(fx.node().blend_tree_2d_cartesian.as_ref(), Some(&cartesian));

    fx.click("AnimBtDirAdd");
    fx.field("Input_AnimBtDirX_3", "-1");
    directional_clip_choice(&mut fx, "AnimBtDirClip_3", "AnimBtDirSetClip_3", "Alert.anim2d.ron");
    fx.click("AnimBtDirApply");
    assert_eq!(fx.node().blend_tree_2d_cartesian.as_ref().unwrap().points[3].x, -1.0);
    fx.click("AnimBtDirRemove_3");
    assert_eq!(fx.node().blend_tree_2d_cartesian.as_ref(), Some(&cartesian));
    fx.click("AnimSaveAssetBtn");
    let on_disk: AnimatorController = ron::from_str(&fs::read_to_string(&fx.graph).unwrap()).unwrap();
    assert_eq!(on_disk.states[0].blend_tree_2d_cartesian.as_ref(), Some(&cartesian));

    fx.app.add_plugin(AnimationPlugin2D);
    let assets = AnimationAssets2D::load(&mut fx.app.world, &fx.state.project_root).unwrap();
    AnimationRuntime2D::begin(&mut fx.app.world, assets);
    fx.state.is_playing = true;
    let ui = fx.layout_at(170.0);
    assert!(ui.iter().any(|(_, node)| node.name == "AnimBtSample_Target_2" && node.accessible_label.as_deref() == Some("(0, 0)  Once")));
    assert!(ui.iter().any(|(_, node)| node.name == "AnimBt::liveWeight_Target_2" && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "100.0%")));
}
