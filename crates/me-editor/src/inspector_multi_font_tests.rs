use super::*;
use crate::font_watcher::{self, FontRef, MAX_FALLBACKS};
use crate::inspector_font_ui::{self as fonts, Placement, Target};
use me_scene::{UiText, UiTextOverflow};

const PICK: &str = "UiTextFontPickBtn";
const ADD: &str = "UiTextFbAddBtn";

fn texts(width: f32) -> (Probe, Project, [Entity; 2], [FontRef; 3]) {
    let mut p = Probe::empty(width);
    let project = p.project();
    let fonts = ["Alpha", "Beta", "Gamma"].map(|name| {
        let path = format!("assets/{name}.ttf");
        std::fs::write(project.0.join(&path), include_bytes!("../../me-ui/assets/fonts/lucide.ttf")).unwrap();
        let meta = me_asset::AssetMeta::for_path(&path, me_asset::ImporterKind::Font);
        meta.write(&project.0.join(&path)).unwrap();
        FontRef { path, guid: Some(meta.guid) }
    });
    font_watcher::mount_test_index(&mut p.app, &project.0);
    assert_eq!(font_watcher::backend(&p.app).unwrap().choices(&p.app).len(), 3);
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    let pair = [p.entity, p.object("Other")];
    let first = UiText { text: "标题".into(), font: Some(fonts[0].clone()), fallback_fonts: vec![fonts[1].clone(), fonts[2].clone()], font_size: 38.0, ..Default::default() };
    let last = UiText { text: "Value".into(), font_size: 15.0, fallback_fonts: vec![fonts[2].clone()], ..Default::default() };
    p.app.world.entity_mut(pair[0]).insert((first, UiTextOverflow::Clip, me_scene::LocalizedTextBinding { enabled: true, ..Default::default() }));
    p.app.world.entity_mut(pair[1]).insert(last);
    select(&mut p, &pair);
    p.state.scene_dirty = false;
    (p, project, pair, fonts)
}

fn read(p: &Probe, pair: [Entity; 2]) -> [UiText; 2] { pair.map(|e| p.app.world.get::<UiText>(e).unwrap().clone()) }

fn choose(p: &mut Probe, field: &str, query: &str) {
    p.click(field);
    assert!(fonts::picker::active(&p.state));
    p.input.handle_ime_commit(query, &mut p.state);
    p.tap(KeyCode::ArrowDown);
    p.tap(KeyCode::Enter);
    assert!(!fonts::picker::active(&p.state));
}

#[test]
fn mixed_fonts_use_real_asset_picker_keep_local_properties_and_reopen() {
    for width in [200.0, 320.0, 440.0] {
        let (mut p, _project, pair, fonts) = texts(width);
        let tree = p.tree();
        assert_eq!(text(&tree, "UiTextFontPickBtn::lbl"), "—");
        assert_eq!(text(&tree, "UiTextFbPick_0::lbl"), "—");
        assert!(visible(&tree, "UiTextFbSharedSlots") && !visible(&tree, "UiTextFbPick_1"));
        assert!(matches!(node(&tree, "UiTextFontPingBtn").kind, WidgetKind::Panel));
        let before = read(&p, pair);
        choose(&mut p, PICK, "Beta.ttf");
        let after = read(&p, pair);
        for (index, text) in after.iter().enumerate() {
            assert_eq!(text.font.as_ref(), Some(&fonts[1]));
            assert_eq!(text.fallback_fonts, [fonts[2].clone()]);
            assert_eq!(text.text, before[index].text);
            assert_eq!(text.font_size, before[index].font_size);
        }
        assert_eq!(p.history(), (1, 0));
        choose(&mut p, PICK, "Beta.ttf");
        assert_eq!(p.history(), (1, 0));
        p.undo();
        assert_eq!(read(&p, pair), before);
        p.redo();
        p.click("UiTextFontResetBtn");
        assert!(read(&p, pair).iter().all(|text| text.font.is_none()));
        p.undo();
        assert_eq!(read(&p, pair), after);
        assert_eq!(p.app.world.get::<UiTextOverflow>(pair[0]), Some(&UiTextOverflow::Clip));
        assert!(p.app.world.get::<me_scene::LocalizedTextBinding>(pair[0]).unwrap().enabled);
        p.save_reload("Other");
        assert_eq!(p.app.world.get::<UiText>(p.entity), Some(&after[1]));
        p.state.select_by_name(&mut p.app, "Edit Target");
        assert_eq!(p.app.world.get::<UiText>(p.state.selected.unwrap()), Some(&after[0]));
    }
}

#[test]
fn fallback_slots_edit_only_common_indices_reorder_per_object_and_enforce_capacity() {
    let (mut p, _project, pair, [a, b, c]) = texts(200.0);
    let before = read(&p, pair);
    p.command("UiTextFbUp_1");
    p.command("UiTextFbDown_0");
    p.command("UiTextFbRemove_1");
    p.command("UiTextFbPick_1");
    assert_eq!(p.state.open_menu, OpenMenu::None);
    assert_eq!(p.history(), (0, 0));
    choose(&mut p, ADD, "Alpha.ttf");
    assert_eq!(read(&p, pair).map(|v| v.fallback_fonts), [vec![b.clone(), c.clone()], vec![c.clone(), a.clone()]]);
    p.click("UiTextFbDown_0");
    assert_eq!(read(&p, pair).map(|v| v.fallback_fonts), [vec![c.clone(), b.clone()], vec![a.clone(), c.clone()]]);
    p.click("UiTextFbRemove_1");
    assert_eq!(read(&p, pair).map(|v| v.fallback_fonts), [vec![c], vec![a]]);
    choose(&mut p, "UiTextFbPick_0", "Beta.ttf");
    assert!(read(&p, pair).iter().all(|v| v.fallback_fonts == [b.clone()]));
    p.click("UiTextFbClearAllBtn");
    assert!(read(&p, pair).iter().all(|v| v.fallback_fonts.is_empty()));
    assert_eq!(p.history(), (5, 0));
    for _ in 0..5 { p.undo(); }
    assert_eq!(read(&p, pair), before);
    p.app.world.get_mut::<UiText>(pair[0]).unwrap().fallback_fonts = (0..MAX_FALLBACKS).map(|i| FontRef { path: format!("assets/Missing{i}.ttf"), guid: None }).collect();
    p.command(ADD);
    assert!(!fonts::picker::active(&p.state));
    fonts::choose(&mut p.state, &mut p.app, Target::Text(pair[1], Placement::Add), Some(b));
    assert_eq!(p.history(), (0, 5));
    assert_eq!(read(&p, pair)[1], before[1]);
}

#[test]
fn font_drops_preserve_original_selection_and_revision_and_allow_pinned_edits() {
    let (mut p, project, pair, fonts) = texts(320.0);
    let other = p.object("Other Group");
    p.app.world.entity_mut(other).insert(UiText::default());
    let path = project.0.join(&fonts[0].path);
    let before = read(&p, pair);
    for reason in 0..4 {
        project_maps::drag_to_field(&mut p, &path, PICK);
        match reason {
            0 => select(&mut p, &[other, pair[1]]),
            1 => p.state.refresh_assets(),
            2 => p.tap(KeyCode::Escape),
            _ => { p.state.locked_entities.insert(pair[0].to_bits()); }
        }
        p.release();
        p.state.locked_entities.clear();
        select(&mut p, &pair);
        assert_eq!(p.history(), (0, 0));
        assert_eq!(read(&p, pair), before);
    }
    p.click("InspLockBtn");
    select(&mut p, &[other]);
    project_maps::drag_to_field(&mut p, &path, PICK);
    p.release();
    assert!(read(&p, pair).iter().all(|v| v.font.as_ref() == Some(&fonts[0])));
    project_maps::drag_to_field(&mut p, &project.0.join(&fonts[1].path), "UiTextFbPick_0");
    p.release();
    assert!(read(&p, pair).iter().all(|v| v.fallback_fonts[0] == fonts[1]));
    assert_eq!(p.history(), (2, 0));
    assert_eq!(p.app.world.get::<UiText>(other), Some(&UiText::default()));
    p.undo();
    p.undo();
    assert_eq!(read(&p, pair), before);
}

#[test]
fn font_picker_does_not_retarget_or_steal_enter_after_selecting_a_numeric_field() {
    let (mut p, _project, pair, fonts) = texts(320.0);
    let before = read(&p, pair);
    p.click(PICK);
    select(&mut p, &pair[1..]);
    assert!(!fonts::picker::active(&p.state));
    select(&mut p, &pair);
    p.click(PICK);
    p.state.locked_entities.insert(pair[0].to_bits());
    p.tap(KeyCode::ArrowDown);
    p.tap(KeyCode::Enter);
    assert_eq!(read(&p, pair), before);
    p.state.locked_entities.clear();
    p.state.is_paused = true;
    fonts::choose(&mut p.state, &mut p.app, Target::Text(pair[1], Placement::Primary), Some(fonts[1].clone()));
    p.state.is_paused = false;
    assert_eq!(p.history(), (0, 0));
    p.click(PICK);
    p.tap(KeyCode::Escape);
    enter(&mut p, "CanvasEdit_UiFontSize", "28");
    assert!(read(&p, pair).iter().all(|text| text.font_size == 28.0));
    assert_eq!(p.history(), (1, 0));
    assert_eq!(p.state.open_menu, OpenMenu::None);
}
