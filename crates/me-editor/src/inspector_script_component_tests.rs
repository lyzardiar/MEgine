use super::{Fixture, actions, assets, rect};
use super::super::{script_input, script_ui::FieldTarget};
use crate::{controls::EditorInputController, controls_ctx::hover_name, state::EditorState, workspace::{find_rect, layout_published_workspace}};
use me_app::App;
use me_ecs::{Entity, LocalTransform, SceneRecordId, WorldTransform};
use me_physics::CharacterController3D;
use me_scene::{SceneName, SiblingIndex, TransactionLog};
use me_script::{ScriptComponents, ScriptEntityRef, ScriptFieldValue as Value, ScriptSlot};
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

const TYPED: &str = "assets/Motor.ts";
const PLAIN: &str = "assets/Reference.mjs";
const MOTOR: &str = "ScriptField_Entity_1_motor";
const TARGET: &str = "ScriptField_Entity_2_target";
const STABLE_ID: u64 = 601_311;

fn setup() -> (Fixture, App, EditorState, Entity, Entity, Entity) {
    let fixture = Fixture::new();
    std::fs::write(fixture.0.join(TYPED), r#"
        import { Behaviour, component, serializeField, type CharacterController3D } from "@mengine/sdk";
        @component
        export default class Motor extends Behaviour {
            @serializeField motor: CharacterController3D | null = null;
            @serializeField amount: number = 0;
            onFixedUpdate() { this.ctx.log.info("motor target: " + (this.motor?.gameObject.name ?? "None")); }
        }
    "#).unwrap();
    std::fs::write(fixture.0.join(PLAIN), r#"export default {fields:{
        motor:{type:"entity"}, target:{type:"entity"}, amount:{type:"f32"}
    }};"#).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut spawn = |name: &str, index| app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneName(name.into()), SiblingIndex(index))).id();
    let owner = spawn("Script owner", 0);
    let controller = spawn("Disabled controller", 1);
    let plain = spawn("Plain entity", 2);
    app.world.entity_mut(owner).insert(ScriptComponents::from_slots(vec![slot(1, TYPED), slot(2, PLAIN)], 3));
    app.world.entity_mut(controller).insert((SceneRecordId(STABLE_ID), disabled_controller()));
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    state.select_entity(Some(owner), &app);
    (fixture, app, state, owner, controller, plain)
}

fn disabled_controller() -> CharacterController3D { CharacterController3D { enabled: false, ..Default::default() } }
fn slot(slot_id: u32, path: &str) -> ScriptSlot { ScriptSlot { slot_id, script_path: path.into(), ..Default::default() } }
fn field(owner: Entity, slot: u32, name: &str) -> FieldTarget { FieldTarget { entity: owner, slot, name: name.into(), axis: None, element: None } }
fn saved(app: &App, owner: Entity, slot: u32, name: &str) -> Option<Value> { actions::saved(actions::slot(app, owner, slot).unwrap(), name).cloned() }
fn undo_len(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }
fn layout(app: &mut App, state: &EditorState) -> UiTree { layout_published_workspace(app, state, 1600.0, 1080.0) }
fn picker_row(entity: Entity) -> String { format!("ScriptPick_Entity_{}", entity.to_bits()) }

#[test]
fn typed_component_picker_and_pointer_use_current_attached_component() {
    let (_fixture, mut app, mut state, owner, controller, plain) = setup();
    let click = |state: &mut EditorState, app: &mut App, id: &str| script_input::press(state, app, id, [0.0; 2], false);
    let key = |state: &mut EditorState, app: &mut App, code| script_input::key(state, app, code, false, false, false);
    let _ = layout(&mut app, &state);
    assert!(click(&mut state, &mut app, MOTOR));
    let popup = layout(&mut app, &state);
    assert!(find_rect(&popup, "ScriptPick_None").is_some());
    assert!(find_rect(&popup, &picker_row(controller)).is_some());
    assert!(find_rect(&popup, &picker_row(plain)).is_none());
    script_input::update_search(&mut state, &format!("#{STABLE_ID}"));
    assert!(find_rect(&layout(&mut app, &state), &picker_row(controller)).is_some());
    app.world.entity_mut(controller).remove::<CharacterController3D>();
    assert!(click(&mut state, &mut app, &picker_row(controller)));
    assert_eq!(undo_len(&app), 0);
    app.world.entity_mut(controller).insert(disabled_controller());
    app.world.entity_mut(plain).insert(disabled_controller());
    assert!(click(&mut state, &mut app, MOTOR));
    assert!(key(&mut state, &mut app, KeyCode::ArrowDown));
    app.world.entity_mut(controller).remove::<CharacterController3D>();
    assert!(find_rect(&layout(&mut app, &state), &picker_row(plain)).is_some());
    assert!(key(&mut state, &mut app, KeyCode::Enter));
    assert_eq!(undo_len(&app), 0);
    assert!(state.status_message.contains("Missing Component"));
    app.world.entity_mut(plain).remove::<CharacterController3D>();
    app.world.entity_mut(controller).insert(disabled_controller());
    assert!(click(&mut state, &mut app, MOTOR));
    assert!(click(&mut state, &mut app, &picker_row(controller)));
    let bound = Some(Value::EntityRef(ScriptEntityRef::bind_stable(controller, STABLE_ID)));
    assert_eq!(saved(&app, owner, 1, "motor"), bound);
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));

    let mut pointer = EditorInputController::default();
    for candidate in [plain, controller] {
        let source = format!("EntityRow_{}", candidate.to_bits());
        for (id, edge) in [(source.as_str(), ElementState::Pressed), (MOTOR, ElementState::Released)] {
            let tree = layout(&mut app, &state);
            let r = rect(&tree, id);
            let [x, y] = [r.x + r.width * 0.5, r.y + r.height * 0.5];
            assert_eq!(hover_name(&tree, x, y), id);
            pointer.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
            pointer.handle_mouse_button(MouseButton::Left, edge, &tree, &mut state, &mut app, None);
        }
        assert_eq!(undo_len(&app), usize::from(candidate == controller));
    }
    assert_eq!(saved(&app, owner, 1, "motor"), bound);
    assert!(click(&mut state, &mut app, TARGET));
    assert!(find_rect(&layout(&mut app, &state), &picker_row(plain)).is_some());
    assert!(click(&mut state, &mut app, &picker_row(plain)));
    assert!(matches!(saved(&app, owner, 2, "target"), Some(Value::EntityRef(reference)) if reference.target(&app.world) == Some(plain)));

    app.world.entity_mut(controller).remove::<CharacterController3D>();
    let visible = |tree: &UiTree| tree.iter().find(|(_, node)| node.name == MOTOR).unwrap().1.accessible_label.clone().unwrap();
    let tree = layout(&mut app, &state);
    assert_eq!(visible(&tree), format!("Missing Component (CharacterController3D, stable #{STABLE_ID})"));
    assert!(state.script_ui.focus_order.borrow().iter().any(|id| id == "ScriptFieldPing_1_motor"));
    assert_eq!(saved(&app, owner, 1, "motor"), bound);
    assert!(click(&mut state, &mut app, MOTOR));
    assert!(click(&mut state, &mut app, "ScriptPick_None"));
    assert_eq!(saved(&app, owner, 1, "motor"), None);
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app, owner, 1, "motor"), bound);
    assert_eq!(state.redo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app, owner, 1, "motor"), None);
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    assert!(click(&mut state, &mut app, "ScriptFieldReset_1_motor"));
    assert_eq!(saved(&app, owner, 1, "motor"), None);
    assert_eq!(state.undo(&mut app).as_deref(), Some("reset_script_field"));
    assert_eq!(saved(&app, owner, 1, "motor"), bound);
    app.world.entity_mut(controller).insert(disabled_controller());
    app.world.entity_mut(plain).insert(disabled_controller());
    assert!(click(&mut state, &mut app, MOTOR));
    assert!(key(&mut state, &mut app, KeyCode::ArrowDown));
    assert!(app.world.despawn(controller));
    assert!(key(&mut state, &mut app, KeyCode::Enter));
    assert_eq!(visible(&layout(&mut app, &state)), format!("Missing Entity (stable #{STABLE_ID})"));
    assert_eq!(saved(&app, owner, 1, "motor"), bound);
}

#[test]
fn typed_component_paste_preflights_source_and_destination_schemas() {
    let (_fixture, mut app, mut state, owner, controller, plain) = setup();
    assets::assign_entity(&mut state, &mut app, &field(owner, 2, "motor"), Some(plain));
    actions::set_field(&mut state, &mut app, &field(owner, 2, "amount"), Some(Value::F32(4.0)), "set_script_field");
    actions::slot_action(&mut state, &mut app, owner, 2, "Copy");
    let before_paste = undo_len(&app);
    actions::slot_action(&mut state, &mut app, owner, 1, "PasteValues");
    assert_eq!(undo_len(&app), before_paste);
    assert!(actions::slot(&app, owner, 1).unwrap().fields.is_empty());
    assert!(state.status_message.contains("Missing Component"));
    actions::slot_action(&mut state, &mut app, owner, 1, "PasteNew");
    assert_eq!(undo_len(&app), before_paste + 1);
    assert_eq!(saved(&app, owner, 3, "motor"), saved(&app, owner, 2, "motor"));

    assets::assign_entity(&mut state, &mut app, &field(owner, 2, "motor"), Some(controller));
    actions::slot_action(&mut state, &mut app, owner, 2, "Copy");
    actions::slot_action(&mut state, &mut app, owner, 1, "PasteValues");
    assert_eq!(state.undo(&mut app).as_deref(), Some("paste_script_values"));
    assert!(actions::slot(&app, owner, 1).unwrap().fields.is_empty());
    assert_eq!(state.redo(&mut app).as_deref(), Some("paste_script_values"));
    assert_eq!(saved(&app, owner, 1, "motor"), Some(Value::EntityRef(ScriptEntityRef::bind_stable(controller, STABLE_ID))));
    assert_eq!(saved(&app, owner, 1, "amount"), Some(Value::F32(4.0)));
    actions::slot_action(&mut state, &mut app, owner, 1, "Copy");
    app.world.entity_mut(controller).remove::<CharacterController3D>();
    let before_paste = undo_len(&app);
    actions::slot_action(&mut state, &mut app, owner, 2, "PasteNew");
    assert_eq!(undo_len(&app), before_paste);
    assert!(actions::slot(&app, owner, 4).is_none());
    assert!(state.status_message.contains("Missing Component"));
    app.world.entity_mut(controller).insert(disabled_controller());
    actions::slot_action(&mut state, &mut app, owner, 2, "PasteNew");
    assert_eq!(undo_len(&app), before_paste + 1);
    assert_eq!(actions::slot(&app, owner, 4).unwrap().fields, actions::slot(&app, owner, 1).unwrap().fields);
}

#[test]
fn typed_component_play_rebind_and_clear_restore_edit_value_and_history() {
    let (_fixture, mut app, mut state, owner, controller, replacement) = setup();
    let replacement_id = STABLE_ID + 1;
    app.world.entity_mut(replacement).insert((SceneRecordId(replacement_id), disabled_controller()));
    let motor = field(owner, 1, "motor");
    assets::assign_entity(&mut state, &mut app, &motor, Some(controller));
    assets::assign_entity(&mut state, &mut app, &motor, Some(replacement));
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));

    let history = |app: &App| (undo_len(app), app.world.resource::<TransactionLog>().redo_len());
    let bound_to = |app: &App, owner, stable_id| {
        let Some(Value::EntityRef(reference)) = saved(app, owner, 1, "motor") else { panic!("Missing saved motor reference") };
        let entity = actions::entity_ref(app, reference).expect("live motor reference");
        assert_eq!(me_scene::scene_record_id(&app.world, entity), Some(stable_id));
        assert!(app.world.get::<CharacterController3D>(entity).is_some());
    };
    let choose = |state: &mut EditorState, app: &mut App, row: &str| {
        assert!(find_rect(&layout(app, state), MOTOR).is_some());
        assert!(script_input::press(state, app, MOTOR, [0.0; 2], false));
        assert!(find_rect(&layout(app, state), row).is_some());
        assert!(script_input::press(state, app, row, [0.0; 2], false));
    };
    let observe = |state: &mut EditorState, app: &mut App, expected| {
        let count = state.console_logs.len();
        state.step_play_frame(app);
        let marker = format!("motor target: {expected}");
        assert!(state.console_logs.iter().skip(count).any(|entry| entry.message.ends_with(&marker)), "{marker}: {}", state.status_message);
    };
    assert_eq!(history(&app), (1, 1));
    bound_to(&app, owner, STABLE_ID);
    state.enter_play_mode(&mut app);
    assert!(state.is_playing);
    assert_eq!(history(&app), (0, 0));
    bound_to(&app, owner, STABLE_ID);
    observe(&mut state, &mut app, "Disabled controller");

    choose(&mut state, &mut app, &picker_row(replacement));
    bound_to(&app, owner, replacement_id);
    observe(&mut state, &mut app, "Plain entity");
    choose(&mut state, &mut app, "ScriptPick_None");
    assert_eq!(saved(&app, owner, 1, "motor"), None);
    observe(&mut state, &mut app, "None");
    assert_eq!(history(&app), (0, 0));

    state.exit_play_mode(&mut app);
    assert!(!state.is_playing);
    let owner = state.inspected_entity().expect("restored script owner");
    bound_to(&app, owner, STABLE_ID);
    assert_eq!(history(&app), (1, 1));
    assert_eq!(state.redo(&mut app).as_deref(), Some("set_script_field"));
    bound_to(&app, owner, replacement_id);
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    bound_to(&app, owner, STABLE_ID);
    assert_eq!(history(&app), (1, 1));
}
