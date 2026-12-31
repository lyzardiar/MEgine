use super::*;
use crate::{controls::EditorInputController, workspace::find_rect};
use me_anim::CurveInterpMode;
use me_anim::anim2d::{GenericProperty, KeyCurve2D, Track2D};
use me_render::{MeshRenderer, PointLight, SpriteRenderer};
use me_scene::animation_2d::AnimationFaultKind2D;
use me_scene::{RectTransform, UiCanvas};
use me_ui::{UiStyle, UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};

fn setup() -> (EditorState, App, Entity, AssetGuid) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let owner = app.world.spawn((
        me_scene::SceneName("Actor".into()),
        me_ecs::LocalTransform::default(),
        MeshRenderer {
            mesh_id: 42,
            base_color: [0.2, 0.4, 0.8, 1.0],
            emissive: [2.0, 0.4, 0.0],
            ..Default::default()
        },
        AnimationPlayer2D::default(),
    )).id();
    let guid = AssetGuid::from_hash(b"curves-regression-tests");
    let reference = ClipRef { guid, path: "Reg.anim2d.ron".into() };
    state.anim2d.documents.insert(guid, History::new(AnimationClip2D::default(), String::new()));
    state.anim2d.active = Some(reference);
    state.selected = Some(owner);
    state.anim2d.owner = Some(owner);
    state.focus_panel = FocusPanel::Timeline;
    (state, app, owner, guid)
}

fn build_tree(state: &EditorState, app: &App, w: f32, h: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::timeline_2d_panel::build(&mut tree, app, state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    tree
}

fn add_missing_diag(state: &mut EditorState, owner: Entity, guid: AssetGuid, property: TrackProperty2D) {
    state.anim2d.diagnostics.push(AnimationDiagnostic2D {
        key: AnimationFaultKey2D {
            player: owner,
            asset: guid,
            slot: Some(0),
            target_id: Some(owner.to_bits()),
            property: Some(property),
            kind: AnimationFaultKind2D::ComponentMissing,
        },
        target: Some(owner),
        winner: None,
        sprite: None,
        detail: "missing".into(),
    });
}

#[test]
fn p1_1_mesh_emissive_reads_and_writes_hdr_vec3_with_three_inputs() {
    let (mut state, mut app, owner, _) = setup();
    let idx = GenericProperty::ALL.iter().position(|&p| p == GenericProperty::MeshEmissive).unwrap();
    assert!(command(&format!("Anim2dAddGenericTrack_0_{idx}"), &mut state, &mut app));
    assert!(command("Btn_Tl2dAddKey", &mut state, &mut app));
    let track = &clip(&state).unwrap().tracks[0];
    assert_eq!(track.sample_value_at_tick(0.0, 60), Some(TrackValue2D::Vec3([2.0, 0.4, 0.0])));

    let tree = build_tree(&state, &app, 1100.0, 600.0);
    assert!(find_rect(&tree, "Btn_Tl2dRgb").is_none(), "HDR emissive must not show [0,1] RGB picker");
    assert!(find_rect(&tree, "Input_Tl2dValue_0").is_some());
    assert!(find_rect(&tree, "Input_Tl2dValue_1").is_some());
    assert!(find_rect(&tree, "Input_Tl2dValue_2").is_some());

    state.numeric_draft = "3.5".into();
    assert!(commit_field(&mut state, &mut app, "Input_Tl2dValue_0"));
    assert_eq!(
        clip(&state).unwrap().tracks[0].sample_value_at_tick(0.0, 60),
        Some(TrackValue2D::Vec3([3.5, 0.4, 0.0]))
    );
    assert_eq!(author_value(&app.world, owner, TrackProperty2D::Generic(GenericProperty::MeshEmissive)), Some(TrackValue2D::Vec3([2.0, 0.4, 0.0])));
}

#[test]
fn p1_4_add_missing_component_dispatches_real_component_and_blocks_non_addable() {
    let (mut state, mut app, owner, guid) = setup();
    assert!(app.world.get::<PointLight>(owner).is_none());
    assert!(app.world.get::<RectTransform>(owner).is_none());

    let props = [
        TrackProperty2D::Generic(GenericProperty::PointLightIntensity),
        TrackProperty2D::Generic(GenericProperty::LocalScale),
        TrackProperty2D::Generic(GenericProperty::LocalRotationZ),
        TrackProperty2D::Generic(GenericProperty::MeshRoughness),
    ];
    state.anim2d.edit(|c| {
        for p in props {
            c.tracks.push(Track2D::new(0, p.empty_kind()));
        }
    });
    for p in props {
        add_missing_diag(&mut state, owner, guid, p);
    }

    let tree = build_tree(&state, &app, 1100.0, 600.0);
    assert!(find_rect(&tree, "Btn_Tl2dAddMissingComp_0").is_some());
    assert!(find_rect(&tree, "Btn_Tl2dAddMissingComp_1").is_none(), "LocalScale must not offer + Add");
    assert!(find_rect(&tree, "Btn_Tl2dAddMissingComp_2").is_none(), "LocalRotationZ must not offer + Add");
    assert!(find_rect(&tree, "Btn_Tl2dAddMissingComp_3").is_none(), "MeshRenderer must not offer + Add");
    assert!(tree.iter().any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Missing LocalTransform")));
    assert!(tree.iter().any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Missing MeshRenderer")));

    assert!(command("Btn_Tl2dAddMissingComp_0", &mut state, &mut app));
    assert!(app.world.get::<PointLight>(owner).is_some(), "expected real PointLight");
    assert!(app.world.get::<RectTransform>(owner).is_none(), "must never add RectTransform");
}

#[test]
fn p1_6_window_focus_loss_clears_curve_draft_and_dragged_tick() {
    let (mut state, mut app, _, guid) = setup();
    state.anim2d.edit(|c| {
        let mut kind = TrackProperty2D::SpriteOpacity.empty_kind();
        assert!(kind.upsert_key(0, TrackValue2D::Opacity(0.2)));
        assert!(kind.upsert_key(30, TrackValue2D::Opacity(0.5)));
        assert!(kind.upsert_key(60, TrackValue2D::Opacity(0.8)));
        let mut track = Track2D::new(0, kind);
        assert!(track.set_key_curve(0, KeyCurve2D { mode: Some(CurveInterpMode::Smooth), ..Default::default() }));
        assert!(track.set_key_curve(30, KeyCurve2D { mode: Some(CurveInterpMode::Smooth), ..Default::default() }));
        c.tracks.push(track);
    });
    assert!(command("Btn_Tl2dView", &mut state, &mut app));
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(30) });
    state.anim2d.curve_axis = Some(0);
    state.anim2d.dragged_tick = Some(42);

    let tree = build_tree(&state, &app, 1100.0, 600.0);
    let handle = find_rect(&tree, "Tl2dCurveTangent_1").expect("out tangent handle");
    let start = [handle.x + handle.width * 0.5, handle.y + handle.height * 0.5];
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    input.handle_cursor_moved(start[0], start[1] - 16.0, Some(&tree), &mut state, &mut app);
    assert!(curve::draft_clip(&state, guid).is_some());

    input.handle_window_focus_lost(&mut state, &mut app);
    assert!(state.anim2d.curve_draft.is_none());
    assert!(state.anim2d.dragged_tick.is_none());
    assert!(input.active_drag.is_none());
}

#[test]
fn p1_7_and_p1_8_boundary_tangent_stays_visible_and_compact_height_keeps_track_0() {
    let (mut state, mut app, _, _) = setup();
    state.anim2d.edit(|c| {
        let mut kind = TrackProperty2D::SpriteOpacity.empty_kind();
        assert!(kind.upsert_key(0, TrackValue2D::Opacity(0.0)));
        assert!(kind.upsert_key(30, TrackValue2D::Opacity(1.0)));
        assert!(kind.upsert_key(60, TrackValue2D::Opacity(0.0)));
        let mut track = Track2D::new(0, kind);
        assert!(track.set_key_curve(30, KeyCurve2D {
            mode: Some(CurveInterpMode::Smooth),
            out_tangent: [Some(20.0), None, None, None, None],
            ..Default::default()
        }));
        c.tracks.push(track);
    });
    assert!(command("Btn_Tl2dView", &mut state, &mut app));
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(30) });
    state.anim2d.curve_axis = Some(0);

    // P1-7: Steep boundary slope keeps Out handle visible and separated >= 10px horizontally.
    let tree = build_tree(&state, &app, 1100.0, 600.0);
    let key_rect = find_rect(&tree, "Tl2dCurveKey_0_0_30").expect("key dot");
    let tan_rect = find_rect(&tree, "Tl2dCurveTangent_1").expect("steep boundary out tangent");
    let key_cx = key_rect.x + key_rect.width * 0.5;
    let tan_cx = tan_rect.x + tan_rect.width * 0.5;
    assert!((tan_cx - key_cx).abs() >= 10.0, "handle too close to key dot: {tan_cx} vs {key_cx}");
    assert!(tree.hit_test(tan_cx, tan_rect.y + tan_rect.height * 0.5).is_some());

    // P1-8: Compact timeline height shrinks expanded curve row instead of hiding Track 0.
    let compact = build_tree(&state, &app, 1100.0, 190.0);
    let row0 = find_rect(&compact, "Tl2dRow_0").expect("Track 0 must remain visible at h=190");
    assert!(row0.height >= 24.0);
    assert!(compact.hit_test(row0.x + 12.0, row0.y + 12.0).is_some());
}

#[test]
fn p1_9_timeline_2d_preview_preserves_mesh_id_and_applies_animated_base_color() {
    let (mut state, mut app, owner, guid) = setup();
    state.anim2d.edit(|c| {
        let mut kind = TrackProperty2D::Generic(GenericProperty::MeshBaseColor).empty_kind();
        assert!(kind.upsert_key(0, TrackValue2D::Vec3([0.9, 0.1, 0.2])));
        assert!(kind.upsert_key(60, TrackValue2D::Vec3([0.9, 0.1, 0.2])));
        c.tracks.push(Track2D::new(0, kind));
    });
    assert!(command("Btn_Tl2dTogglePreview", &mut state, &mut app));
    assert_eq!(state.anim2d.preview.map(|p| (p.owner, p.guid)), Some((owner, guid)));

    let mut preview = None;
    assert!(render_app(&state, &mut app, &mut preview));
    let mut preview_app = preview.expect("preview app initialized");
    let mesh = preview_app
        .world
        .query::<(&me_scene::SceneName, &MeshRenderer)>()
        .iter(&preview_app.world)
        .find(|(name, _)| name.0 == "Actor")
        .map(|(_, mesh)| *mesh)
        .expect("Actor preview mesh");
    assert_eq!(mesh.mesh_id, 42, "preview must preserve runtime mesh_id");
    assert!((mesh.base_color[0] - 0.9).abs() < 1e-4);
    assert!((mesh.base_color[1] - 0.1).abs() < 1e-4);
    assert!((mesh.base_color[2] - 0.2).abs() < 1e-4);
}

#[test]
fn p1_10_and_p2_4_stepped_recorded_color_clamp_selection_and_rect_size_driven() {
    let (mut state, mut app, owner, guid) = setup();
    app.world.entity_mut(owner).insert((SpriteRenderer::default(), UiCanvas::default(), RectTransform::default()));
    state.anim2d.edit(|c| {
        let mut rgb = TrackProperty2D::SpriteRgb.empty_kind();
        assert!(rgb.upsert_key(0, TrackValue2D::Rgb([0.2, 0.0, 0.0])));
        assert!(rgb.upsert_key(60, TrackValue2D::Rgb([0.8, 0.0, 0.0])));
        let mut rgb_track = Track2D::new(0, rgb);
        assert!(rgb_track.set_key_curve(0, KeyCurve2D { mode: Some(CurveInterpMode::Stepped), ..Default::default() }));
        c.tracks.push(rgb_track);

        let mut size = TrackProperty2D::Generic(GenericProperty::RectSizeDelta).empty_kind();
        assert!(size.upsert_key(0, TrackValue2D::Vec2([120.0, 80.0])));
        c.tracks.push(Track2D::new(0, size));
    });
    assert!(command("Btn_Tl2dTogglePreview", &mut state, &mut app));
    state.anim2d.auto_key = true;
    state.anim2d.seek(30);

    // P1-10: Stepped key curve on key 0 holds red at 0.2 (displayed via sRGB) at tick 30.
    let col = recorded_color(&state, &app.world, owner, crate::canvas_color::CanvasColor::Sprite);
    assert!((col[0] - display(0.2)).abs() < 1e-3, "expected stepped color {}, got {}", display(0.2), col[0]);

    // P2-4: RectSizeDelta triggers Inspector 2D driven banner.
    let mut tree = UiTree::new();
    let root = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(320.0), ..Default::default() });
    crate::inspector_2d::build(&mut tree, &app, &state, root, owner);
    assert!(tree.iter().any(|(_, n)| n.name == "Anim2dDrivenPreview"));

    // P2-4: clamp_duration clamps selection.tick.
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(60) });
    events::clamp_duration(&mut state, 40);
    assert_eq!(state.anim2d.selection, Some(KeySelection { track: 0, tick: Some(40) }));
    assert_eq!(state.anim2d.documents[&guid].value.duration_ticks, 40);
}
