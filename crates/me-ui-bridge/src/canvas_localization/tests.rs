use super::*;
use crate::{CanvasPrimitive, CanvasRuntime, CanvasViewport};
use me_ecs::ParentEntity;
use me_scene::{ContentFitMode, ContentSizeFitter, RectTransform, SceneName, UiButton, UiCanvas};

fn fixture() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-localization") }

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn localization_layout_uses_current_catalog_until_background_scan_finishes() {
    let project = std::env::temp_dir().join(format!("me-localization-watch-{}", std::process::id()));
    let mut settings = ProjectLocalizationSettings { supported_locales: vec!["en-US".into(), "fr-FR".into()], ..Default::default() };
    settings.save(&project).unwrap();
    let mut world = World::new();
    install(&mut world, &project, None, true);
    let original = Arc::clone(&world.resource::<LocalizationRuntime>().catalog);
    settings.supported_locales.push("zh-CN".into());
    settings.default_locale = "zh-CN".into();
    settings.save(&project).unwrap();
    world.resource_mut::<TableWatch>().next_scan = Instant::now();

    refresh(&mut world);
    assert!(world.resource::<TableWatch>().pending.is_some());
    assert!(Arc::ptr_eq(&original, &world.resource::<LocalizationRuntime>().catalog));
    assert!(world.resource_mut::<LocalizationRuntime>().set_locale("fr-FR"));

    let deadline = Instant::now() + Duration::from_secs(5);
    while !world.resource::<TableWatch>().pending.as_ref().unwrap().is_finished() {
        assert!(Instant::now() < deadline, "localization fixture scan did not complete");
        thread::sleep(Duration::from_millis(1));
    }
    refresh(&mut world);
    let runtime = world.resource::<LocalizationRuntime>();
    assert_eq!(runtime.catalog.settings.default_locale, "zh-CN");
    assert_eq!(runtime.active_locale(), "fr-FR");
    assert!(world.resource::<TableWatch>().pending.is_none());
    fs::remove_dir_all(project).unwrap();
}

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

#[test]
fn localization_fixture_wraps_parameter_edit_on_same_frame() {
    let project = fixture();
    let mut world = World::new();
    install(&mut world, &project, None, false);
    let gpu = me_gpu::GpuDevice::new_headless(Default::default()).unwrap();
    let mut atlas = me_gpu::GlyphAtlas::new(&gpu, 512);
    let fonts = me_asset::FontAssetIndex::scan(&project).unwrap();
    let settings = me_project::ProjectFontSettings::load(&project).unwrap();
    world.insert_resource(crate::CanvasFontAssets::new(Arc::new(fonts), settings, &gpu, &mut atlas));
    let scene = me_scene_importer::load_scene_ron(&project.join("assets/scenes/Main.mscene.ron")).unwrap();
    me_scene::format::restore_scene_snapshot(&mut world, &scene);
    let quest = world.query::<(Entity, &SceneName)>().iter(&world).find(|(_, name)| name.0 == "Content").unwrap().0;
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(1280, 720, 1.0);
    runtime.layout_frame(&mut world, viewport);
    let english = plain_text_layout(&world, runtime.frame(), quest).unwrap();
    let mut text_engine = me_ui::TextEngine::new();
    let mut draw = |world: &World, runtime: &CanvasRuntime, atlas: &mut me_gpu::GlyphAtlas| {
        let mut stream = Vec::new();
        runtime.append_primitives(world, &gpu, atlas, &mut text_engine, |_, _, _| None, &mut stream);
        assert!(!stream.is_empty());
    };
    draw(&world, &runtime, &mut atlas);
    assert!(atlas.upload_count() > 0);
    world.resource_mut::<LocalizationRuntime>().set_locale("zh-CN");
    runtime.layout_frame(&mut world, viewport);
    let lines = |world: &World, runtime: &CanvasRuntime| {
        let display = effective_ui_text(world, quest).unwrap();
        let layout = plain_text_layout(world, runtime.frame(), quest).unwrap();
        plain_text_lines(display, &layout).into_iter().map(|(text, width)| (text.to_owned(), width)).collect::<Vec<_>>()
    };
    assert_eq!(lines(&world, &runtime), [("任务 Hero 收集".to_owned(), 130.0), ("120 金币".to_owned(), 75.0)]);
    world.get_mut::<LocalizedTextBinding>(quest).unwrap().params.insert("player".into(), LocalizedParamValue::Text("A{gold}".into()));
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(effective_ui_text(&world, quest).unwrap(), "任务 A{gold} 收集 120 金币");
    assert_eq!(lines(&world, &runtime), [("任务 A{gold}".to_owned(), 120.0), ("收集 120 金币".to_owned(), 120.0)]);
    draw(&world, &runtime, &mut atlas);
    world.get_mut::<LocalizedTextBinding>(quest).unwrap().params.insert("player".into(), LocalizedParamValue::Text("Hero".into()));
    let counts = |runtime: &CanvasRuntime| runtime.frame().with_layout_text(|engine| engine.canvas_layout_counts());
    let before = counts(&runtime);
    let publications = world.resource::<ResolvedCanvasTexts>().locale_publications();
    let uploads = atlas.upload_count();
    for locale in ["en-US", "fr-FR", "zh-CN", "en-US"] {
        assert!(world.resource_mut::<LocalizationRuntime>().set_locale(locale));
        assert_eq!(counts(&runtime), before);
        assert_eq!(atlas.upload_count(), uploads);
    }
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(world.resource::<ResolvedCanvasTexts>().locale_publications(), publications + 1);
    draw(&world, &runtime, &mut atlas);
    assert_eq!(atlas.upload_count(), uploads);
    assert_eq!(counts(&runtime)[1], before[1]);
    assert!(counts(&runtime)[0] > before[0]);
    assert!(Arc::ptr_eq(&english, &plain_text_layout(&world, runtime.frame(), quest).unwrap()));
    let after = counts(&runtime);
    eprintln!("LC-04 same-frame lines 120/120 px; LC-05 cache hits +{}, shapes +{}, atlas uploads +{}, locale publications +1", after[0] - before[0], after[1] - before[1], atlas.upload_count() - uploads);
}
