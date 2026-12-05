use super::*;
use crate::{CanvasPrimitive, CanvasRuntime, CanvasViewport};
use me_ecs::ParentEntity;
use me_scene::{ContentFitMode, ContentSizeFitter, RectTransform, SceneName, UiButton, UiCanvas};

fn fixture() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-localization") }

#[test]
fn localization_resolves_waterfall_renamed_id_and_deduplicates_missing_parameters() {
    let mut world = World::new();
    install(&mut world, &fixture(), None, false);
    let table = world.resource::<LocalizationRuntime>().catalog.settings.tables[0].clone();
    let named = |key: &str| LocalizedTextBinding { enabled: true, key: key.into(), ..Default::default() };
    let button = world.spawn((UiText::default(), LocalizedTextBinding { table: Some(table), entry_id: Some(1), ..named("hud.confirm.old_key") })).id();
    let bonus = world.spawn((UiText::default(), named("hud.bonus_tip"))).id();
    let duplicate = world.spawn((UiText::default(), named("hud.bonus_tip"))).id();
    let missing = world.spawn((UiText::default(), named("hud.nonexistent"))).id();
    refresh(&mut world);
    refresh(&mut world);
    let texts = world.resource::<ResolvedCanvasTexts>();
    assert_eq!(texts.get(button).unwrap().text, "CONFIRM ORDER");
    assert_eq!(texts.get(button).unwrap().key, "hud.btn_confirm");
    assert_eq!(texts.get(button).unwrap().level, 1);
    assert_eq!(texts.get(bonus).unwrap().text, "Bonus: {bonus} GP");
    assert_eq!(texts.get(duplicate), texts.get(bonus));
    assert_eq!(texts.get(missing).unwrap().text, "[!hud.nonexistent]");
    assert_eq!(texts.warning_count(), 2);

    let mut runtime = world.resource_mut::<LocalizationRuntime>();
    assert!(runtime.set_locale("zh_tw"));
    assert!(!runtime.set_locale("xx-YY"));
    refresh(&mut world);
    let texts = world.resource::<ResolvedCanvasTexts>();
    assert_eq!(texts.get(button).unwrap().level, 2);
    assert_eq!(texts.get(button).unwrap().text, "确认");
    assert_eq!(texts.get(missing).unwrap().level, 5);
    let catalog = &world.resource::<LocalizationRuntime>().catalog;
    assert_eq!(catalog.resolve("es-MX", None, None, "status.server", "", |_| None).level, 4);
    // An active regional variant can rely on its parent, even when the variant is not a configured column.
    let parent = catalog.resolve("fr-CA", None, None, "control.dropdown.quest", "", |_| None);
    assert_eq!((parent.level, parent.locale.as_deref(), parent.text.as_str()), (3, Some("fr"), "Quete"));
}

#[test]
fn localization_quickjs_coalesces_before_canvas_layout_and_preserves_literal() {
    let mut world = World::new();
    let project = fixture();
    install(&mut world, &project, None, false);
    let canvas = world.spawn(UiCanvas::default()).id();
    let caption = world.spawn((ParentEntity(canvas), SceneName("Caption".into()), UiButton::default(),
        UiText { text: "An author fallback".into(), wrap: false, ..Default::default() },
        LocalizedTextBinding { enabled: true, key: "hud.btn_confirm".into(), ..Default::default() },
        RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], ..Default::default() },
        ContentSizeFitter { enabled: true, horizontal_fit: ContentFitMode::PreferredSize, vertical_fit: ContentFitMode::PreferredSize })).id();
    let session = me_script::ScriptSessionOptions::player(&project, None).with_adapter(me_scene::SceneScriptHost);
    me_script::begin_play_session(&mut world, session).unwrap();
    world.non_send_mut::<me_script::ScriptHost>().load_module(r#"
        const require = (condition) => { if (!condition) throw new Error('localization assertion'); };
        globalThis.changeLanguage = () => {
            require(Localization.getSupportedLocales().join(',') === 'en-US,fr-FR,zh-CN,zh-TW');
            require(Localization.setLocale('zh_cn'));
            require(Localization.setLocale('FR_fr'));
            require(!Localization.setLocale('???'));
            require(Localization.getLocale() === 'fr-FR');
        };
        globalThis.applyBinding = () => {
            const caption = ME.findEntityByName('Caption');
            ME.uiText.setLocalizationKey(caption, 'quest.desc');
            ME.uiText.setLocalizationParam(caption, 'gold', 27);
            ME.uiText.setLocalizationParam(caption, 'player', 'A{gold}');
            require(Localization.resolve('quest.desc', {player: 'A{gold}', gold: 27}).includes('A{gold}: ramassez 27'));
        };
        globalThis.failWrite = () => {
            Localization.setLocale('zh-CN');
            ME.uiText.clearLocalizationParams(ME.findEntityByName('Caption'));
            throw Error('discard callback writes');
        };
        globalThis.restoreLiteral = () => ME.setText(ME.findEntityByName('Caption'), 'An author fallback');
    "#).unwrap();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(440, 260, 1.0);
    let assertions = |runtime: &CanvasRuntime, world: &World, expected| {
        let label = runtime.draw_commands(world, |_, _, _| None).into_iter().find_map(|command| match command.primitive {
            CanvasPrimitive::Text { text, .. } if command.entity == caption => Some(text),
            _ => None,
        });
        assert_eq!(label, Some(expected));
        assert_eq!(world.get::<UiText>(caption).unwrap().text, "An author fallback");
    };
    runtime.layout_frame(&mut world, viewport);
    assertions(&runtime, &world, "CONFIRM ORDER");
    let wide = runtime.frame().node(caption).unwrap().target_rect;
    me_script::call_canvas_global_callback(&mut world, caption, "changeLanguage", 1).unwrap();
    assert_eq!(world.resource::<LocalizationRuntime>().locale_epoch, 0);
    runtime.layout_frame(&mut world, viewport);
    assertions(&runtime, &world, "CONFIRMER");
    assert_eq!(world.resource::<LocalizationRuntime>().locale_epoch, 1);
    let narrow = runtime.frame().node(caption).unwrap().target_rect;
    assert!(narrow.width < wide.width);
    assert!(runtime.frame().hit_test([narrow.x + narrow.width + 1.0, narrow.y + 1.0]).is_none());

    me_script::call_canvas_global_callback(&mut world, caption, "applyBinding", 1).unwrap();
    assert!(me_script::call_canvas_global_callback(&mut world, caption, "failWrite", 1).is_err());
    runtime.layout_frame(&mut world, viewport);
    let text = effective_ui_text(&world, caption).unwrap();
    assert!(text.contains("A{gold}: ramassez 27"));
    assert_eq!(world.resource::<LocalizationRuntime>().locale_epoch, 1);
    me_script::call_canvas_global_callback(&mut world, caption, "restoreLiteral", 1).unwrap();
    runtime.layout_frame(&mut world, viewport);
    assertions(&runtime, &world, "An author fallback");
    assert!(!world.get::<LocalizedTextBinding>(caption).unwrap().enabled);
}
