use super::*;
use super::receiver::MethodCandidate;
use crate::{control_actions::handle_unity_command, controls_ctx::hover_name, workspace::find_rect};
use me_anim::anim2d::ControllerRef;
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::{SceneActive, SceneName, TransactionLog, animation_2d::RuntimeAnimationTarget2D};
use me_script::{ScriptAnimationEventContext, ScriptAnimationEventParam, ScriptAnimationEventSlotOutcome, ScriptComponents, ScriptHost,
    ScriptSessionOptions, ScriptSlot, begin_play_session, call_animation_event, end_play_session};
use me_ui::UiRect;
use std::{fs, path::PathBuf, sync::atomic::{AtomicUsize, Ordering}};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let artifacts = repo.join("tmp/docs-artifacts");
        let root = artifacts
            .join(format!("anim2d-event-inspector-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(root.join("assets")).unwrap();
        let root = root.canonicalize().unwrap();
        assert!(root.starts_with(artifacts));
        Self(root)
    }
    fn write(&self, file: &str, text: &str) -> PathBuf {
        let path = self.0.join(file);
        fs::write(&path, text).unwrap();
        path
    }
    fn state(&self) -> EditorState { EditorState::for_project(self.0.clone(), self.0.join("assets")) }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn event(slot: u32, function: &str) -> AnimationEventMarker2D {
    AnimationEventMarker2D { tick: 15, slot, function: function.into(), param: AnimationEventParam2D::Int(2) }
}

fn slot(id: u32, path: &str, enabled: bool) -> ScriptSlot {
    ScriptSlot { slot_id: id, enabled, script_path: path.into(), ..Default::default() }
}

fn setup(project: &Project, markers: Vec<AnimationEventMarker2D>) -> (App, EditorState, Entity, ClipRef) {
    let mut app = crate::build_editor_app(true);
    app.world.insert_resource(TransactionLog::default());
    let mut state = project.state();
    let clip = AnimationClip2D { events: markers, ..Default::default() };
    let path = project.write("assets/Event.anim2d.ron", &clip.to_ron().unwrap());
    let relative = "assets/Event.anim2d.ron";
    let sidecar = me_asset::AssetMeta::for_path(relative, ImporterKind::Animation2DClip);
    sidecar.write(&path).unwrap();
    let reference = ClipRef { guid: sidecar.guid, path: relative.into() };
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(reference.clone());
    let owner = app.world.spawn((SceneName("Player".into()), LocalTransform::IDENTITY, player)).id();
    state.selected = Some(owner);
    state.focus_panel = FocusPanel::Inspector;
    tl::activate(&mut state, Some(owner), Some(reference.clone()), false);
    (app, state, owner, reference)
}

fn rect(tree: &UiTree, name: &str) -> UiRect { find_rect(tree, name).unwrap_or_else(|| panic!("Missing {name}")) }

fn contains_label(tree: &UiTree, id: &str, expected: &str) {
    assert!(tree.iter().any(|(_, node)| node.name == id && matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains(expected))), "{id}: {expected}");
}

fn narrow_player(app: &App, state: &EditorState, owner: Entity) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(640.0),
        direction: FlexDir::Column, ..Default::default() });
    tree.set_root(root);
    super::super::build(&mut tree, app, state, root, owner, 200.0);
    tree.compute_layout(200.0, 640.0);
    tree
}

fn center_hit(tree: &UiTree, id: &str) {
    let r = rect(tree, id);
    assert_eq!(hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5), id);
    assert!(r.x >= 0.0 && r.x + r.width <= 200.0 && r.width >= 20.0 && r.height >= 20.0, "{id}: {r:?}");
}

#[test]
fn anim2d_event_inspector_static_candidates_skip_hooks_and_preserve_authored_order() {
    let project = Project::new();
    project.write("assets/one.js", "throw Error('must never evaluate'); export default { fields: { counter: {type: 'i32'} }, counter() {}, onUpdate() {}, onAwake() {}, onCanvasClick() {}, fire() {} };");
    project.write("assets/two.ts", "export default { fire(param: number) {}, spare(param: number) {} };");
    project.write("assets/off.js", "export default { disabledMethod() {} };");
    let (mut app, state, owner, _) = setup(&project, vec![event(0, "fire")]);
    app.world.entity_mut(owner).insert(ScriptComponents::from_slots(vec![
        slot(7, "assets/one.js", true), slot(2, "assets/two.ts", true), slot(9, "assets/off.js", false),
    ], 10));
    let had_host = app.world.get_non_send::<ScriptHost>().is_some();
    assert_eq!(method_candidates(&state, &app, owner, 0), [
        MethodCandidate { function: "fire".into(), script_slots: vec![7, 2] },
        MethodCandidate { function: "spare".into(), script_slots: vec![2] },
    ]);
    assert_eq!(receiver_status(&state, &app, owner, &event(0, "fire")).ready_slots, [7, 2]);
    assert_eq!(app.world.get_non_send::<ScriptHost>().is_some(), had_host);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    assert!(!state.scene_dirty);
}

#[test]
fn anim2d_event_inspector_binding_transaction_delete_undo_and_narrow_hit() {
    let project = Project::new();
    project.write("assets/Receiver.js", "export default { receive() {} };");
    let (mut app, mut state, owner, _) = setup(&project, vec![event(3, "receive"), event(5, "receive")]);
    let target = app.world.spawn((SceneName("A long receiver name keeps its narrow button".into()), LocalTransform::IDENTITY,
        ScriptComponents::from_slots(vec![slot(1, "assets/Receiver.js", true)], 2))).id();
    app.world.get_mut::<AnimationPlayer2D>(owner).unwrap().set_binding(5, Some(RuntimeAnimationTarget2D::bind(target)));
    let stable_id = app.world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&5].stable_id();
    let tree = narrow_player(&app, &state, owner);
    contains_label(&tree, "Anim2dReceiver_3::state", "Slot 3 Unbound");
    for id in ["Slot_Anim2dBind_3", "Btn_Anim2dClearSlot_3", "Btn_Anim2dEventBind_3", "Slot_Anim2dBind_5", "Btn_Anim2dClearSlot_5"] { center_hit(&tree, id); }
    for (id, width) in [("Slot_Anim2dBind_3", 136.0), ("Btn_Anim2dClearSlot_3", 44.0), ("Btn_Anim2dEventBind_3", 184.0)] { assert_eq!(rect(&tree, id).width, width); }
    let count = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    assert!(handle_unity_command("Btn_Anim2dEventBind_3", &mut state, &mut app, None));
    assert_eq!(count(&app), 0);
    let choice = format!("Anim2dBind_3_{}", target.to_bits());
    let choices = tl::pick_entries(&state, &app, "Btn_Anim2dEventBind_3").unwrap();
    assert!(choices.iter().any(|item| matches!(item, crate::menu_engine::MenuEntry::Item { id, .. } if id == &choice)));
    assert!(handle_unity_command(&choice, &mut state, &mut app, None));
    assert_eq!(count(&app), 1);
    assert!(state.scene_dirty && !state.anim2d.dirty());
    assert_eq!(receiver_status(&state, &app, owner, &event(3, "receive")).kind, ReceiverKind::Ready);
    assert!(open_binding_picker(&mut state, &app, owner, 3, "Btn_Tl2dEventBindSlot"));
    assert!(tl::pick_entries(&state, &app, "Btn_Tl2dEventBindSlot").is_some());
    assert!(open_binding_picker(&mut state, &app, owner, 5, "Btn_Tl2dEventRebindSlot"));
    assert!(tl::pick_entries(&state, &app, "Btn_Tl2dEventRebindSlot").is_some());
    state.select_entity(Some(target), &app);
    state.delete_selected(&mut app);
    assert_eq!(receiver_status(&state, &app, owner, &event(5, "receive")).kind, ReceiverKind::TargetMissing(stable_id));
    contains_label(&narrow_player(&app, &state, owner), "Anim2dReceiver_5::state", &format!("Missing (#{stable_id})"));
    assert_eq!(state.undo(&mut app).as_deref(), Some("delete_entity"));
    let recovered = receiver_status(&state, &app, owner, &event(5, "receive"));
    assert_eq!(recovered.kind, ReceiverKind::Ready);
    assert_ne!(recovered.target, Some(target));
    assert_eq!(count(&app), 1);
}

#[test]
fn anim2d_event_inspector_fault_and_inactive_diagnostics_use_session_state() {
    let project = Project::new();
    project.write("assets/Fault.js", "export default { receive() { throw Error('slot fault'); } };");
    project.write("assets/Healthy.js", "export default { receive() {} };");
    let (mut app, mut state, owner, _) = setup(&project, vec![event(0, "receive")]);
    app.world.entity_mut(owner).insert(ScriptComponents::from_slots(vec![
        slot(1, "assets/Fault.js", true), slot(2, "assets/Healthy.js", true),
    ], 3));
    let inactive = app.world.spawn((SceneName("Inactive parent".into()), LocalTransform::IDENTITY, SceneActive(false))).id();
    let target = app.world.spawn((SceneName("Quiet".into()), LocalTransform::IDENTITY, ParentEntity(inactive))).id();
    app.world.get_mut::<AnimationPlayer2D>(owner).unwrap().set_binding(4, Some(RuntimeAnimationTarget2D::bind(target)));
    assert_eq!(receiver_status(&state, &app, owner, &event(4, "receive")).kind, ReceiverKind::TargetInactive);
    app.world.entity_mut(target).remove::<ParentEntity>();
    assert_eq!(receiver_status(&state, &app, owner, &event(4, "receive")).kind, ReceiverKind::NoEnabledScript);
    assert_eq!(receiver_status(&state, &app, owner, &event(0, "absent")).kind, ReceiverKind::MissingEventHandler);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(&project.0, None)).unwrap();
    state.is_playing = true;
    let context = ScriptAnimationEventContext { player: owner, clip_name: "Event", state_name: None, tick: 15, slot: 0 };
    let dispatch = call_animation_event(&mut app.world, owner, "receive", &ScriptAnimationEventParam::Int(2), context);
    assert!(matches!(dispatch.slots[0].outcome, ScriptAnimationEventSlotOutcome::RolledBack { .. }));
    assert!(matches!(dispatch.slots[1].outcome, ScriptAnimationEventSlotOutcome::Committed { .. }));
    let again = call_animation_event(&mut app.world, owner, "receive", &ScriptAnimationEventParam::Int(2), context);
    assert_eq!(again.slots[0].outcome, ScriptAnimationEventSlotOutcome::SkippedFaulted);
    let result = receiver_status(&state, &app, owner, &event(0, "receive"));
    assert_eq!((result.kind, result.faulted_slots, result.ready_slots), (ReceiverKind::Faulted, vec![1], vec![2]));
    let tree = narrow_player(&app, &state, owner);
    contains_label(&tree, "Anim2dReceiver_0::state", "FAULTED · ROLLBACK");
    contains_label(&tree, "Anim2dReceiver_0::healthy", "#2");
    center_hit(&tree, "Btn_Anim2dEventFault_0_1");
    end_play_session(&mut app.world);
    state.is_playing = false;
    assert_eq!(receiver_status(&state, &app, owner, &event(0, "receive")).kind, ReceiverKind::Ready);
}

#[test]
fn anim2d_event_inspector_clip_diagnostic_and_animator_state_transition() {
    let project = Project::new();
    let (mut app, mut state, owner, reference) = setup(&project, vec![event(0, "receive")]);
    let corrupt = AnimationClip2D { events: vec![event(0, "receive"), event(3, "bad-name")], ..Default::default() };
    let clip_path = project.write("assets/Broken.anim2d.ron", &ron::to_string(&corrupt).unwrap());
    let mut tree = UiTree::new();
    let root = asset(&mut tree, &state, &clip_path, 200.0, 640.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 640.0);
    contains_label(&tree, "ClipEventLoadDiagCard::summary", "1 clip event(s) skipped");
    contains_label(&tree, "ClipEventLoadDiagCard::reason", "InvalidFunctionIdentifier");
    contains_label(&tree, "ClipEventAsset_0::slot", "T15 · Slot 0");
    contains_label(&tree, "ClipEventAsset_0::value", "receive(2)");
    let bar = tree.iter().find(|(_, node)| node.name == "ClipEventLoadDiagCard::bar").unwrap().1;
    assert_eq!(bar.style.corner_radius, 0.0);
    assert_eq!(bar.computed_rect.width, 2.0);
    for (_, node) in tree.iter() { assert!(node.computed_rect.x + node.computed_rect.width <= 200.0, "{}", node.name); }

    let mut controller = AnimatorController::default();
    controller.states[0].motion_2d = Some(reference.clone());
    let mut transition = controller.transitions[0].clone();
    transition.from_state = controller.states[0].name.clone();
    transition.has_exit_time = true;
    transition.exit_time = 0.5;
    transition.blend_2d.duration_sec = 0.3;
    let mut side = UiTree::new();
    let root = side.spawn("AnimatorSidebar", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(640.0),
        direction: FlexDir::Column, ..Default::default() });
    side.set_root(root);
    animator_state(&mut side, &state, root, Some(&reference), 184.0);
    animator_transition(&mut side, &state, root, &controller, &transition, 184.0);
    side.compute_layout(200.0, 640.0);
    contains_label(&side, "AnimSel::events", "Clip Events (1)");
    contains_label(&side, "AnimSel::event_cutoff", "T30");
    contains_label(&side, "AnimSel::event_entry", "T0");
    contains_label(&side, "AnimSel::event_blend", "Only target");
    assert!(!side.iter().any(|(_, node)| node.name == "AnimSel::instant"));
    center_hit(&side, "Btn_AnimStateClipEvent_0");
    let mut cut = UiTree::new();
    let root = cut.spawn("AnimatorSidebar", WidgetKind::Panel, UiStyle::default());
    transition.has_exit_time = false;
    transition.blend_2d.duration_sec = 0.0;
    animator_transition(&mut cut, &state, root, &controller, &transition, 184.0);
    contains_label(&cut, "AnimSel::instant", "Instant Cut → tick 0");
    contains_label(&cut, "AnimSel::event_cutoff", "Source events skipped on cut");
    assert!(!cut.iter().any(|(_, node)| node.name == "AnimSel::event_blend"));
    app.world.entity_mut(owner).insert(controller);
    state.animator2d.active = None::<ControllerRef>;
    state.tools.anim_selected = AnimatorSelection::State(0);
    state.anim2d.legacy = true;
    assert!(handle_unity_command("Btn_AnimStateClipEvent_0", &mut state, &mut app, None));
    assert_eq!(state.anim2d.cursor, 15);
    assert!(state.anim2d.read_only && !state.anim2d.legacy && state.anim2d.preview.is_none());
    assert!(matches!(app.world.get::<AnimationPlayer2D>(owner).unwrap().driver, AnimationDriver2D::Timeline(_)));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}
