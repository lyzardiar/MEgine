use super::*;

fn label_fits(tree: &UiTree, id: &str) {
    let label = node(tree, id);
    let WidgetKind::Label { text, font_size } = &label.kind else { panic!("{id} is not text"); };
    let width = crate::kit::measure(text, *font_size, label.style.font);
    assert!(width <= label.computed_rect.width + 0.1, "{id}: {text} takes {width}px in {}px", label.computed_rect.width);
}

#[test]
fn folded_component_switches_respect_read_only_state_and_undo() {
    use me_render::{SpotLight, sprite_skin::SpriteSkin2D};
    use me_scene::animation_2d::AnimationPlayer2D;
    let mut p = Probe::new(200.0, "HeroSphere", None);
    p.app.world.entity_mut(p.entity).insert((AnimationPlayer2D::default(), SpriteSkin2D::default(), SpotLight::default()));
    p.state.canvas_fields_folded.extend(["Fold_AnimPlayer2D", "Fold_SpriteSkin2D"]);
    p.state.fold_light = true;
    let values = |p: &Probe| [p.app.world.get::<AnimationPlayer2D>(p.entity).unwrap().enabled,
        p.app.world.get::<SpriteSkin2D>(p.entity).unwrap().enabled, p.app.world.get::<SpotLight>(p.entity).unwrap().enabled];
    let initial = values(&p);
    let history = p.history();
    for playing in [false, true] {
        p.state.is_playing = playing;
        if playing { p.state.locked_entities.clear(); } else { p.state.locked_entities.insert(p.entity.to_bits()); }
        for id in ["Chk_Anim2dEnabled", "Chk_Skin2dEnabled::readonly", "SpotEnabledToggle"] {
            assert!(matches!(node(&p.tree(), id).kind, WidgetKind::Panel), "{id}");
            p.click(id);
        }
        crate::inspector_skin2d::command("Chk_Skin2dEnabled", &mut p.state, &mut p.app);
        assert_eq!(values(&p), initial);
        assert_eq!(p.history(), history);
        assert!(p.state.fold_light && p.state.canvas_fields_folded.contains("Fold_AnimPlayer2D") && p.state.canvas_fields_folded.contains("Fold_SpriteSkin2D"));
    }
    p.state.is_playing = false;
    for (i, id) in ["Chk_Anim2dEnabled", "Chk_Skin2dEnabled", "SpotEnabledToggle"].into_iter().enumerate() {
        p.click(id);
        let mut expected = initial;
        expected[i] = !expected[i];
        assert_eq!(values(&p), expected, "{id}");
        assert_eq!(p.history(), (history.0 + 1, 0));
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(values(&p), initial);
    }
}

#[test]
fn component_titles_preserve_focus_hit_targets_and_material_colors() {
    use crate::inspector_style as style;
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::new(width, "HeroSphere", None);
        p.state.fold_material = false;
        p.app.world.get_mut::<me_render::MeshRenderer>(p.entity).unwrap().base_color = pk::INPUT;
        let tree = p.tree();
        for id in ["Fold_Transform", "Fold_MeshFilter", "Fold_Mesh"] {
            let head = node(&tree, id);
            near(head.computed_rect.height, 28.0);
            assert_eq!(head.style.fill_color, style::HEADER);
            assert_eq!(head.style.border_color, head.style.fill_color);
            assert!(head.accessible_label.is_some());
            label_fits(&tree, &format!("{id}::lbl"));
        }
        for id in ["Fold_Mesh", "MrEnabledToggle", "CompMenu_MeshRenderer"] {
            let target = rect(&tree, id);
            assert!(target.width >= 20.0 && target.height >= 20.0);
            let [x, y] = center(target);
            assert_eq!(hover_name(&tree, x, y), id);
        }
        near(rect(&tree, "MrMatHdr").height, 24.0);
        near(rect(&tree, "MrDynOccToggle").y, rect(&tree, "MrDynOccRow::lbl").y);
        label_fits(&tree, "InspMeshField::lbl");
        label_fits(&tree, &crate::asset_db::typed_material::drop_name(p.entity));
        assert_eq!(node(&tree, "OpenColor_Base::fill").style.fill_color, pk::INPUT);
        p.state.hovered = "Fold_Mesh".into();
        let hovered = p.tree();
        assert_eq!(node(&hovered, "Fold_Mesh").style.fill_color, style::HEADER_HOVER);
        p.click("Fold_Mesh");
        let folded = p.tree();
        assert!(crate::workspace::find_rect(&folded, "MrMatHdr").is_none());
        assert_eq!(node(&folded, "Fold_Mesh").style.border_color, pk::PINK);
        assert!(node(&folded, "Fold_Mesh").style.border_width >= 2.0);
        p.tap(KeyCode::Space);
        assert!(crate::workspace::find_rect(&p.tree(), "MrMatHdr").is_some());
    }
}

#[test]
fn inspector_shared_controls_transform() {
    for width in [368.0, 200.0] {
        let mut p = Probe::new(width, "HeroSphere", None);
        let tree = p.tree();
        let body = rect(&tree, "InspectorBody");
        near(body.width, width);
        let mut rows = Vec::new();
        for prefix in ["Pos", "Rot", "Scale"] {
            let axes = ["X", "Y", "Z"].map(|axis| {
                let id = format!("Scrub_{prefix}_{axis}");
                let axis_rect = rect(&tree, &id);
                let [x, y] = center(axis_rect);
                assert_eq!(hover_name(&tree, x, y), id);
                assert!(axis_rect.width >= 54.0 && axis_rect.x >= body.x + 7.9
                    && axis_rect.x + axis_rect.width <= body.x + body.width - 7.9, "{id}: {axis_rect:?} in {body:?}");
                near(axis_rect.height, 24.0);
                label_fits(&tree, &format!("{id}::v"));
                axis_rect
            });
            for pair in axes.windows(2) { assert!(pair[1].x - pair[0].x - pair[0].width >= 3.9); }
            label_fits(&tree, &format!("{prefix}_Row::lbl"));
            let label = rect(&tree, &format!("{prefix}_Row::lbl"));
            if width == 200.0 { near(axes[0].y - label.y, 19.0); } else { near(axes[0].y + 3.0, label.y); }
            rows.push(axes);
        }
        for pair in rows.windows(2) {
            for axis in 0..3 { near(pair[0][axis].x, pair[1][axis].x); }
            near(pair[1][0].y - bottom(pair[0][0]), if width == 200.0 { 25.0 } else { 5.0 });
        }
        let before = *p.app.world.get::<LocalTransform>(p.entity).unwrap();
        let history = p.history();
        p.click("Scrub_Pos_X");
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_Y"));
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_X"));
        p.replace_number("-");
        p.tap(KeyCode::Enter);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_X"));
        assert_eq!(p.state.numeric_draft, "-");
        let tree = p.tree();
        assert_eq!(node(&tree, "Scrub_Pos_X").style.border_color, pk::ERR);
        assert!(matches!(node(&tree, "Scrub_Pos_X::input").kind, WidgetKind::TextInput { .. }));
        assert!(crate::workspace::find_rect(&tree, "Scrub_Pos_X::caret").is_some());
        label_fits(&tree, "Pos_Error");
        assert_eq!(p.history(), history);
        assert_eq!(p.app.world.get::<LocalTransform>(p.entity).unwrap().translation, before.translation);
        assert!(!p.state.scene_dirty);
        p.tap(KeyCode::Escape);
        assert!(crate::workspace::find_rect(&p.tree(), "Pos_Error").is_none());
        p.click("Scrub_Pos_X");
        p.replace_number("4");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (history.0 + 1, 0));
        assert_eq!(p.app.world.get::<LocalTransform>(p.entity).unwrap().translation[0], 4.0);
        p.state.undo(&mut p.app).unwrap();
        assert_eq!(p.app.world.get::<LocalTransform>(p.entity).unwrap().translation, before.translation);
        p.state.redo(&mut p.app).unwrap();
        assert_eq!(p.app.world.get::<LocalTransform>(p.entity).unwrap().translation[0], 4.0);
        p.click("Scrub_Pos_X");
        p.click("Fold_Transform");
        let tree = p.tree();
        assert!(crate::workspace::find_rect(&tree, "Scrub_Pos_X").is_none());
        assert!(node(&tree, "Fold_Transform").style.border_width >= 2.0);
        assert!(!p.state.canvas_tab_order.borrow().1.iter().any(|(id, _)| id == "Scrub_Pos_X"));
        p.tap(KeyCode::Space);
        p.tree();
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.canvas_controls.focus.as_deref(), Some("CompMenu_Transform"));
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_X"));
    }
}

#[test]
fn locked_transform_edits_and_history_follow_the_inspector() {
    let mut p = Probe::new(368.0, "HeroSphere", None);
    let owner = p.entity;
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(owner);
    p.state.select_by_name(&mut p.app, "Sun");
    let selected = p.state.selected.unwrap();
    assert_ne!(owner, selected);
    assert_eq!(p.state.inspected_entity(), Some(owner));
    let local = |p: &Probe, e| *p.app.world.get::<LocalTransform>(e).unwrap();
    let initial = local(&p, owner);
    let other = local(&p, selected);
    let history = p.history().0;

    p.click("Scrub_Pos_X");
    p.replace_number("37");
    p.tap(KeyCode::Enter);
    let typed = local(&p, owner);
    assert_eq!(typed.translation[0], 37.0);
    assert_eq!(local(&p, selected), other);
    assert_eq!(p.history(), (history + 1, 0));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(local(&p, owner), initial);
    assert_eq!(local(&p, selected), other);
    p.state.redo(&mut p.app).unwrap();
    assert_eq!(local(&p, owner), typed);

    let tree = p.tree();
    let [x, y] = center(rect(&tree, "Scrub_Pos_Y"));
    for commit in [false, true] {
        p.input.cursor_px = [x, y];
        p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
        p.input.handle_cursor_moved(x + 25.0, y, Some(&tree), &mut p.state, &mut p.app);
        let preview = local(&p, owner);
        assert_eq!(preview.translation[1], typed.translation[1] + 0.5);
        assert_eq!(local(&p, selected), other);
        assert_eq!(p.history(), (history + 1, 0));
        if !commit { p.input.handle_window_focus_lost(&mut p.state, &mut p.app); }
        p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut p.state, &mut p.app, None);
        if commit {
            assert_eq!(local(&p, owner), preview);
            assert_eq!(p.history(), (history + 2, 0));
            p.state.undo(&mut p.app).unwrap();
        }
        assert_eq!(local(&p, owner), typed);
        assert_eq!(local(&p, selected), other);
        assert_eq!(p.state.selected, Some(selected));
    }

    p.click("Scrub_Pos_Z");
    p.replace_number("19");
    p.state.inspector_locked = false;
    p.input.handle_window_focus_lost(&mut p.state, &mut p.app);
    assert_eq!(p.history(), (history + 1, 1));
    assert_eq!(local(&p, owner), typed);
    assert_eq!(local(&p, selected), other);
}

#[test]
fn inspector_shared_controls_sprite() {
    let scene = "assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron";
    for width in [368.0, 200.0] {
        let mut p = Probe::new(width, "GemWest_FlipX", Some(scene));
        let tree = p.tree();
        near(rect(&tree, "InspectorBody").width, width);
        for id in ["SortingLayerPickBtnRow::lbl", "OrderInLayerRow::lbl"] { label_fits(&tree, id); }
        let order = rect(&tree, "CanvasEdit_OrderInLayer");
        let dec = rect(&tree, "OrderDecBtn");
        let inc = rect(&tree, "OrderIncBtn");
        let sprite = rect(&tree, "SpriteAssetPickBtn");
        let locate = rect(&tree, "SpritePingAssetBtn");
        assert!(order.width >= 64.0 && order.x + order.width <= dec.x && dec.x + dec.width <= inc.x);
        assert!(sprite.x + sprite.width <= locate.x);
        for button in [dec, inc, locate] { assert!(button.width >= 20.0 && button.height >= 20.0); }
        if width == 368.0 {
            near(sprite.x, rect(&tree, "OpenColor_Sprite").x);
            near(order.x, rect(&tree, "SortingLayerPickBtn").x);
            near(order.y - rect(&tree, "SortingLayerPickBtn").y, 29.0);
        } else {
            assert!(order.y >= bottom(rect(&tree, "OrderInLayerRow::lbl")));
        }
        let original = p.sprite().clone();
        let history = p.history();
        p.click("CanvasEdit_OrderInLayer");
        p.replace_number("999999999999");
        p.tap(KeyCode::Enter);
        assert_eq!(p.state.numeric_field.as_deref(), Some("OrderInLayer"));
        assert_eq!(p.state.numeric_draft, "999999999999");
        assert_eq!(p.sprite().order_in_layer, original.order_in_layer);
        assert_eq!(p.history(), history);
        assert!(!p.state.scene_dirty);
        label_fits(&p.tree(), "OrderInLayerError");
        p.tap(KeyCode::Escape);
        p.tree();
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.state.canvas_controls.focus.as_deref(), Some("SortingLayerPickBtn"));
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("OrderInLayer"));
        p.click("Fold_Sprite");
        assert!(crate::workspace::find_rect(&p.tree(), "CanvasEdit_OrderInLayer").is_none());
        assert_eq!(p.state.canvas_controls.focus.as_deref(), Some("Fold_Sprite"));
        p.tap(KeyCode::Enter);
        p.click("SpriteEnableToggle");
        assert_eq!(p.sprite().enabled, !original.enabled);
        p.click("CanvasEdit_OrderInLayer");
        p.replace_number("37");
        let history = p.history();
        p.tap(KeyCode::Enter);
        assert_eq!(p.sprite().order_in_layer, 37);
        assert_eq!(p.history(), (history.0 + 1, 0));

        let mut missing = original.clone();
        missing.sprite_guid = None;
        missing.sprite_path = "assets/missing/LongSpriteNameForInspectorSelection.png".into();
        p.app.world.entity_mut(p.entity).insert(missing);
        label_fits(&p.tree(), "SpriteAssetError");
        assert!(crate::inspector_2d::sprite_reference_tip(&p.app, &p.state, "SpriteAssetPickBtn").unwrap().contains("LongSpriteNameForInspectorSelection.png"));
        p.click("SpriteAssetPickBtn");
        assert_eq!(p.state.canvas_picker.as_deref(), Some("SpriteAssetPickBtn"));
        p.click("CanvasPick_SpriteAssetPickBtn_none");
        assert!(p.sprite().sprite_path.is_empty() && p.sprite().sprite_guid.is_none());
        assert!(crate::workspace::find_rect(&p.tree(), "SpriteAssetError").is_none());
        p.app.world.entity_mut(p.entity).insert(original);
        assert!(crate::workspace::find_rect(&p.tree(), "SpriteAssetError").is_none());
    }
}

#[test]
fn inspector_shared_controls_particles() {
    let scene = "assets/particles-2d/scenes/Main.mscene.ron";
    for width in [368.0, 200.0] {
        const LOOP: &str = "Particle2DLoop";
        const PREWARM: &str = "Particle2DPrewarm";
        const AWAKE: &str = "Particle2DAwake";
        const TIME: &str = "Particle2DField_bursts[0].time_seconds";
        const COUNT: &str = "Particle2DField_bursts[0].count";
        let mut p = Probe::new(width, "MainEmitter", Some(scene));
        let tree = p.tree();
        near(rect(&tree, "InspectorBody").width, width);
        label_fits(&tree, "Particle2DFoldComponent::lbl");
        if crate::workspace::find_rect(&tree, LOOP).is_none() { p.click("Particle2DFoldComponent"); }
        let tree = p.tree();
        if crate::workspace::find_rect(&tree, LOOP).is_none() { p.click("Particle2DFoldMain"); }
        let mut authored = p.particle().clone();
        authored.looping = true;
        authored.prewarm = true;
        p.app.world.entity_mut(p.entity).insert(authored.clone());
        let tree = p.tree();
        let check = rect(&tree, PREWARM);
        assert!(check.width >= 20.0 && check.height >= 20.0 && rect(&tree, LOOP).y < check.y && check.y < rect(&tree, AWAKE).y);
        let enabled = node(&tree, "Particle2DPrewarm::mark").style.fill_color;
        p.click(LOOP);
        let history = p.history();
        let disabled = p.tree();
        assert_ne!(node(&disabled, "Particle2DPrewarm::mark").style.fill_color, enabled);
        assert!(node(&disabled, PREWARM).style.hit_test_transparent);
        p.tap(KeyCode::Tab);
        assert_eq!(crate::inspector_particle_2d::focused_control(&p.state), Some(AWAKE));
        p.click_point(&disabled, center(rect(&disabled, PREWARM)), "");
        assert!(p.particle().prewarm);
        assert_eq!(p.history(), history);
        assert!(!p.particle().looping);
        p.click(LOOP);
        p.tree();
        p.tap(KeyCode::Tab);
        assert_eq!(crate::inspector_particle_2d::focused_control(&p.state), Some(PREWARM));
        let history = p.history();
        p.app.world.get_mut::<me_vfx::ParticleSystem2D>(p.entity).unwrap().trigger_only = true;
        p.tap(KeyCode::Space);
        assert!(p.particle().prewarm && p.particle().looping);
        assert_eq!(p.history(), history);
        {
            let mut particle = p.app.world.get_mut::<me_vfx::ParticleSystem2D>(p.entity).unwrap();
            particle.trigger_only = false;
        }

        let tree = p.tree();
        if crate::workspace::find_rect(&tree, TIME).is_none() { p.click("Particle2DFoldEmission"); }
        let current = p.particle().clone();
        p.state.scene_dirty = false;
        p.click(TIME);
        p.key(KeyCode::Digit9, ModifiersState::empty(), Some("999"));
        p.tap(KeyCode::Enter);
        assert_eq!(p.state.numeric_draft, "999");
        assert_eq!(p.particle(), &current);
        assert_eq!(p.history(), history);
        assert!(!p.state.scene_dirty);
        let tree = p.tree();
        let time = rect(&tree, TIME);
        let count = rect(&tree, COUNT);
        if width == 200.0 { near(count.y - bottom(time), 5.0); near(count.x, time.x); }
        else { near(count.y, time.y); }
        label_fits(&tree, "Particle2D::note-bursts[0].time_seconds-issue::text-0");
        p.tap(KeyCode::Escape);
        p.click(TIME);
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some(COUNT));
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.state.numeric_field.as_deref(), Some(TIME));
        p.replace_number("0.02");
        p.tap(KeyCode::Enter);
        assert_eq!(p.particle().bursts[0].time_seconds, 0.02);
        assert_eq!(p.history(), (history.0 + 1, 0));
        assert!(crate::workspace::find_rect(&p.tree(), "Particle2D::note-bursts[0].time_seconds-issue::text-0").is_none());
        p.click(TIME);
        p.click("Particle2DFoldEmission");
        assert!(crate::workspace::find_rect(&p.tree(), TIME).is_none());
        assert_eq!(crate::inspector_particle_2d::focused_control(&p.state), Some("Particle2DFoldEmission"));
        p.tap(KeyCode::Space);
        assert!(crate::workspace::find_rect(&p.tree(), TIME).is_some());
    }
}
