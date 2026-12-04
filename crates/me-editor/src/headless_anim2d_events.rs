//! Offscreen Timeline 2D checks and deterministic animation event replay.

use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput,
    state::{EditorState, FocusPanel}, timeline_2d_actions as tl, workspace};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneName, TransactionLog, animation_2d::{AnimationDriver2D, AnimationPlayer2D}};
use me_ui::{DockNode, DockTab, SplitAxis, UiNodeId, UiRect, UiTree, WidgetKind};
use serde::Deserialize;
use std::{error::Error, fs, path::{Path, PathBuf}, process::Command};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

mod interaction;
mod layout;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;
const PACK: &str = "assets/animation-clip-events";
const FORWARD: &str = "ForwardOnce";
const INVALID: &str = "InvalidTargets";
const WORKER: &str = "--animation-event-probe-worker";
const VERIFY: &str = "--verify-animation-events";
const NEXT: &str = "Btn_Tl2dNextEvent";
const PREV: &str = "Btn_Tl2dPrevEvent";
const ADD: &str = "Btn_Tl2dAddEvent";
const FUNC: &str = "Input_Tl2dEventFunc";
const FUNC_PICK: &str = "Btn_Tl2dPickEventFunc";
const PARAM_PICK: &str = "Pick_Tl2dEventParamKind";
const PARAM_VALUE: &str = "Input_Tl2dEventParamVal";
const SAVE: &str = "Btn_Tl2dSave";
const EVENT_FOOTER: &str = "Tl2dEventFooter";
const KEY_FOOTER: &str = "Tl2dKeyFooter";
const METHOD_POPUP: &str = "Popover_Tl2dEventMethodPicker";
const CLUSTER: &str = "Btn_Tl2dEventClusterBtn";
const CLUSTER_POPUP: &str = "Popover_Tl2dSameTickList";

type Check = fn(&Path, &Path) -> Result<String>;
const CASES: [(&str, &[&str], Check); 6] = [
    ("UE-AE-01", &[FORWARD], interaction::selection),
    ("UE-AE-02", &[FORWARD], interaction::reorder),
    ("UE-AE-03", &[FORWARD], interaction::save_gate),
    ("UE-AE-04", &[INVALID], interaction::bindings),
    ("UE-AE-05", &[FORWARD], interaction::history_and_stop),
    ("UE-AE-06", &[FORWARD, INVALID], layout::check),
];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| matches!(arg.as_str(), VERIFY | WORKER))?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "animation event verification requires --nographics")?;
        let dir = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("missing output or worker project directory")?;
        if args[index] == WORKER {
            return match &args[index + 2..] {
                [mode] if mode == "f15" => interaction::play_f15_worker(Path::new(dir)),
                [mode] if mode == "fault-isolation" => interaction::fault_isolation_worker(Path::new(dir)),
                [mode] if mode == "edit" => interaction::edit_worker(Path::new(dir)),
                [mode, scene, steps] if mode == "replay" => {
                    let steps: u32 = steps.parse().map_err(|_| "replay requires a u32 fixed-step count")?;
                    replay(Path::new(dir), Path::new(scene), steps)
                }
                [mode, scene] if mode == "prepare-g1" => prepare_g1(Path::new(dir), Path::new(scene)),
                _ => Err("expected worker mode f15, fault-isolation, edit, replay <scene> <steps>, or prepare-g1 <scene>".into()),
            };
        }
        if args.get(index + 2).is_some_and(|arg| arg == "--edit-only") {
            return verify_edit(Path::new(dir));
        }
        if args.get(index + 2).is_some_and(|arg| arg == "--fault-only") {
            return verify_fault_isolation(Path::new(dir));
        }
        verify(Path::new(dir))
    })())
}

fn replay(project: &Path, scene: &Path, steps: u32) -> Result {
    let project = project.canonicalize()?;
    let scene = me_project::contained_file(&project, scene, "SceneMissing")?;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = project.clone();
    state.open_project_assets_dir(me_project::asset_mount(&project));
    state.open_scene_document(&scene, &mut app)?;
    state.enter_play_mode(&mut app);
    let outcome = (|| {
        require(state.is_playing && app.world.get_non_send::<me_script::ScriptHost>().is_some_and(|host| host.enabled),
            "Editor Play did not start its script session")?;
        for _ in 0..steps { state.step_play_frame(&mut app); }
        let actual = app.world.get_resource::<me_scene::animation_2d::AnimationRuntime2D>().map(|runtime| runtime.steps());
        require(actual == Some(steps.into()), format!("wanted {steps} animation steps, observed {actual:?}"))
    })();
    state.exit_play_mode(&mut app);
    outcome?;
    require(!state.is_playing, "Editor did not finish Stop")
}

fn prepare_g1(project: &Path, scene: &Path) -> Result {
    use me_anim::controller::{AnimatorController, AnimatorParamValue, ConditionOp};
    let project = project.canonicalize()?;
    // The runner creates this marker only inside a per-checkpoint staging copy.
    fs::remove_file(me_project::contained_file(&project, Path::new(".prepare-animation-event-g1"), "G1StagingMarkerMissing")?)?;
    let scene_path = me_project::contained_file(&project, scene, "SceneMissing")?;
    let mut scene = me_scene::format::load_scene_ron(&scene_path)?;
    let mut owners = scene.entities.iter_mut().filter_map(|entity| {
        let AnimationDriver2D::Animator(reference) = &entity.animation_player_2d.as_ref()?.driver else { return None; };
        let path = reference.path.clone();
        (Path::new(&path).file_name()?.to_str()? == "Combat.controller.ron").then_some((path, entity))
    });
    let (controller_path, owner) = owners.next().ok_or("G1 scene has no Combat controller owner")?;
    require(owners.next().is_none(), "G1 scene has more than one Combat controller owner")?;
    let path = me_project::contained_file(&project, Path::new(&controller_path), "ControllerMissing")?;
    let mut controller: AnimatorController = ron::from_str(&fs::read_to_string(&path)?)?;
    require(controller.parameters.iter().any(|param| param.name == "ForceAttack" && param.value == AnimatorParamValue::Bool(false)),
        "G1 requires ForceAttack to start false")?;
    controller.transitions.retain(|edge| !edge.has_exit_time && edge.condition.as_ref().is_some_and(|cond| cond.param == "ForceAttack" && cond.op == ConditionOp::IfTrue));
    require(controller.transitions.len() == 1, "G1 requires exactly one ForceAttack condition transition")?;

    let mut force_fields = owner.scripts.iter_mut()
        .filter(|slot| slot.enabled && slot.script_path == "assets/animation-clip-events/Scripts/EventControl.js")
        .flat_map(|slot| &mut slot.fields).filter(|field| field.name == "force_attack_step");
    let field = force_fields.next().ok_or("G1 requires the EventControl force_attack_step field")?;
    require(force_fields.next().is_none() && matches!(field.value, me_script::ScriptFieldValue::I32(-1)),
        "G1 requires one disabled i32 force_attack_step field")?;
    field.value = me_script::ScriptFieldValue::I32(30);
    fs::write(path, ron::ser::to_string_pretty(&controller, Default::default())?)?;
    me_scene::format::save_scene_ron(&scene_path, &scene)?;
    println!("G1 prepared: condition only, ForceAttack at F30");
    Ok(())
}

fn verify_edit(output: &Path) -> Result {
    fs::create_dir_all(output)?;
    let scratch = Scratch::new(&output.canonicalize()?, "edit-only")?;
    crate::headless_canvas::copy_fixture(&std::env::current_dir()?.join(PACK), &scratch.path.join(PACK))?;
    interaction::edit_worker(&scratch.path)
}

fn verify_fault_isolation(output: &Path) -> Result {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let scratch = Scratch::new(&output, "fault-isolation")?;
    crate::headless_canvas::copy_fixture(&std::env::current_dir()?.join(PACK), &scratch.path.join(PACK))?;
    let trace = run_worker(&scratch.path, &output, "fault-isolation")?;
    let mut worker = None;
    for round in 1..=2 {
        let begin = format!("FaultIsolation begin round={round} pid=");
        let (_, trace) = trace.split_once(&begin).ok_or("missing round start")?;
        let (pid, trace) = trace.split_once('\n').ok_or("missing worker PID")?;
        let pid = pid.trim().parse::<u32>()?;
        require(worker.replace(pid).is_none_or(|first| first == pid), "rounds ran in different Editor processes")?;
        let end = format!("FaultIsolation restored round={round} pid={pid}");
        let (trace, _) = trace.split_once(&end).ok_or("missing author restoration witness")?;
        let slots: Vec<_> = trace.lines().filter(|line| line.starts_with("AnimEventSlot2D ")).collect();
        let has = |line: &str, fields: &[&str]| fields.iter().all(|field| line.split_whitespace().any(|word| word == *field));
        require(slots.len() == 2 && has(slots[0], &["step=15", "status=ROLLBACK", "ops=2"]) && slots[0].contains("Slot0EventBoom")
            && has(slots[1], &["step=15", "status=COMMIT", "ops=1"]), format!("F15 round {round} slot receipts differ: {slots:?}"))?;
        require(!trace.lines().any(|line| line.starts_with("AnimEventWarn2D ")), format!("round {round} had an unexpected event warning"))?;
        println!("FaultIsolation PASS round={round} pid={pid} rollback=1 commit=1 warnings=0 author_restored=true");
    }
    Ok(())
}

fn verify(output: &Path) -> Result {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let source = std::env::current_dir()?;
    let mut report = String::new();
    let mut counts = [0; 3];
    for (id, scenes, check) in CASES {
        let missing = scenes.iter().flat_map(|name| [scene_path(name), clip_path(name)])
            .find(|path| !source.join(path).is_file());
        let result = if let Some(missing) = missing {
            counts[2] += 1;
            format!("{id} BLOCKED missing fixture {}", missing.display())
        } else {
            let checked = std::panic::catch_unwind(|| -> Result<String> {
                let scratch = Scratch::new(&output, id)?;
                crate::headless_canvas::copy_fixture(&source.join(PACK), &scratch.path.join(PACK))?;
                check(&scratch.path, &output)
            }).unwrap_or_else(|panic| {
                let text = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("unknown probe panic");
                Err(format!("probe panicked: {text}").into())
            });
            match checked {
                Ok(detail) => { counts[0] += 1; format!("{id} PASS {detail}") }
                Err(error) => { counts[1] += 1; format!("{id} FAIL {error}") }
            }
        };
        note(&mut report, &result.replace(['\r', '\n'], " "));
    }
    let [passed, failed, blocked] = counts;
    note(&mut report, &format!("summary passed={passed} failed={failed} blocked={blocked}"));
    fs::write(output.join("ue-animation-events.txt"), report)?;
    require(passed == CASES.len(), format!("{failed} failed, {blocked} blocked; see ue-animation-events.txt"))
}

fn note(report: &mut String, line: &str) {
    println!("{line}");
    report.push_str(line);
    report.push('\n');
}

struct Scratch { path: PathBuf, parent: PathBuf }

impl Scratch {
    fn new(parent: &Path, id: &str) -> Result<Self> {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
        let path = parent.join(format!(".{id}-{}-{nonce}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self { path, parent: parent.into() })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Ok(path) = self.path.canonicalize() && path.parent() == Some(&self.parent) && path == self.path
            && let Err(error) = fs::remove_dir_all(path)
        {
            eprintln!("animation event scratch cleanup failed: {error}");
        }
    }
}

fn require(condition: bool, detail: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(detail.into().into()) }
}

fn scene_path(name: &str) -> PathBuf { Path::new(PACK).join("scenes").join(format!("{name}.mscene.ron")) }
fn clip_path(name: &str) -> PathBuf { Path::new(PACK).join("Animations").join(format!("{name}.anim2d.ron")) }

fn run_worker(project: &Path, output: &Path, phase: &str) -> Result<String> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("--nographics").arg(WORKER).arg(project).arg(phase);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let result = cmd.output()?;
    let out = String::from_utf8_lossy(&result.stdout);
    let err = String::from_utf8_lossy(&result.stderr);
    fs::write(output.join(format!("{phase}-worker.log")), format!("{out}\n{err}"))?;
    require(result.status.success(), format!("{phase} runtime worker exited {}; see {phase}-worker.log", result.status))?;
    Ok(out.into_owned())
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Event {
    tick: u32,
    #[serde(default)]
    slot: u32,
    function: String,
    #[serde(default)]
    param: Param,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
enum Param {
    #[default]
    None,
    Int(i32),
    Float(f32),
    Bool(bool),
    String(String),
}

#[derive(Deserialize)]
struct ClipEvents {
    #[serde(default)]
    events: Vec<Event>,
}

// Inspect the published v1 RON contract, including drafts that strict Save must reject.
fn decode_events(ron: &str) -> Result<Vec<Event>> { Ok(ron::from_str::<ClipEvents>(ron)?.events) }

struct Probe {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    size: [f32; 2],
    clip: PathBuf,
}

impl Probe {
    fn open(project: &Path, name: &str, narrow: bool) -> Result<Self> {
        let size = if narrow { [880.0, 640.0] } else { [1600.0, 900.0] };
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.project_root = project.into();
        state.open_project_assets_dir(project.join("assets"));
        state.apply_layout(crate::state::EditorLayout::Default);
        state.dock.maximized = None;
        state.show_activity_bar = false;
        let tabs = |ids: &[&str]| Box::new(DockNode::Tabs { active: 0, tabs: ids.iter().map(|id| DockTab::new(id, id, true)).collect() });
        let middle = DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.46, first: tabs(&["scene_view", "game_view"]), second: tabs(&["timeline", "project"]) };
        let inspector = if narrow { 200.0 } else { 320.0 };
        let remaining = size[0] - 243.0;
        state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: 240.0 / (size[0] - 3.0),
            first: tabs(&["hierarchy"]), second: Box::new(DockNode::Split {
                axis: SplitAxis::Horizontal, ratio: (remaining - 3.0 - inspector) / (remaining - 3.0),
                first: Box::new(middle), second: tabs(&["inspector"]),
            }) };
        let clip = project.join(clip_path(name));
        state.open_scene_document(&project.join(scene_path(name)), &mut app)?;
        let mut probe = Self { app, state, controls: EditorInputController::default(), size, clip };
        let owner = probe.owner()?;
        probe.select(owner);
        tl::sync(&mut probe.state, &probe.app);
        let active = probe.state.anim2d.active.as_ref().ok_or("Timeline did not attach to the fixture player")?;
        require(Path::new(&active.path).file_name() == probe.clip.file_name(), format!("unexpected Timeline clip {}", active.path))?;
        Ok(probe)
    }

    fn owner(&mut self) -> Result<Entity> {
        let clip = self.clip.file_name();
        let matches: Vec<_> = self.app.world.query::<(Entity, &AnimationPlayer2D)>().iter(&self.app.world).filter_map(|(entity, player)| {
            matches!(&player.driver, AnimationDriver2D::Timeline(reference) if Path::new(&reference.path).file_name() == clip).then_some(entity)
        }).collect();
        match matches.as_slice() {
            [entity] => Ok(*entity),
            _ => Err(format!("expected one AnimationPlayer2D for {}, found {}", self.clip.display(), matches.len()).into()),
        }
    }

    fn select(&mut self, entity: Entity) {
        self.state.select_entity(Some(entity), &self.app);
        self.state.focus_panel = FocusPanel::Hierarchy;
        tl::sync(&mut self.state, &self.app);
    }

    fn tree(&mut self) -> UiTree {
        tl::sync(&mut self.state, &self.app);
        tl::refresh_diagnostics(&mut self.state, &mut self.app);
        workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, self.size[0], self.size[1])
    }

    fn move_cursor(&mut self, point: [f32; 2]) {
        let tree = self.tree();
        self.controls.handle_cursor_moved(point[0], point[1], Some(&tree), &mut self.state, &mut self.app);
    }

    fn pointer(&mut self, point: [f32; 2], edge: ElementState) {
        self.move_cursor(point);
        let tree = self.tree();
        self.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, None);
        self.state.flush_game_input(&mut self.app);
        self.app.tick_edit_only();
    }

    fn click(&mut self, id: &str) -> Result {
        let point = hit(&self.tree(), id)?;
        self.pointer(point, ElementState::Pressed);
        self.pointer(point, ElementState::Released);
        Ok(())
    }

    fn mouse_activate(&mut self, point: [f32; 2]) {
        self.pointer(point, ElementState::Pressed);
        self.pointer(point, ElementState::Released);
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = ModifiersState::empty();
    }

    fn plain(&mut self, code: KeyCode) { self.key(code, ModifiersState::empty()); }
    fn ctrl(&mut self, code: KeyCode) { self.key(code, ModifiersState::CONTROL); }

    fn replace_text(&mut self, id: &str, value: &str) -> Result {
        self.click(id)?;
        self.ctrl(KeyCode::KeyA);
        self.plain(KeyCode::Backspace);
        if !value.is_empty() {
            self.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) }, &mut self.state, &mut self.app, None);
        }
        self.plain(KeyCode::Enter);
        Ok(())
    }

    fn document(&self) -> Result<String> { Ok(ron::ser::to_string(tl::clip(&self.state).ok_or("missing clip document")?)?) }
    fn events(&self) -> Result<Vec<Event>> { decode_events(&self.document()?) }

    fn scene(&mut self) -> me_scene::SceneAsset { me_scene::format::capture_scene_document(&mut self.app.world, "Animation event probe") }

    fn history(&self) -> (usize, usize, bool) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len(), self.state.scene_dirty)
    }
}

fn widget(tree: &UiTree, name: &str) -> Result<UiNodeId> {
    tree.iter().find(|(_, node)| node.name == name).map(|(id, _)| id).ok_or_else(|| format!("missing widget {name}").into())
}

fn rect(tree: &UiTree, name: &str) -> Result<UiRect> { Ok(tree.get(widget(tree, name)?).ok_or("widget disappeared")?.computed_rect) }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn hit(tree: &UiTree, name: &str) -> Result<[f32; 2]> {
    let bounds = rect(tree, name)?;
    require(bounds.width > 0.0 && bounds.height > 0.0, format!("{name} has zero-size hit region"))?;
    let point = center(bounds);
    let actual = hover_name(tree, point[0], point[1]);
    require(actual == name, format!("{name} center {point:?} hit {actual:?}"))?;
    Ok(point)
}

fn branch(tree: &UiTree, root: UiNodeId) -> Vec<UiNodeId> {
    let mut result = Vec::new();
    let mut remaining = vec![root];
    while let Some(id) = remaining.pop() {
        result.push(id);
        if let Some(node) = tree.get(id) { remaining.extend(node.children.iter().rev()); }
    }
    result
}

fn text(tree: &UiTree, root: &str) -> Result<String> {
    Ok(branch(tree, widget(tree, root)?).into_iter().filter_map(|id| {
        match &tree.get(id)?.kind {
            WidgetKind::Label { text, .. } | WidgetKind::Button { label: text, .. } | WidgetKind::TextInput { value: text, .. } if !text.is_empty() => Some(text.as_str()),
            _ => None,
        }
    }).collect::<Vec<_>>().join(" "))
}

fn marker(tick: u32) -> String { format!("Tl2dEventMarker_{tick}") }
fn has(tree: &UiTree, name: &str) -> bool { tree.iter().any(|(_, node)| node.name == name) }

#[cfg(test)]
#[test]
fn headless_anim2d_events_requires_nographics_and_an_output_directory() {
    let parse = |args: &[&str]| run_if_requested(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>());
    assert!(parse(&["--nographics"]).is_none());
    assert!(parse(&[VERIFY, "scratch"]).unwrap().is_err());
    assert!(parse(&["--nographics", VERIFY]).unwrap().is_err());
    assert!(parse(&["--nographics", WORKER, "scratch", "unknown"]).unwrap().is_err());
    assert!(parse(&["--nographics", WORKER, "scratch", "replay", "scene.mscene.ron"]).unwrap().is_err());
    let error = parse(&["--nographics", WORKER, "scratch", "replay", "scene.mscene.ron", "-1"]).unwrap().unwrap_err();
    assert!(error.to_string().contains("fixed-step count"));
}
