use super::*;

pub(in crate::headless_spatial_audio) fn verify(output: &Path) -> Result {
    let stage = me_project::StagingDir::new(output.parent().ok_or("missing report parent")?).map_err(err)?;
    let inspector = outcome(Editor::new(&stage.path().join("inspector")).and_then(|mut editor| {
        let layout = narrow(&mut editor)?;
        Ok(json!({"layout": layout, "labels_and_actions": inspector_labels_and_actions(&mut editor)?}))
    }));
    let scene = outcome(Editor::new(&stage.path().join("scene")).and_then(|mut editor| scene_handles_at(&mut editor, NARROW, 200.0)));
    let staging_path = stage.path().to_owned();
    drop(stage);
    let stage_removed = !staging_path.exists();
    let report = json!({"window": NARROW, "inspector_px": 200, "SAAU-04/12": inspector, "SAAU-07": scene, "stage_removed": stage_removed});
    fs::write(output, serde_json::to_vec_pretty(&report).map_err(err)?).map_err(err)?;
    require(inspector["passed"] == true && scene["passed"] == true && stage_removed, format!("spatial visual probe failed: {}", output.display()))?;
    println!("Spatial audio visual probe: 3 acceptance IDs passed ({})", output.display());
    Ok(())
}

fn inspector_labels_and_actions(editor: &mut Editor) -> Result<Value> {
    let west = editor.select(10)?;
    let east = editor.entity(20)?;
    let badge = "AudioListenerStatus::Badge";
    let winner = labels(&editor.tree(NARROW), badge, "Active Winner (1 of 2 in Tier 0 · Duplicates muted)")?;
    editor.select(20)?;
    let tree = editor.tree(NARROW);
    let shadowed = labels(&tree, badge, "Shadowed Duplicate Listener (Tier 0 Conflict · 2 Active)")?;
    let history = editor.history()[0];
    let actions = [
        ("AudioLstSelectWinnerBtn", "Select Active Listener"),
        ("AudioLstMakeOnlyActiveBtn", "Make Primary (Disable Others)"),
        ("AudioLstDisableSelfBtn", "Disable This Listener"),
        ("AudioLstRemoveSelfBtn", "Remove Component"),
    ];
    for (id, label) in actions {
        labels(&tree, id, label)?;
        editor.select(20)?;
        editor.click_at_size(NARROW, id)?;
        match id {
            "AudioLstSelectWinnerBtn" => require(editor.state.inspected_entity() == Some(west) && editor.history()[0] == history, "Select Active Listener failed")?,
            _ => {
                let active = resolve_scene_audio_listener(&editor.app.world).active;
                let east_listener = editor.app.world.get::<AudioListener>(east);
                let changed = match id {
                    "AudioLstMakeOnlyActiveBtn" => active == Some(east),
                    "AudioLstDisableSelfBtn" => active == Some(west) && east_listener.is_some_and(|listener| !listener.enabled),
                    _ => active == Some(west) && east_listener.is_none(),
                };
                require(changed && editor.history()[0] == history + 1, format!("{id} failed to commit exactly once"))?;
                editor.undo();
                require(editor.history()[0] == history && resolve_scene_audio_listener(&editor.app.world).conflict_record_ids == [10, 20],
                    format!("{id} undo did not restore the conflict"))?;
            }
        }
    }
    editor.select(100)?;
    let (tree, _) = editor.reveal(NARROW, "AudioLoopToggle")?;
    labels(&tree, "AudioLoopToggle", "Loop")?;
    labels(&tree, "AudioLoopRegionCustomToggle", "Custom Loop Region")?;
    Ok(json!({"winner": winner, "shadowed": shadowed, "loop": "Loop", "actions": actions.map(|(id, _)| id)}))
}

fn labels(tree: &UiTree, group: &str, expected: &str) -> Result<Vec<String>> {
    let bounds = rect(tree, group)?;
    let mut lines = Vec::new();
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with(group) && node.name[group.len()..].starts_with("::")) {
        let WidgetKind::Label { text, font_size } = &node.kind else { continue };
        let r = node.computed_rect;
        require(encloses(bounds, r) && crate::kit::measure(text, *font_size, node.style.font) <= r.width && r.height >= *font_size,
            format!("{group} clips {text:?} at {r:?} within {bounds:?}"))?;
        lines.push((r.y, r.height, text.clone()));
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    require(lines.windows(2).all(|pair| pair[0].0 + pair[0].1 <= pair[1].0), format!("{group} has overlapping text lines"))?;
    let lines: Vec<_> = lines.into_iter().map(|(_, _, text)| text).collect();
    require(lines.join(" ") == expected, format!("{group} expected {expected:?}, got {lines:?}"))?;
    Ok(lines)
}

pub(in crate::headless_spatial_audio) fn check_capsule(tree: &UiTree) -> Result {
    let capsule = rect(tree, "SceneAudioLinkLine::capsule")?;
    require(encloses(rect(tree, "scene_view")?, capsule), "Scene capsule escapes its viewport")?;
    let (_, readout) = tree.iter().find(|(_, node)| node.name == "SceneAudioLinkLine::readout").ok_or("missing Scene readout")?;
    let WidgetKind::Label { text, font_size } = &readout.kind else { return Err("missing Scene readout label".into()); };
    require(text.contains(" · G = ") && text.contains(" · Pan = ") && encloses(capsule, readout.computed_rect)
        && crate::kit::measure(text, *font_size, readout.style.font) <= readout.computed_rect.width, format!("Scene readout clipped: {text}"))?;
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("SceneAudioMinHandle_") || node.name.starts_with("SceneAudioMaxHandle_")
        || node.name == "scene_view::audio_listener" || node.name.starts_with("scene_view::audio_source::")) {
        let [x, y] = center(node.computed_rect);
        require(capsule.x + capsule.width <= x - 10.0 || capsule.x >= x + 10.0 || capsule.y + capsule.height <= y - 10.0 || capsule.y >= y + 10.0,
            format!("Scene capsule overlaps {}", node.name))?;
    }
    Ok(())
}

fn encloses(outer: UiRect, inner: UiRect) -> bool {
    outer.contains(inner.x, inner.y) && outer.contains(inner.x + inner.width, inner.y + inner.height)
}
