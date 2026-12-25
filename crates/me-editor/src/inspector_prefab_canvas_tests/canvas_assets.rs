use super::*;
use me_base::FontAssetRef;
use me_scene::{CanvasSpriteRef, CanvasSpriteSlots, SelectableTransition, UiButton, UiText, UiToggle};

const FONT: &str = "ui_text.font";
const FALLBACKS: &str = "ui_text.fallback_fonts";
const BUTTON_MODE: &str = "ui_button.transition";
const BUTTON_BANK: &str = "ui_button.sprites";
const TOGGLE_MODE: &str = "ui_toggle.transition";
const OFF_BANK: &str = "ui_toggle.sprites";
const ON_BANK: &str = "ui_toggle.on_sprites";

fn font(path: &str) -> FontAssetRef { FontAssetRef { guid: None, path: path.into() } }

fn sprite(path: &str, slice_id: u32) -> CanvasSpriteRef { CanvasSpriteRef { guid: None, path: path.into(), slice_id } }

fn edit(editor: &mut Inspector, entity: Entity, key: &str, value: &impl serde::Serialize) {
    assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, key, value));
}

fn locate_override(editor: &mut Inspector, width: f32, entity: Entity, key: &str) -> UiTree {
    click(editor, width, "PrefabOverridesBtn", MouseButton::Left);
    let item = super::super::super::inspector_prefab_popup::item_id(&editor.app, entity, key);
    click(editor, width, &item, MouseButton::Left);
    editor.tree(width)
}

fn context(editor: &mut Inspector, width: f32, control: &str, key: &str) {
    click(editor, width, control, MouseButton::Right);
    assert_eq!(editor.state.prefab_ui.target.as_deref(), Some(key), "{control}");
}

#[test]
fn canvas_font_overrides_mark_only_authored_references_and_locate_empty_fallbacks() {
    let source = UiText { font: Some(font("Primary.ttf")), fallback_fonts: vec![font("Fallback.ttf")], ..Default::default() };
    let (mut editor, left, right) = pair(source.clone());
    let width = 200.0;
    let inherited = editor.tree(width);
    for id in ["UiTextFontRow::override_bar", "UiTextFontRow::ovr_bar", "FontStackHeader::ovr_bar"] {
        assert!(find_rect(&inherited, id).is_none(), "{id}");
    }

    edit(&mut editor, left, FALLBACKS, &Vec::<FontAssetRef>::new());
    editor.state.canvas_fields_folded.extend(["Fold_UiText", "Fold_UiTextConfigured", "Fold_UiTextExtra"]);
    editor.state.font_ui.local_folded = true;
    let tree = locate_override(&mut editor, width, left, FALLBACKS);
    assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some("Fold_UiTextFallbacks"));
    assert!(!editor.state.font_ui.local_folded);
    assert!(find_rect(&tree, "UiTextFbAddBtn").is_some());
    assert!(find_rect(&tree, "FontStackHeader::ovr_bar").is_some());
    assert!(find_rect(&tree, "UiTextFontRow::ovr_bar").is_none());
    hit_row(&tree, &["Fold_UiTextFallbacks", "RevertField_ui_text.fallback_fonts"]);

    edit(&mut editor, left, FONT, &None::<FontAssetRef>);
    let tree = locate_override(&mut editor, width, left, FONT);
    assert!(find_rect(&tree, "UiTextFontRow::ovr_bar").is_some());
    editor.click(&tree, "UiTextFontPickBtn", MouseButton::Right);
    assert_eq!(editor.state.prefab_ui.target.as_deref(), Some(FONT));
    click(&mut editor, width, "FieldCtx_RevertField", MouseButton::Left);
    assert_eq!(changed(&editor, left), [FALLBACKS]);
    let text = editor.app.world.get::<UiText>(left).unwrap();
    assert_eq!(text.font, source.font);
    assert!(text.fallback_fonts.is_empty());
    click(&mut editor, width, "RevertField_ui_text.fallback_fonts", MouseButton::Left);
    assert_eq!(editor.app.world.get::<UiText>(left).unwrap().fallback_fonts, source.fallback_fonts);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(changed(&editor, left), [FALLBACKS]);
    assert!(changed(&editor, right).is_empty());
}

#[test]
fn canvas_toggle_sprite_swap_targets_each_bank_and_reverts_hidden_slots() {
    for width in [200.0, 320.0] {
        let (mut editor, left, right) = pair((UiToggle::default(), UiImage::default()));
        let off = CanvasSpriteSlots { normal: Some(sprite("Off.png", 1)), ..Default::default() };
        let on = CanvasSpriteSlots { disabled: Some(sprite("On.png", 2)), ..Default::default() };
        edit(&mut editor, left, TOGGLE_MODE, &SelectableTransition::SpriteSwap);
        edit(&mut editor, left, OFF_BANK, &off);
        edit(&mut editor, left, ON_BANK, &on);
        let history = editor.undo_len();

        for (control, field) in [("SwapToggleMode", TOGGLE_MODE), ("SwapToggleSlot0", OFF_BANK), ("SwapToggleClear0", OFF_BANK),
            ("SwapToggleSlot4", OFF_BANK), ("SwapToggleSlot5", ON_BANK), ("SwapToggleClear9", ON_BANK), ("SwapToggleSlot9", ON_BANK)] {
            context(&mut editor, width, control, field);
            editor.state.close_menus();
        }
        for control in ["SwapToggleState", "SwapToggleOff", "SwapToggleOn"] {
            click(&mut editor, width, control, MouseButton::Right);
            assert_ne!(editor.state.open_menu, OpenMenu::PrefabFieldContext, "{control}");
        }
        click(&mut editor, width, "SwapToggleOn", MouseButton::Left);
        click(&mut editor, width, "SwapToggleState", MouseButton::Left);
        click(&mut editor, width, "CanvasPick_SwapToggleState_3", MouseButton::Left);
        assert_eq!(editor.undo_len(), history);
        assert!(!editor.app.world.get::<UiToggle>(left).unwrap().is_on);
        assert_eq!(changed(&editor, left), [ON_BANK, OFF_BANK, TOGGLE_MODE]);

        context(&mut editor, width, "SwapToggleClear9", ON_BANK);
        click(&mut editor, width, "FieldCtx_RevertField", MouseButton::Left);
        assert_eq!(editor.app.world.get::<UiToggle>(left).unwrap().sprites, off);
        assert_eq!(editor.app.world.get::<UiToggle>(left).unwrap().on_sprites, CanvasSpriteSlots::default());
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!(editor.app.world.get::<UiToggle>(left).unwrap().on_sprites, on);
        click(&mut editor, width, "RevertField_ui_toggle.transition", MouseButton::Left);

        let tree = locate_override(&mut editor, width, left, ON_BANK);
        assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some("RevertField_ui_toggle.on_sprites"));
        assert!(find_rect(&tree, "SwapToggleSlot5").is_none());
        assert!(find_rect(&tree, "SwapToggleSlots0::ovr_bar").is_some());
        assert!(find_rect(&tree, "SwapToggleSlots1::ovr_bar").is_some());
        click(&mut editor, width, "Color_ToggleNormal", MouseButton::Right);
        assert_ne!(editor.state.open_menu, OpenMenu::PrefabFieldContext);
        click(&mut editor, width, "RevertField_ui_toggle.on_sprites", MouseButton::Left);
        let toggle = editor.app.world.get::<UiToggle>(left).unwrap();
        assert_eq!(toggle.transition, SelectableTransition::ColorTint);
        assert_eq!(toggle.sprites, off);
        assert_eq!(toggle.on_sprites, CanvasSpriteSlots::default());
        assert_eq!(changed(&editor, left), [OFF_BANK]);
        assert!(changed(&editor, right).is_empty());
    }
}

#[test]
fn canvas_button_sprite_bank_applies_from_override_list_without_transition() {
    let (mut editor, left, right) = pair((UiButton::default(), UiImage::default()));
    let source = editor.project.asset("Canvas.prefab.ron");
    let slots = CanvasSpriteSlots { normal: Some(sprite("Normal.png", 1)), disabled: Some(sprite("Disabled.png", 2)), ..Default::default() };
    edit(&mut editor, left, BUTTON_MODE, &SelectableTransition::SpriteSwap);
    edit(&mut editor, left, BUTTON_BANK, &slots);
    context(&mut editor, 200.0, "SwapButtonSlot4", BUTTON_BANK);
    editor.state.close_menus();
    context(&mut editor, 200.0, "SwapButtonMode", BUTTON_MODE);
    editor.state.close_menus();

    let history = editor.undo_len();
    click(&mut editor, 200.0, "PrefabOverridesBtn", MouseButton::Left);
    let item = super::super::super::inspector_prefab_popup::item_id(&editor.app, left, BUTTON_BANK);
    let apply_id = format!("PrefabOvrApply_{}", item.strip_prefix("PrefabOvrItem_").unwrap());
    click(&mut editor, 200.0, &apply_id, MouseButton::Left);
    click(&mut editor, 200.0, apply::CONFIRM, MouseButton::Left);
    assert!(apply::writing(&editor.state));
    apply::finish_write(&mut editor.state, &mut editor.app);
    let prefab: PrefabAsset = ron::from_str(&fs::read_to_string(source).unwrap()).unwrap();
    let stored = prefab.entities.iter().find_map(|entity| entity.ui_button.as_ref()).unwrap();
    assert_eq!(stored.transition, SelectableTransition::ColorTint);
    assert_eq!(stored.sprites, slots);
    assert_eq!(editor.undo_len(), history);
    assert_eq!(changed(&editor, left), [BUTTON_MODE]);
    assert!(changed(&editor, right).is_empty());
}
