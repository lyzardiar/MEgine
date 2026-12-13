use super::*;
use crate::inspector_image_fill::gradient::{self, text::{DIRECTION, ENABLE, KEY, TAGS, TAGS_KEY}};
use me_ecs::World;
use me_scene::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, RectTransform, SceneName,
    UiImageGradientDirection, UiImageLinearGradient, UiInputField, UiText, capture_scene_document};

const START: &str = "UiTextGradientStart";
const END: &str = "UiTextGradientEnd";
const CONFIRM: &str = "UiImageGradientConfirm";

fn text(p: &Probe) -> &UiText { p.app.world.get::<UiText>(p.entity).unwrap() }

fn channel(p: &mut Probe, field: &str, value: &str) {
    p.click(field);
    p.replace_number(value);
}

#[test]
fn text_gradient_clicks_batch_rgba_and_round_trip_with_history() {
    for width in [200.0, 368.0] {
        let mut p = Probe::new(width, "Header_TitleText", Some(CANVAS));
        let original = UiText {
            text: "<color=#55aaff>Label</color>".into(), rich_text: true,
            color: [0.4, 0.5, 0.6, 0.7], ..Default::default()
        };
        p.app.world.entity_mut(p.entity).insert(original.clone());
        let before = p.history().0;
        p.click(TAGS);
        p.click(ENABLE);
        p.click(DIRECTION);
        p.click("UiTextGradientVertical");
        p.click("UiTextGradientReverse");

        let previous = text(&p).clone();
        p.click(END);
        channel(&mut p, "UiImageGradientB", "0.25");
        channel(&mut p, "UiImageGradientA", "0.75");
        assert_eq!(text(&p), &previous);
        p.tap(KeyCode::Escape);
        assert_eq!(p.history().0, before + 4);
        assert_eq!(text(&p), &previous);

        for (endpoint, values) in [(START, ["0.25", "0.5", "0.75", "0.125"]), (END, ["1", "0.75", "0.5", "0.25"])] {
            p.click(endpoint);
            for (id, value) in ["UiImageGradientR", "UiImageGradientG", "UiImageGradientB", "UiImageGradientA"].into_iter().zip(values) {
                channel(&mut p, id, value);
            }
            let depth = p.history().0;
            let saved = text(&p).linear_gradient;
            let owner = p.entity;
            let preview = gradient::with_scene_preview(&p.state, &mut p.app.world, |world| world.get::<UiText>(owner).unwrap().linear_gradient);
            assert_ne!(preview, saved);
            assert_eq!(text(&p).linear_gradient, saved);
            p.click(CONFIRM);
            assert_eq!(text(&p).linear_gradient, preview);
            assert_eq!(p.history().0, depth + 1);
        }

        let edited = UiText { linear_gradient: Some(UiImageLinearGradient {
            direction: UiImageGradientDirection::Vertical, reverse: true,
            start_color: [0.25, 0.5, 0.75, 0.125], end_color: [1.0, 0.75, 0.5, 0.25],
        }), override_color_tags: true, ..original.clone() };
        assert_eq!(text(&p), &edited);
        assert_eq!(p.history().0, before + 6);
        let doc = capture_scene_document(&mut p.app.world, "Text authoring");
        let id = me_scene::scene_record_id(&p.app.world, p.entity).unwrap();
        let decoded = me_scene::format::decode_scene_ron(&ron::ser::to_string(&doc).unwrap()).unwrap();
        let mut restored = World::new();
        let entities = me_scene::restore_scene_snapshot(&mut restored, &decoded);
        assert_eq!(restored.get::<UiText>(entities[&id]), Some(&edited));
        for _ in 0..6 { p.state.undo(&mut p.app).unwrap(); }
        assert_eq!(text(&p), &original);
        assert!(crate::workspace::find_rect(&p.tree(), START).is_none());
        for _ in 0..6 { p.state.redo(&mut p.app).unwrap(); }
        assert_eq!(text(&p), &edited);
    }
}

#[test]
fn text_gradient_rejects_stale_picker_tree_owner_and_driven_inputs() {
    let mut p = Probe::new(368.0, "Header_TitleText", Some(CANVAS));
    p.click(ENABLE);
    let saved = text(&p).clone();
    let before = p.history().0;
    p.click(START);
    channel(&mut p, "UiImageGradientA", "0.25");
    let old = p.tree();
    p.tap(KeyCode::Escape);
    p.click(END);
    channel(&mut p, "UiImageGradientA", "0.5");
    p.click_point(&old, center(rect(&old, CONFIRM)), CONFIRM);
    assert!(p.state.image_gradient_draft.is_some());
    assert_eq!(p.history().0, before);

    let ancestor = p.app.world.get::<me_ecs::ParentEntity>(p.entity).unwrap().0;
    p.state.locked_entities.insert(ancestor.to_bits());
    assert!(gradient::command(CONFIRM, &mut p.state, &mut p.app));
    assert!(p.state.image_gradient_draft.is_none());
    assert!(node(&p.tree(), ENABLE).style.hit_test_transparent);
    p.state.locked_entities.remove(&ancestor.to_bits());

    p.click(START);
    let input = p.app.world.spawn(UiInputField { on_value_changed: me_scene::InputTextBinding::SyncText {
        target_name: "Header_TitleText".into(), prefix: String::new(),
    }, ..Default::default() }).id();
    assert!(gradient::command(CONFIRM, &mut p.state, &mut p.app));
    assert!(crate::workspace::find_rect(&p.tree(), ENABLE).is_none());
    assert!(gradient::command(TAGS, &mut p.state, &mut p.app));
    p.app.world.entity_mut(input).remove::<UiInputField>();

    p.click(START);
    p.state.is_playing = true;
    assert!(gradient::command(CONFIRM, &mut p.state, &mut p.app));
    assert!(gradient::command(TAGS, &mut p.state, &mut p.app));
    p.state.is_playing = false;
    assert_eq!(text(&p), &saved);

    p.click(START);
    channel(&mut p, "UiImageGradientR", "0.25");
    p.app.world.get_mut::<UiText>(p.entity).unwrap().linear_gradient.as_mut().unwrap().reverse = true;
    assert!(gradient::command(CONFIRM, &mut p.state, &mut p.app));
    let retained = text(&p).linear_gradient.unwrap();
    assert!(retained.reverse);
    assert_eq!(retained.start_color, saved.linear_gradient.unwrap().start_color);
    let other = p.app.world.spawn((LocalTransform::IDENTITY, RectTransform::default(), UiText::default())).id();
    p.click(DIRECTION);
    let menu = p.tree();
    p.state.select_entity(Some(other), &p.app);
    p.click_point(&menu, center(rect(&menu, "UiTextGradientVertical")), "UiTextGradientVertical");
    assert_eq!(p.app.world.get::<UiText>(other), Some(&UiText::default()));
    assert_eq!(text(&p).linear_gradient, Some(retained));
    assert_eq!(p.history().0, before);
}

#[test]
fn text_gradient_prefab_rows_revert_independently() {
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    let mut source = World::new();
    source.spawn((LocalTransform::IDENTITY, SceneName("Prefab Text".into()), RectTransform::default(), UiText::default()));
    let doc = capture_scene_document(&mut source, "Prefab Text");
    let prefab = PrefabAsset { schema_version: doc.schema_version, name: doc.name, entities: doc.entities };
    let source = PrefabSourceRef { guid: None, path: "assets/TextGradient.prefab.ron".into() };
    p.entity = me_scene::instantiate_linked_prefab(&mut p.app.world, &prefab, source, me_base::Vec3::ZERO).unwrap()[0];
    p.state.select_entity(Some(p.entity), &p.app);
    p.click(ENABLE);
    p.click(TAGS);
    let changed = |p: &Probe, key| p.app.world.get::<PrefabInstanceNode>(p.entity).unwrap().overridden_fields.contains(key);
    assert!(changed(&p, KEY) && changed(&p, TAGS_KEY));
    let tree = p.tree();
    for control in [ENABLE, TAGS] {
        assert!(crate::workspace::find_rect(&tree, &format!("{control}Row::ovr_bar")).is_some());
    }
    p.click(&format!("RevertField_{KEY}"));
    assert!(!changed(&p, KEY) && changed(&p, TAGS_KEY));
    assert!(text(&p).linear_gradient.is_none() && text(&p).override_color_tags);
    p.click(&format!("RevertField_{TAGS_KEY}"));
    assert!(!changed(&p, KEY) && !changed(&p, TAGS_KEY));
    assert_eq!(text(&p), &UiText::default());
    p.state.undo(&mut p.app).unwrap();
    p.state.undo(&mut p.app).unwrap();
    assert!(changed(&p, KEY) && changed(&p, TAGS_KEY));
}
