use super::*;
use std::{
    env,
    process::Command,
    thread,
    time::{Duration, Instant},
};

const CHILD: &str = "ME_COPILOT_EDITOR_OFFLINE_STAGE";
const PROMPT: &str = "请解释这段逻辑\n第二行 🌿";
const FIRST: &str = "离线回复第一段";
const REPLY: &str = "离线回复第一段\n第二段 🌿";
const BRIDGE: &str = r#"
import assert from 'node:assert/strict';
import { appendFileSync, existsSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { setTimeout } from 'node:timers/promises';

const emit = frame => console.log(JSON.stringify(frame));
const input = createInterface({ input: process.stdin });
for await (const line of input) {
    const request = JSON.parse(line);
    appendFileSync(new URL('requests.ndjson', import.meta.url), line + '\n');
    if (request.op === 'models') {
        assert.deepEqual(request, { op: 'models' });
        emit({ type: 'models', models: [
            { id: 'first', name: 'Offline First' },
            { id: 'second', name: 'Offline Second' },
        ] });
    } else {
        assert.equal(request.op, 'chat');
        assert.equal(request.model, 'second');
        assert.equal(request.messages.length, 2);
        assert.equal(request.messages[0].role, 'system');
        assert.deepEqual(request.messages[1], { role: 'user', content: '请解释这段逻辑\n第二行 🌿' });
        emit({ type: 'delta', text: '离线回复第一段' });
        const release = new URL('release-reply', import.meta.url);
        for (let attempt = 0; !existsSync(release); ++attempt) {
            assert.ok(attempt < 1500, 'Editor did not display the first delta');
            await setTimeout(10);
        }
        emit({ type: 'delta', text: '\n第二段 🌿' });
        emit({ type: 'text', text: '离线回复第一段\n第二段 🌿' });
    }
    break;
}
"#;

#[test]
#[ignore = "requires local Node.js for an isolated Copilot editor round trip"]
fn copilot_editor_offline_round_trip() {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/production/case/copilot-editor-offline");
    if let Some(stage) = env::var_os(CHILD).map(PathBuf::from) {
        // A direct invocation with a stale or incomplete marker must fail before provider selection.
        assert!(stage.is_absolute() && stage.is_dir());
        assert_eq!(stage.parent(), Some(parent.canonicalize().unwrap().as_path()));
        assert!(stage.file_name().unwrap().to_string_lossy().starts_with(".mengine-stage-"));
        assert_eq!(stage.canonicalize().unwrap(), stage);
        assert_eq!(env::current_dir().unwrap().canonicalize().unwrap(), stage);
        assert_eq!(env::temp_dir().canonicalize().unwrap(), stage);
        assert_eq!(env::var_os("ME_COPILOT_SDK_DIR").as_deref(), Some(stage.as_os_str()));
        assert!(env::var_os("ME_COPILOT_NODE").is_none());
        let bridge = stage.join("bridge.mjs");
        assert!(fs::symlink_metadata(&bridge).unwrap().file_type().is_file());
        assert_eq!(fs::read(bridge).unwrap(), BRIDGE.as_bytes());
        run_panel(&stage);
        return;
    }

    fs::create_dir_all(&parent).unwrap();
    let stage = me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap();
    fs::write(stage.path().join("bridge.mjs"), BRIDGE).unwrap();
    let module = module_path!().split_once("::").unwrap().1;
    let name = format!("{module}::copilot_editor_offline_round_trip");
    let mut child = Command::new(env::current_exe().unwrap());
    child.args(["--exact", &name, "--ignored", "--nocapture"]).env_clear().current_dir(stage.path());
    for key in ["PATH", "SystemRoot", "WINDIR"] {
        if let Some(value) = env::var_os(key) { child.env(key, value); }
    }
    for key in [CHILD, "ME_COPILOT_SDK_DIR", "TEMP", "TMP", "TMPDIR", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
        child.env(key, stage.path());
    }
    let output = child.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success() && stdout.contains("1 passed;"), "{stdout}\n{}", String::from_utf8_lossy(&output.stderr));
}

fn panel(state: &EditorState) -> me_ui::UiTree {
    let mut tree = me_ui::UiTree::new();
    let root = crate::agent_panel::build_docked_chat_panel(&mut tree, state, 360.0, 520.0);
    tree.set_root(root);
    tree.compute_layout(360.0, 520.0);
    tree
}

fn click(state: &mut EditorState, app: &mut me_app::App, id: &str) {
    let tree = panel(state);
    let rect = crate::controls_ctx::find_named_rect(&tree, id).expect(id);
    let hit = crate::controls_ctx::hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    assert_eq!(hit, id);
    crate::control_actions::route_dynamic_click(id, false, state, app, None);
}

fn wait_panel(state: &mut EditorState, app: &mut me_app::App, ready: impl Fn(&EditorState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !ready(state) {
        assert!(state.agent_busy() && Instant::now() < deadline, "Offline Copilot request did not reach the expected state: {}", state.agent.ui.status);
        state.step_agent_if_running(app, None);
        thread::sleep(Duration::from_millis(10));
    }
}

fn assert_panel_text(state: &EditorState, expected: &str) {
    assert!(panel(state).iter().any(|(_, node)| {
        node.name.starts_with("AgentHistoryLine_") && matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text == expected)
    }), "Missing panel text: {expected}");
}

fn run_panel(stage: &Path) {
    let assets = stage.join("assets");
    fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_project(stage.to_owned(), assets);
    let mut app = me_app::App::new();
    turn(&mut state, TurnRole::User, "Earlier private local turn");
    insert_prompt(&mut state, PROMPT);

    click(&mut state, &mut app, "AgentModelBtn");
    click(&mut state, &mut app, "AgentUseCopilot");
    wait_panel(&mut state, &mut app, |state| !state.agent_busy());
    let models = copilot_models(&state);
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["first", "second"], "{}", state.agent.ui.status);
    assert_eq!(state.agent.draft, PROMPT);
    assert_eq!(state.agent.orchestrator.sessions.active().turns.len(), 1);
    let trace = stage.join("requests.ndjson");
    assert_eq!(fs::read_to_string(&trace).unwrap(), "{\"op\":\"models\"}\n");

    click(&mut state, &mut app, "AgentModelBtn");
    click(&mut state, &mut app, "AgentSelectModel_1");
    assert_eq!(copilot_label(&state), "Offline Second");
    click(&mut state, &mut app, "AgentSendBtn");
    assert!(state.agent.draft.is_empty());
    wait_panel(&mut state, &mut app, |state| state.agent.ui.code.request.as_ref().is_some_and(|request| request.partial() == FIRST));
    assert_panel_text(&state, FIRST);
    fs::write(stage.join("release-reply"), []).unwrap();
    wait_panel(&mut state, &mut app, |state| !state.agent_busy());

    assert_panel_text(&state, REPLY);
    let turns = &state.agent.orchestrator.sessions.active().turns;
    assert_eq!(turns.iter().map(|t| (t.role, t.content.as_str())).collect::<Vec<_>>(), [
        (TurnRole::User, "Earlier private local turn"), (TurnRole::User, PROMPT), (TurnRole::Assistant, REPLY),
    ]);
    assert_eq!(fs::read_to_string(trace).unwrap().lines().count(), 2);
}
