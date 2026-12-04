//! Real input, disk, scene and script witnesses for UE-AE-01 through UE-AE-05.

use super::*;
use me_scene::animation_2d::RuntimeAnimationTarget2D as Target;
use me_script::{ScriptHost, model::ScriptComponents};

const WINDOW: &str = "onComboWindow";
const WEIGHT: &str = "onComboWeight";
const PULSE: &str = "onBannerPulse";
const ORDER: [(u32, &str); 5] = [(0, "onClipStart"), (15, WINDOW), (15, WEIGHT), (30, PULSE), (60, "onClipTail")];

fn selected(probe: &mut Probe, tick: u32, method: &str) -> Result {
    let tree = probe.tree();
    require(probe.state.anim2d.cursor == tick, format!("cursor {} instead of T{tick} for {method}", probe.state.anim2d.cursor))?;
    require(has(&tree, EVENT_FOOTER) && !has(&tree, KEY_FOOTER), "event and property footers are not mutually exclusive")?;
    let field = text(&tree, FUNC)?;
    require(field.contains(method), format!("T{tick} selected {field:?}, expected {method}"))
}

fn slot_entries(events: &[Event], tick: u32) -> Vec<&str> {
    events.iter().filter(|event| event.tick == tick).map(|event| event.function.as_str()).collect()
}

pub(super) fn selection(project: &Path, _: &Path) -> Result<String> {
    let mut probe = Probe::open(project, FORWARD, false)?;
    probe.click(&marker(0))?;
    selected(&mut probe, 0, ORDER[0].1)?;
    for (tick, method) in ORDER.into_iter().skip(1) { probe.click(NEXT)?; selected(&mut probe, tick, method)?; }
    for (tick, method) in ORDER.into_iter().rev().skip(1) { probe.click(PREV)?; selected(&mut probe, tick, method)?; }
    let tree = probe.tree();
    let diamond = tree.iter().filter_map(|(_, node)| node.name.starts_with("Tl2dDiamond_").then_some(node.name.as_str()))
        .find(|id| hit(&tree, id).is_ok()).ok_or("no hittable property-track diamond")?.to_owned();
    probe.click(&diamond)?;
    let tree = probe.tree();
    require(has(&tree, KEY_FOOTER) && !has(&tree, EVENT_FOOTER), "property diamond did not replace the event footer")?;
    require(probe.state.anim2d.selected_key().is_some_and(|(_, tick)| tick == probe.state.anim2d.cursor), "property key did not move the cursor")?;
    // Switch through a different tick to enter T15 at the first sub-index.
    probe.click(&marker(0))?;
    probe.click(&marker(15))?;
    selected(&mut probe, 15, WINDOW)?;
    Ok("T0→T15#1→T15#2→T30→T60 and reverse; cursor and exclusive property/event footers".into())
}

#[derive(Clone, Copy)]
enum DragEnd { Drop, Escape, FocusLost }

fn drag_marker(probe: &mut Probe, from: u32, to: u32, end: DragEnd) -> Result {
    let tree = probe.tree();
    let start = hit(&tree, &marker(from))?;
    hit(&tree, &marker(to))?;
    let width = rect(&tree, "Tl2dEventLane")?.width;
    let duration = tl::clip(&probe.state).ok_or("missing drag clip")?.duration_ticks;
    let target = [start[0] + (to as f32 - from as f32) * width / duration as f32, start[1]];
    probe.pointer(start, ElementState::Pressed);
    probe.move_cursor(target);
    require(probe.state.anim2d.cursor == to, format!("event drag did not reach T{to}"))?;
    match end {
        DragEnd::Drop => {},
        DragEnd::Escape => probe.plain(KeyCode::Escape),
        DragEnd::FocusLost => probe.controls.handle_window_focus_lost(&mut probe.state, &mut probe.app),
    }
    probe.pointer(target, ElementState::Released);
    if !matches!(end, DragEnd::Drop) { require(probe.state.anim2d.cursor == from, format!("Cancelled drag did not restore T{from}"))?; }
    Ok(())
}

pub(super) fn reorder(project: &Path, output: &Path) -> Result<String> {
    let mut probe = Probe::open(project, FORWARD, false)?;
    let original = probe.document()?;
    require(slot_entries(&probe.events()?, 15) == [WINDOW, WEIGHT], "fixture lacks authored T15 ×2 order")?;
    probe.click(&marker(15))?;
    selected(&mut probe, 15, WINDOW)?;
    probe.click("Btn_Tl2dEventMoveDown")?;
    require(slot_entries(&probe.events()?, 15) == [WEIGHT, WINDOW], "Move Down failed to reorder T15")?;
    // The Play loader reads assets; save through the real button on this disposable copy.
    probe.click(SAVE)?;
    let saved = decode_events(&fs::read_to_string(&probe.clip)?)?;
    require(slot_entries(&saved, 15) == [WEIGHT, WINDOW], "reordered clip did not reach disk")?;
    let trace = run_worker(project, output, "f15")?;
    verify_f15_trace(&trace)?;

    probe.ctrl(KeyCode::KeyZ);
    require(probe.document()? == original, "one Timeline Ctrl+Z did not undo the reorder")?;
    drag_marker(&mut probe, 30, 15, DragEnd::Drop)?;
    let events = probe.events()?;
    require(slot_entries(&events, 15) == [WINDOW, WEIGHT, PULSE] && slot_entries(&events, 30).is_empty(),
        "drag did not append #3 at T15 and remove only the source at T30")?;
    require(text(&probe.tree(), &marker(15))?.contains("×3"), "T15 cluster did not display ×3")?;
    probe.ctrl(KeyCode::KeyZ);
    require(probe.document()? == original, "one Timeline Ctrl+Z did not restore T15 ×2 and T30 ×1")?;
    probe.replace_text("Input_Tl2dDurationTicks", "10")?;
    require(probe.document()? == original, "duration changed before confirmation")?;
    probe.click("Btn_Tl2dClampDuration")?;
    let clip = tl::clip(&probe.state).ok_or("missing clamped clip")?;
    require(clip.duration_ticks == 10 && clip.tracks.iter().all(|track| track.kind.key_ticks().into_iter().all(|tick| tick <= 10))
        && slot_entries(&probe.events()?, 10) == [WINDOW, WEIGHT, PULSE, "onClipTail"], "duration clamp lost key bounds or event order")?;
    probe.ctrl(KeyCode::KeyZ);
    require(probe.document()? == original, "one Timeline Ctrl+Z did not undo the duration and marker clamp")?;
    Ok("actual F15 COMMIT/dispatch onComboWeight→onComboWindow; T30 appended at T15 #3; duration clamped keys and events in one undo".into())
}

fn names_at_f15<'a>(trace: &'a str, prefix: &str) -> Vec<&'a str> {
    trace.lines().filter_map(|line| {
        let fields = line.trim_start().strip_prefix(prefix)?;
        if !fields.split_whitespace().any(|field| field == "step=15") { return None; }
        Some(fields)
    }).collect()
}

fn verify_f15_trace(trace: &str) -> Result {
    let dispatched = names_at_f15(trace, "AnimEvent2D ");
    let committed = names_at_f15(trace, "AnimEventSlot2D ");
    let expected = [("fn=\"onComboWeight\"", "idx=1"), ("fn=\"onComboWindow\"", "idx=2")];
    require(dispatched.len() == 2 && committed.len() == 2,
        format!("F15 wanted two dispatches and two receiver commits, got {} and {}", dispatched.len(), committed.len()))?;
    for (offset, (function, index)) in expected.into_iter().enumerate() {
        let has_field = |line: &str, field: &str| line.split_whitespace().any(|value| value == field);
        require([function, index, "tick=15", "slots_ok=1", "slots_err=0"].into_iter().all(|field| has_field(dispatched[offset], field))
            && [function, "status=COMMIT"].into_iter().all(|field| has_field(committed[offset], field)),
            format!("F15 row {} did not match {function} {index}: {}", offset + 1, dispatched[offset]))?;
    }
    Ok(())
}

pub(super) fn play_f15_worker(project: &Path) -> Result {
    let mut probe = Probe::open(project, FORWARD, false)?;
    probe.click("PlayButton")?;
    require(probe.state.is_playing && probe.app.world.get_non_send::<ScriptHost>().is_some_and(|host| host.enabled), "F15 worker did not start Editor Play scripts")?;
    for _ in 0..15 { probe.app.tick_fixed_once(); }
    probe.click("PlayButton")?; // The transport reuses this button for Stop.
    require(!probe.state.is_playing, "F15 worker failed to Stop")
}

pub(super) fn fault_isolation_worker(project: &Path) -> Result {
    let mut probe = Probe::open(project, "FaultIsolation", false)?;
    let author = probe.scene();
    let history = probe.history();
    let document = probe.document()?;
    let clip = fs::read(&probe.clip)?;
    let scene_path = project.join(scene_path("FaultIsolation"));
    let scene = fs::read(&scene_path)?;
    let pid = std::process::id();
    for round in 1..=2 {
        println!("FaultIsolation begin round={round} pid={pid}");
        probe.click("PlayButton")?;
        require(probe.state.is_playing && probe.app.world.get_non_send::<ScriptHost>().is_some_and(|host| host.enabled), "Play did not start script session")?;
        for _ in 0..15 { probe.state.step_play_frame(&mut probe.app); }
        let steps = probe.app.world.get_resource::<me_scene::animation_2d::AnimationRuntime2D>().map(|runtime| runtime.steps());
        require(steps == Some(15), format!("round {round} wanted F15, observed {steps:?}"))?;
        let state = probe.scene();
        let guard = state.entities.iter().find(|entity| entity.name == "Guard_StatusText").ok_or("guard missing at F15")?;
        let status = state.entities.iter().find(|entity| entity.name == "Status_EventText").ok_or("status missing at F15")?;
        require(guard.translation == [0.0; 3] && guard.ui_text.as_ref().is_some_and(|value| value.text == "Guard:CleanInit"), "faulty slot leaked author mutations")?;
        require(status.ui_text.as_ref().is_some_and(|value| value.text == "Slot1:OK#1@T15:impact"), "healthy slot did not commit or its counter did not reset")?;
        println!("FaultIsolation state round={round} pid={pid} guard=Guard:CleanInit xyz=0,0,0 healthy=Slot1:OK#1@T15:impact");
        probe.click("PlayButton")?;
        require(!probe.state.is_playing && probe.app.world.get_non_send::<ScriptHost>().is_none_or(|host| !host.enabled), "Stop left an active Play session")?;
        require(probe.scene() == author && probe.history() == history && probe.document()? == document
            && fs::read(&probe.clip)? == clip && fs::read(&scene_path)? == scene, "Stop did not restore the author snapshot, histories, and disk files")?;
        println!("FaultIsolation restored round={round} pid={pid}");
    }
    Ok(())
}

fn change_kind(probe: &mut Probe, kind: &str) -> Result {
    probe.click(PARAM_PICK)?;
    probe.click(&format!("Anim2dEventParam_{kind}"))?;
    require(text(&probe.tree(), PARAM_PICK)?.contains(kind), format!("Param kind {kind} was not selected"))
}

fn invalid_save(probe: &mut Probe, original: &[u8], sidecar: &[u8], input: &str, value: &str) -> Result {
    let history = probe.history();
    probe.replace_text(input, value)?;
    let tree = probe.tree();
    let observed = text(&tree, input)?;
    require(observed == value, format!("{input} rendered {} bytes instead of the {}-byte invalid draft", observed.len(), value.len()))?;
    let save = tree.get(widget(&tree, SAVE)?).ok_or("Save button disappeared")?;
    let disabled = save.style.hit_test_transparent || hit(&tree, SAVE).is_err() || branch(&tree, widget(&tree, SAVE)?).iter().any(|&id| {
        tree.get(id).is_some_and(|node| matches!(node.kind, WidgetKind::Label { .. })
            && [crate::theme_ext::pk::MUTED, crate::theme_ext::pk::DIM].contains(&node.style.text_color))
    });
    require(disabled, format!("Save Clip still appears enabled with {input} invalid ({:?}, {} bytes)", value.chars().take(20).collect::<String>(), value.len()))?;
    probe.mouse_activate(center(save.computed_rect));
    probe.ctrl(KeyCode::KeyS);
    require(fs::read(&probe.clip)? == original && fs::read(me_asset::AssetMeta::sidecar_path(&probe.clip))? == sidecar
        && probe.history() == history, format!("invalid {input} changed the clip, sidecar or scene history"))
}

pub(super) fn save_gate(project: &Path, _: &Path) -> Result<String> {
    let mut probe = Probe::open(project, FORWARD, false)?;
    probe.click(&marker(15))?;
    probe.click(FUNC_PICK)?;
    let methods = text(&probe.tree(), METHOD_POPUP)?;
    require(methods.contains(WINDOW) && methods.contains(WEIGHT), format!("method picker omitted public fixture methods: {methods:?}"))?;
    let reserved = ["onAwake", "onEnable", "onStart", "onFixedUpdate", "onUpdate", "onDisable", "onDestroy",
        "onCanvasClick", "onSliderChanged", "onToggleChanged", "onDropdownChanged", "onTriggerEnter2D", "onCanvasAction", "onCanvasInput"];
    require(!methods.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_').any(|word| reserved.contains(&word)),
        format!("method picker exposed reserved hooks: {methods:?}"))?;
    probe.plain(KeyCode::Escape);
    let original = fs::read(&probe.clip)?;
    let meta = me_asset::AssetMeta::sidecar_path(&probe.clip);
    let sidecar = fs::read(&meta)?;
    probe.replace_text(PARAM_VALUE, "3")?;
    require(probe.state.anim2d.dirty(), "illegal-save check needs an unsaved, valid change")?;
    for invalid in ["", "bad-name", "onUpdate"] { invalid_save(&mut probe, &original, &sidecar, FUNC, invalid)?; }
    probe.replace_text(FUNC, WINDOW)?;
    change_kind(&mut probe, "Float")?;
    invalid_save(&mut probe, &original, &sidecar, PARAM_VALUE, "NaN")?;
    probe.replace_text(PARAM_VALUE, "0.5")?;
    change_kind(&mut probe, "String")?;
    invalid_save(&mut probe, &original, &sidecar, PARAM_VALUE, &"x".repeat(260))?;
    probe.replace_text(PARAM_VALUE, "ok")?;
    change_kind(&mut probe, "Float")?;
    probe.replace_text(PARAM_VALUE, "-0.0")?;
    probe.click(SAVE)?;
    let saved = decode_events(&fs::read_to_string(&probe.clip)?)?;
    require(saved.iter().any(|event| event.tick == 15 && event.function == WINDOW && matches!(event.param, Param::Float(value) if value.to_bits() == 0)),
        "saving negative zero did not write canonical +0.0")?;
    require(fs::read(meta)? == sidecar, "valid save rewrote clip sidecar")?;
    Ok("public method picker; 5 invalid drafts blocked by click and Ctrl+S with identical file/sidecar bytes; +0.0 serialized".into())
}

fn binding(probe: &Probe, owner: Entity, slot: u32) -> Option<Target> {
    probe.app.world.get::<AnimationPlayer2D>(owner)?.bindings().get(&slot).copied()
}

fn target_with_method(probe: &mut Probe, method: &str) -> Result<Entity> {
    let named: Vec<_> = probe.app.world.query::<(Entity, &SceneName, &ScriptComponents)>().iter(&probe.app.world)
        .filter_map(|(entity, name, scripts)| {
            if !EditorState::is_entity_active(&probe.app, entity) { return None; }
            let found = scripts.slots.iter().filter(|slot| slot.enabled).any(|slot| {
                crate::inspector_panel::script_assets::resolve_asset(&probe.state, slot.script_guid, &slot.script_path)
                    .and_then(|path| fs::read_to_string(path).ok())
                    .is_some_and(|source| source.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_').any(|token| token == method))
            });
            found.then_some((name.0.clone(), entity))
        }).collect();
    named.into_iter().min_by_key(|(name, entity)| (name.clone(), entity.to_bits())).map(|(_, entity)| entity)
        .ok_or_else(|| format!("fixture has no active receiver script containing {method}").into())
}

pub(super) fn bindings(project: &Path, _: &Path) -> Result<String> {
    let mut probe = Probe::open(project, INVALID, false)?;
    let owner = probe.owner()?;
    let document = probe.document()?;
    let history = probe.history();
    require(!history.2, "fixture started with Scene *")?;
    let receiver = target_with_method(&mut probe, "onUnboundSlotHit")?;
    let slot5 = binding(&probe, owner, 5).and_then(|target| target.target(&probe.app.world)).ok_or("fixture Slot 5 is not bound to a live entity")?;
    let stable5 = me_scene::scene_record_id(&probe.app.world, slot5).ok_or("Slot 5 target lacks a stable record ID")?;
    require(binding(&probe, owner, 3).is_none(), "fixture Slot 3 is already bound")?;
    probe.click(&marker(25))?;
    selected(&mut probe, 25, "onUnboundSlotHit")?;
    require(text(&probe.tree(), "Tl2dEventStatus")? == "Slot 3 Unbound", "Slot 3 did not show its unbound warning")?;
    probe.click("Btn_Tl2dEventBindSlot")?;
    let choice = format!("Anim2dBind_3_{}", receiver.to_bits());
    for _ in 0..12 {
        let tree = probe.tree();
        if has(&tree, &choice) { break; }
        probe.click("CanvasPickerNext")?;
    }
    probe.click(&choice)?;
    require(binding(&probe, owner, 3).and_then(|target| target.target(&probe.app.world)) == Some(receiver)
        && probe.history().0 == history.0 + 1 && probe.history().2 && probe.document()? == document,
        "Slot 3 binding did not add exactly one scene transaction without altering the clip")?;
    let tree = probe.tree();
    let receiver_status = text(&tree, "Anim2dReceiver_3::state")?;
    require(receiver_status.contains("Ready") && !has(&tree, "Tl2dEventStatus"),
        format!("Slot 3 did not become ready: {receiver_status}"))?;

    probe.state.hierarchy_search = probe.app.world.get::<SceneName>(slot5).ok_or("missing Slot 5 name")?.0.clone();
    probe.click(&format!("EntityRow_{}", slot5.to_bits()))?;
    require(probe.state.focus_panel == FocusPanel::Hierarchy && probe.state.selected == Some(slot5), "Hierarchy did not focus Slot 5 target")?;
    probe.plain(KeyCode::Delete);
    require(probe.app.world.get_entity(slot5).is_err() && probe.history().0 == history.0 + 2, "Hierarchy Delete did not remove Slot 5 target in one scene transaction")?;
    probe.state.hierarchy_search.clear();
    probe.select(owner);
    probe.click(&marker(30))?;
    let missing = text(&probe.tree(), "Tl2dEventStatus")?;
    require(missing.contains("Missing") && missing.contains(&stable5.to_string()), format!("Slot 5 did not display Missing(#{stable5}): {missing}"))?;
    require(binding(&probe, owner, 5).is_some_and(|target| target.stable_id() == stable5 && target.target(&probe.app.world).is_none()), "lost Slot 5 stable reference")?;
    probe.state.focus_panel = FocusPanel::Hierarchy;
    probe.ctrl(KeyCode::KeyZ);
    let restored = binding(&probe, owner, 5).and_then(|target| target.target(&probe.app.world)).ok_or("one Ctrl+Z did not reconnect Slot 5")?;
    require(me_scene::scene_record_id(&probe.app.world, restored) == Some(stable5) && probe.history().0 == history.0 + 1 && probe.document()? == document,
        "Slot 5 Ctrl+Z did not restore the same source record and scene history")?;
    let tree = probe.tree();
    let receiver_status = text(&tree, "Anim2dReceiver_5::state")?;
    require(receiver_status.contains("Ready") && !has(&tree, "Tl2dEventStatus"),
        format!("Slot 5 still not ready: {receiver_status}"))?;
    Ok(format!("Slot 3 repaired in one scene transaction; Slot 5 Missing(#{stable5}) revived and reconnected by one scene Ctrl+Z"))
}

pub(super) fn history_and_stop(project: &Path, output: &Path) -> Result<String> {
    let mut probe = Probe::open(project, FORWARD, false)?;
    let owner = probe.owner()?;
    let history = probe.history();
    let scene = probe.scene();
    let original = probe.document()?;
    require(!history.2, "fixture started with Scene *")?;
    for end in [DragEnd::Escape, DragEnd::FocusLost] {
        drag_marker(&mut probe, 30, 15, end)?;
        require(probe.document()? == original && probe.history() == history, "Cancelled drag changed clip or scene history")?;
    }

    probe.click(&marker(15))?;
    probe.plain(KeyCode::KeyE);
    if probe.state.focused_input != crate::state::FocusedInput::None { probe.plain(KeyCode::Enter); }
    let added = probe.document()?;
    require(slot_entries(&probe.events()?, 15) == [WINDOW, WEIGHT, "onAnimEvent"], "E did not append one default event")?;
    probe.replace_text(FUNC, "onProbeEvent")?;
    let edited = probe.document()?;
    require(slot_entries(&probe.events()?, 15) == [WINDOW, WEIGHT, "onProbeEvent"], "Function edit changed more than the appended event")?;
    require(probe.state.focus_panel == FocusPanel::Timeline, "Function edit failed to retain Timeline focus")?;
    probe.plain(KeyCode::Delete);
    require(probe.document()? == original && probe.app.world.get_entity(owner).is_ok() && probe.history() == history,
        "Timeline Delete affected the scene or did not remove exactly one event")?;
    for expected in [&edited, &added, &original, &original] {
        probe.ctrl(KeyCode::KeyZ);
        require(probe.document()? == *expected && probe.history() == history, "Timeline Undo was not a single isolated history checkpoint")?;
    }
    for expected in [&added, &edited, &original] {
        probe.ctrl(KeyCode::KeyY);
        require(probe.document()? == *expected && probe.history() == history, "Timeline Redo was not a single isolated history checkpoint")?;
    }
    probe.ctrl(KeyCode::KeyZ); // Restore edited unsaved Clip * and leave a redo to test after Stop.
    probe.click(&marker(0))?;
    probe.click(&marker(15))?;
    probe.click(NEXT)?;
    selected(&mut probe, 15, WEIGHT)?;
    let preview = probe.state.anim2d.preview.ok_or("T15 selection did not start paused local preview")?;
    require(preview.tick == 15 && !preview.playing && probe.state.anim2d.dirty() && text(&probe.tree(), "Tl2dTransport")?.contains("Clip *"),
        "missing paused T15 Clip * precondition")?;
    probe.click("PlayButton")?;
    require(probe.state.is_playing && probe.state.anim2d.preview.is_none(), "Play did not suspend local preview")?;
    let play_tree = probe.tree();
    require(text(&play_tree, "Tl2dTransport")?.contains("Play Mode") && ![ADD, SAVE, FUNC].into_iter().any(|id| has(&play_tree, id)),
        "Play did not lock Timeline editing")?;
    require(tl::display_clip(&probe.state).is_some_and(|clip| clip.events.len() == 5), "Play did not use the frozen disk clip")?;
    probe.app.tick_fixed_once();
    probe.click("PlayButton")?;
    selected(&mut probe, 15, WEIGHT)?;
    require(!probe.state.is_playing && probe.scene() == scene && probe.history() == history && probe.document()? == edited
        && probe.state.anim2d.dirty() && probe.state.anim2d.preview.is_some_and(|p| p.tick == preview.tick && p.guid == preview.guid && p.playing == preview.playing),
        "Stop did not restore the scene, unchanged scene history, T15 #2 and unsaved paused Clip *")?;
    probe.state.focus_panel = FocusPanel::Timeline;
    probe.ctrl(KeyCode::KeyY);
    require(probe.document()? == original, "Stop did not preserve the Clip redo stack")?;
    let trace = run_worker(project, output, "edit")?;
    require(!trace.lines().any(|line| line.trim_start().starts_with("AnimEvent")), "Edit scrub/preview/step emitted animation event runtime records")?;
    require(trace.lines().any(|line| line == "Edit side effects: dispatch=0 play_vm=0 author_writes=0"),
        "Edit runtime worker did not report the three zero-side-effect witnesses")?;
    Ok("Clip add/edit/delete each one undo; Esc/focus loss none; Play locks disk clip; scene history untouched; Stop restored unsaved paused T15 #2 and redo; Edit three zero witnesses".into())
}

pub(super) fn edit_worker(project: &Path) -> Result {
    let mut probe = Probe::open(project, FORWARD, false)?;
    // The base plugin owns a dormant VM at boot. Removing it makes any Edit session re-creation observable.
    let dormant = probe.app.world.remove_non_send::<ScriptHost>();
    require(dormant.is_none_or(|host| !host.enabled), "Edit began with an active Play VM")?;
    let history = probe.history();
    let document = probe.document()?;
    let scene = probe.scene();
    let scene_file = project.join(scene_path(FORWARD));
    let clip_bytes = fs::read(&probe.clip)?;
    let scene_bytes = fs::read(&scene_file)?;
    let status = probe.app.world.query::<(Entity, &SceneName)>().iter(&probe.app.world)
        .find_map(|(entity, name)| (name.0 == "Status_EventText").then_some(entity)).ok_or("missing Status_EventText")?;
    let unchanged = |probe: &mut Probe| -> Result {
        require(probe.app.world.get_non_send::<ScriptHost>().is_none() && !probe.state.is_playing, "Edit instantiated a Play ScriptHost")?;
        require(probe.app.world.get::<me_scene::UiText>(status).is_some_and(|text| text.text == "Edit:Ready") &&
            probe.scene() == scene && probe.history() == history && probe.document()? == document, "Edit modified an author component, dirty flag or history")
    };
    let ruler = rect(&probe.tree(), "Timeline2dRuler")?;
    let point = |tick: f32| [ruler.x + ruler.width * tick / 60.0, ruler.y + ruler.height * 0.5];
    probe.pointer(point(1.0), ElementState::Pressed);
    for tick in [15, 30, 59, 30, 1, 15] {
        probe.move_cursor(point(tick as f32));
        require(probe.state.anim2d.cursor == tick, format!("Edit scrub did not reach T{tick}"))?;
        unchanged(&mut probe)?;
    }
    probe.pointer(point(15.0), ElementState::Released);
    require(text(&probe.tree(), "Anim2dPreviewBanner::eventHit")?.contains("[Muted]"), "T15 preview lacks the muted event witness")?;
    probe.click("Btn_Tl2dNext")?;
    require(probe.state.anim2d.cursor == 16, "Edit step forward did not reach T16")?;
    probe.click("Btn_Tl2dBack")?;
    require(probe.state.anim2d.cursor == 15, "Edit step back did not reach T15")?;
    unchanged(&mut probe)?;
    for _ in 0..2 {
        probe.click(&marker(0))?;
        probe.click("Btn_Tl2dPlay")?;
        for _ in 0..4 { tl::advance(&mut probe.state, 0.25); probe.app.tick_edit_only(); unchanged(&mut probe)?; }
        require(probe.state.anim2d.cursor == 60, "Edit local preview did not reach the final tick")?;
    }
    probe.click("Btn_Tl2dExitPreview")?;
    unchanged(&mut probe)?;
    require(fs::read(&probe.clip)? == clip_bytes && fs::read(scene_file)? == scene_bytes, "Edit wrote the scene or clip to disk")?;
    println!("Edit side effects: dispatch=0 play_vm=0 author_writes=0");
    Ok(())
}

#[cfg(test)]
#[test]
fn headless_anim2d_events_f15_parser_rejects_wrong_order_and_failed_receiver() {
    let weighted = r#"AnimEvent2D seq=2 step=15 tick=15 idx=1 fn="onComboWeight" slots_ok=1 slots_err=0"#;
    let window = r#"AnimEvent2D seq=3 step=15 tick=15 idx=2 fn="onComboWindow" slots_ok=1 slots_err=0"#;
    let committed = r#"AnimEventSlot2D seq=2 step=15 fn="onComboWeight" status=COMMIT
AnimEventSlot2D seq=3 step=15 fn="onComboWindow" status=COMMIT"#;
    let valid = format!("{weighted}\n{window}\n{committed}");
    assert!(verify_f15_trace(&valid).is_ok());
    assert!(verify_f15_trace(&format!("{window}\n{weighted}\n{committed}")).is_err());
    assert!(verify_f15_trace(&valid.replace("status=COMMIT", "status=ROLLBACK")).is_err());
    assert!(verify_f15_trace(&format!("{valid}\n{window}")).is_err());
}
