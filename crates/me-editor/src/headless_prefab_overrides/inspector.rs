use super::{DUAL, Editor, LEFT, RIGHT, Report, Result, require};
use super::editor::{find, node};
use super::pixels::{self, SIZES};
use super::walkthrough::{binding, keys, record};
use winit::keyboard::KeyCode;

pub(super) fn topology(editor: &mut Editor, report: &mut Report) -> Result {
    report.check(&["PF-09"], || {
        editor.layout([1600, 900], 360.0);
        editor.open(DUAL)?;
        let before = editor.scene();
        let initial = [editor.capture(SIZES[0])?, editor.capture(SIZES[1])?];
        let child = editor.select(101)?;
        editor.key(KeyCode::Delete);
        require(editor.entity(101)? == child && editor.scene() == before, "Delete changed the linked child")?;
        node(&editor.tree(), "InspPrefabBanner::lock0")?;
        editor.history_is(0, 0, false)?;
        editor.click("OpenAddCompBtn")?;
        editor.click("MenuSub_comp-render-2d")?;
        editor.click("AddComp_Light2D")?;
        let scene = editor.scene();
        let row = record(&scene, 101)?;
        require(row.light_2d.is_some(), "added Light 2D is missing")?;
        keys(row, &["light_2d"])?;
        node(&editor.tree(), "Fold_Light2D::added_badge")?;
        editor.history_is(1, 0, true)?;
        editor.click("CompMenu_Light2D")?;
        editor.click("CompCtx_RemoveAddedComp")?;
        require(editor.scene() == before, "Revert Added Component failed")?;
        editor.history_is(2, 0, true)?;
        editor.shortcut(KeyCode::KeyZ);
        require(editor.scene() == scene, "undo did not restore added component and key")?;
        editor.shortcut(KeyCode::KeyY);
        require(editor.scene() == before, "redo did not remove added component and key")?;

        editor.field("Fold_Sprite", "OpenColor_Sprite")?;
        // Use the same whole-component authoring transaction as the Inspector remove route.
        let removed = me_scene::SceneOp::SetPrefabField { entity_bits: child.to_bits(), field_key: "sprite".into(), value: None };
        require(editor.state.commit_tx(&mut editor.app, me_scene::TransactionBatch { label: "Remove source Sprite Renderer".into(), ops: vec![removed] }).is_some(),
            "source component removal transaction failed")?;
        let missing = editor.scene();
        require(record(&missing, 101)?.sprite.is_none(), "source Sprite Renderer still present")?;
        keys(record(&missing, 101)?, &["sprite"])?;
        node(&editor.tree(), "PrefabRemovedComp_sprite")?;
        editor.click("RevertRemovedComp_sprite")?;
        require(editor.scene() == before, "ghost row did not restore source sprite and keys")?;
        editor.history_is(4, 0, true)?;
        editor.shortcut(KeyCode::KeyZ);
        require(editor.scene() == missing, "component restoration is not independently undoable")?;
        editor.shortcut(KeyCode::KeyY);
        require(editor.scene() == before, "component restoration is not independently redoable")?;

        editor.select(200)?;
        editor.click("PrefabUnpackBtn")?;
        require(find(&editor.tree(), "InspPrefabBanner").is_none(), "Unpack kept the source banner")?;
        let unlinked = editor.scene();
        for id in RIGHT { require(record(&unlinked, id)?.prefab_link.is_none(), format!("{id} remained linked after Unpack"))?; }
        for id in LEFT { require(record(&unlinked, id)? == record(&before, id)?, format!("Unpack changed other instance member {id}"))?; }
        pixels::identical(&[editor.capture(SIZES[0])?, editor.capture(SIZES[1])?], &initial)?;
        editor.history_is(5, 0, true)?;
        editor.shortcut(KeyCode::KeyZ);
        require(editor.scene() == before, "Unpack undo did not restore links and values")?;
        editor.history_is(4, 1, true)?;
        pixels::identical(&[editor.capture(SIZES[0])?, editor.capture(SIZES[1])?], &initial)
    })
}

pub(super) fn narrow_play(editor: &mut Editor, report: &mut Report) -> Result {
    let geometry = report.check(&["PF-10.geometry_keyboard"], || {
        editor.layout([1600, 900], 360.0);
        editor.open(DUAL)?;
        let root = editor.select(100)?;
        let scene = editor.scene();
        if record(&scene, 100)?.scale == [1.0; 3] { editor.scale_uniform(root)?; }
        editor.select(101)?;
        editor.color([1.0, 0.0, 0.0, 1.0])?;
        editor.number("CanvasEdit_OrderInLayer", "5")?;
        check_hit_group(&editor.tree(), "InspPrefabBanner", &["PrefabOverridesBtn", "PrefabRevertAllBtn", "PrefabRevertMenuBtn", "PrefabUnpackBtn"])?;
        editor.layout([880, 640], 200.0);
        editor.select(100)?;
        editor.field("Fold_Transform", "Scrub_Pos_X")?;
        let tree = editor.tree();
        let inspector = node(&tree, "InspectorOuter")?.computed_rect;
        require((inspector.width - 200.0).abs() < 0.01, format!("inspector is {} px", inspector.width))?;
        let actions = ["PrefabOverridesBtn", "PrefabRevertAllBtn", "PrefabRevertMenuBtn", "PrefabUnpackBtn"];
        check_hit_group(&tree, "InspPrefabBanner", &actions)?;
        let first = node(&tree, actions[0])?.computed_rect;
        let last = node(&tree, actions[3])?.computed_rect;
        require((super::editor::right(last) - first.x - 186.0).abs() < 0.01, "narrow banner action span must be 186 px")?;
        for (field, expected) in [("Pos", None), ("Scale", Some("RevertField_transform.scale"))] {
            let group = [format!("Scrub_{field}_X"), format!("Scrub_{field}_Y"), format!("Scrub_{field}_Z")];
            check_hit_group(&tree, "InspectorBody", &group.each_ref().map(String::as_str))?;
            let axis = node(&tree, &group[0])?.computed_rect;
            require(axis.width >= 58.0, format!("{field} axis width below 58 px"))?;
            if let Some(id) = expected {
                require(axis.y >= super::editor::bottom(node(&tree, id)?.computed_rect) - 0.01, "Scale axes overlap the title/revert row")?;
            }
        }

        editor.select(101)?;
        editor.field("Fold_Sprite", "OpenColor_Sprite")?;
        // Enter the Inspector through a real pointer action, then let normal Tab
        // navigation reveal the stacked heading and controls in the same frame.
        editor.click("PrefabOverridesBtn")?;
        editor.key(KeyCode::Escape);
        let order_revert = "RevertField_sprite.order_in_layer";
        let mut tree = editor.tree();
        let count = editor.state.prefab_ui.tab_order.borrow().len();
        for _ in 0..count {
            if focus(editor) == Some(order_revert) { break; }
            editor.key(KeyCode::Tab);
            tree = editor.tree();
        }
        require(focus(editor) == Some(order_revert), "Tab could not reach Order in Layer revert")?;
        let caption = node(&tree, "OrderInLayerRow::lbl")?.computed_rect;
        let controls = node(&tree, "OrderInLayerRow::controls")?.computed_rect;
        let revert = node(&tree, order_revert)?;
        require(revert.style.border_width > 0.0 && revert.style.border_color == crate::theme_ext::pk::PINK,
            "Order in Layer revert lost its focus ring")?;
        require(caption.width > 0.0 && super::editor::right(caption) <= revert.computed_rect.x + 0.01
            && super::editor::bottom(caption).max(super::editor::bottom(revert.computed_rect)) <= controls.y + 0.01,
            "Order in Layer heading overlaps its revert or the input row")?;
        let color = node(&tree, "OpenColor_Sprite")?.computed_rect;
        require(color.width >= 102.0, format!("Color input is {} px", color.width))?;
        check_hit_group(&tree, "InspectorBody", &["OpenColor_Sprite", "RevertField_sprite.color", "CanvasEdit_OrderInLayer", "OrderDecBtn", "OrderIncBtn", "RevertField_sprite.order_in_layer"])?;
        for (_, widget) in tree.iter().filter(|(_, widget)| widget.name.ends_with("::ovr_bar")) {
            require(widget.computed_rect.width == 3.0 && widget.style.corner_radius == 0.0 && widget.style.hit_test_transparent, "override strip geometry or hit mode changed")?;
        }

        // Establish Inspector keyboard focus through the actual toggle; then navigate using key events.
        editor.click("PrefabOverridesBtn")?;
        editor.key(KeyCode::Escape);
        require(focus(editor) == Some("PrefabOverridesBtn"), "Escape did not return to the toggle")?;
        editor.keys(KeyCode::Tab, winit::keyboard::ModifiersState::SHIFT);
        editor.key(KeyCode::Tab);
        require(focus(editor) == Some("PrefabOverridesBtn"), "reverse/forward Tab did not return to the toggle")?;
        editor.key(KeyCode::Enter);
        let popup = editor.tree();
        let bounds = node(&popup, "PrefabOverridesPopup")?.computed_rect;
        require((bounds.width - 192.0).abs() < 0.01 && super::editor::right(bounds) <= super::editor::right(inspector) + 0.01,
            format!("narrow popup rectangle {bounds:?} outside Inspector {inspector:?}"))?;
        let actions: Vec<_> = popup.iter().filter_map(|(_, widget)| (widget.name.starts_with("PrefabOvrRevert_") && matches!(widget.kind, me_ui::WidgetKind::Button { .. })).then_some(widget.name.as_str())).collect();
        require(!actions.is_empty(), "no popup row revert controls")?;
        check_hit_group(&popup, "PrefabOverridesPopup", &actions)?;
        let rows = editor.state.prefab_ui.popup_rows.borrow();
        let [(first, _), (second, _), ..] = rows.as_slice() else { return Err("popup needs two focusable differences".into()); };
        let [first, second] = [first.clone(), second.clone()];
        drop(rows);
        let ring = &node(&popup, &first)?.style;
        require(ring.border_width > 0.0 && ring.border_color == crate::theme_ext::pk::PINK, "popup opening did not highlight its first difference")?;
        editor.key(KeyCode::ArrowDown);
        require(focus(editor) == Some(second.as_str()), "Down did not focus the next difference")?;
        editor.key(KeyCode::ArrowUp);
        require(focus(editor) == Some(first.as_str()), "Up did not return to the first difference")?;
        editor.key(KeyCode::Escape);
        require(focus(editor) == Some("PrefabOverridesBtn") && find(&editor.tree(), "PrefabOverridesPopup").is_none(), "popup did not close and return focus")?;

        let tab_count = editor.state.prefab_ui.tab_order.borrow().len();
        for _ in 0..tab_count {
            if focus(editor) == Some("RevertField_sprite.color") { break; }
            editor.key(KeyCode::Tab);
            editor.tree();
        }
        require(focus(editor) == Some("RevertField_sprite.color"), "Tab could not reach Color revert")?;
        let before_revert = editor.scene();
        editor.key(KeyCode::Enter);
        editor.tree();
        require(crate::inspector_panel::prefab::prefab_ops::keyboard_target(&editor.state).as_deref() == Some("OpenColor_Sprite"),
            "revert did not return focus to the color input")?;
        require(editor.scene() != before_revert, "keyboard revert did not change the scene")?;
        editor.shortcut(KeyCode::KeyZ);
        require(editor.scene() == before_revert, "keyboard field revert is not one-step undoable")
    });
    let playback = report.check(&["PF-10.play_stop"], || {
        editor.layout([880, 640], 200.0);
        editor.open(DUAL)?;
        editor.select(101)?;
        editor.color([1.0, 0.0, 0.0, 1.0])?;
        let before_play = editor.scene();
        let history = editor.history_receipt();
        let frames = [editor.capture(SIZES[0])?, editor.capture(SIZES[1])?];
        editor.click("PlayButton")?;
        require(editor.state.is_playing, "Play control did not enter Play")?;
        editor.select(101)?;
        let tree = editor.tree();
        node(&tree, "InspPrefabBanner::play")?;
        require(!editor.state.prefab_ui.tab_order.borrow().iter().any(|id| id == "RevertField_sprite.color"), "Play allowed focus on a disabled revert")?;
        editor.click("PlayButton")?;
        require(!editor.state.is_playing, "Play control did not Stop")?;
        require(editor.scene() == before_play && editor.history_receipt() == history, "Play/Stop changed edited state, dirty flag or undo/redo history")?;
        for ids in [LEFT, RIGHT] { binding(editor, ids)?; }
        pixels::identical(&[editor.capture(SIZES[0])?, editor.capture(SIZES[1])?], &frames)?;
        editor.shortcut(KeyCode::KeyZ);
        require(editor.history()[0] + 1 == history["undo"].as_u64().unwrap_or(0) as usize, "Ctrl+Z did not resume after Stop")
    });
    report.check(&["PF-10"], || geometry.and(playback))
}

fn focus(editor: &Editor) -> Option<&str> { editor.state.prefab_ui.keyboard.as_deref() }

fn check_hit_group(tree: &me_ui::UiTree, container: &str, controls: &[&str]) -> Result {
    use super::editor::{bottom, center, right};
    let outer = node(tree, container)?.computed_rect;
    let mut seen: Vec<(&str, me_ui::UiRect)> = Vec::new();
    for id in controls {
        let rect = node(tree, id)?.computed_rect;
        require(rect.width > 0.0 && rect.height > 0.0 && rect.x >= outer.x - 0.01 && rect.y >= outer.y - 0.01 &&
            right(rect) <= right(outer) + 0.01 && bottom(rect) <= bottom(outer) + 0.01, format!("{id} {rect:?} outside {container} {outer:?}"))?;
        let [x, y] = center(rect);
        let hit = crate::controls_ctx::hover_name(tree, x, y);
        require(hit == *id, format!("{id} center hit {hit:?}"))?;
        for &(other, previous) in &seen {
            let horizontal = right(rect).min(right(previous)) - rect.x.max(previous.x);
            let vertical = bottom(rect).min(bottom(previous)) - rect.y.max(previous.y);
            require(horizontal <= 0.01 || vertical <= 0.01, format!("{id} overlaps {other}"))?;
        }
        seen.push((*id, rect));
    }
    Ok(())
}
