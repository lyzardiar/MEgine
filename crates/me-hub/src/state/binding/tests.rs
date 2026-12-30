use super::*;
use crate::{catalog::{Entry, Store}, input, install::Install, shell::{self, Layout}, state::Snapshot};
use me_project::{ENGINE_FILE, EngineManifest, PROJECT_FILE, ProjectManifest, SCHEMA_VERSION, atomic_ron, unique_id};
use std::{fs, time::{Duration, Instant}};
use winit::keyboard::{Key, ModifiersState, NamedKey};

const SIZE: [u32; 2] = [1120, 920];

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_b17_binding").join(unique_id().unwrap());
        fs::create_dir_all(&root).unwrap();
        Self(root.canonicalize().unwrap())
    }

    fn state(&self) -> State {
        let store = Store::new(self.0.join("state"));
        let mut state = State::new(store.clone(), true);
        let deadline = Instant::now() + Duration::from_secs(5);
        while state.projects_loading {
            state.poll();
            assert!(Instant::now() < deadline, "initial Hub state did not load");
            thread::sleep(Duration::from_millis(2));
        }
        let root = self.0.join("Example");
        fs::create_dir(&root).unwrap();
        let manifest = ProjectManifest {
            schema_version: SCHEMA_VERSION, name: "Example".into(), engine_version: "1.0.0".into(), engine_build: Some("a".into()),
            template: None, startup_scene: "Main.mscene.ron".into(), script_entry: String::new(), scenes: None,
        };
        atomic_ron(&root.join(PROJECT_FILE), &manifest, false).unwrap();
        fs::write(root.join(&manifest.startup_scene), "fixture").unwrap();
        let project = Project::open(&root).unwrap();
        let entry = Entry::from_project(&project);
        let installs = [("1.0.0", "a"), ("2.0.0", "b"), ("3.0.0", "c")].into_iter().map(|(version, build)| self.engine(version, build)).collect::<Vec<_>>();
        store.update(|catalog| {
            catalog.register(&project);
            catalog.engines = installs.iter().map(|item| item.root.clone()).collect();
            Ok(())
        }).unwrap();
        state.snapshot = Snapshot { catalog: store.load().unwrap(), recent: vec![ProjectRow::read(entry)], installs, ..Snapshot::default() };
        state.selected = Some(project.root);
        state
    }

    fn engine(&self, version: &str, build: &str) -> Verified {
        let root = self.0.join(build);
        fs::create_dir(&root).unwrap();
        let editor: PathBuf = format!("editor{}", std::env::consts::EXE_SUFFIX).into();
        let cli: PathBuf = format!("cli{}", std::env::consts::EXE_SUFFIX).into();
        let manifest = EngineManifest { schema_version: SCHEMA_VERSION, engine_version: version.into(), build_id: build.into(),
            host_os: std::env::consts::OS.into(), host_arch: std::env::consts::ARCH.into(), editor, cli, player: None };
        let roles = vec![Ok(root.join(&manifest.editor)), Ok(root.join(&manifest.cli))];
        for path in &roles { fs::write(path.as_ref().unwrap(), "metadata-only fixture").unwrap(); }
        atomic_ron(&root.join(ENGINE_FILE), &manifest, false).unwrap();
        let install = Install::load(&root);
        Verified { root, install, roles }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn open_menu(state: &mut State) -> Layout {
    let layout = shell::build(state, SIZE, 1.0, None);
    assert!(layout.actionable("HubSwitchEngineBtn"));
    input::activate_in_layout(state, &layout, "HubSwitchEngineBtn");
    shell::build(state, SIZE, 1.0, None)
}

#[test]
fn binding_keeps_painted_target_and_rejects_previous_confirmation_layout() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let first = open_menu(&mut state);
    state.snapshot.installs.swap(1, 2);
    input::activate_in_layout(&mut state, &first, "HubSwitchEngineChoice_0");
    assert_eq!(state.binding_confirmation().unwrap().to.build, "b");
    assert_eq!(state.focus, "HubBindingCancel");
    assert!(!state.binding_busy());
    let previous_confirmation = shell::build(&state, SIZE, 1.0, None);
    assert!(previous_confirmation.actionable("HubBindingCancel") && previous_confirmation.actionable("HubBindingConfirm"));
    input::key(&mut state, &previous_confirmation, &Key::Named(NamedKey::Tab), ModifiersState::empty(), None);
    assert_eq!(state.focus, "HubBindingConfirm");
    input::key(&mut state, &previous_confirmation, &Key::Named(NamedKey::Tab), ModifiersState::SHIFT, None);
    assert_eq!(state.focus, "HubBindingCancel");
    input::key(&mut state, &previous_confirmation, &Key::Named(NamedKey::Space), ModifiersState::empty(), None);
    assert!(state.binding_confirmation().is_none());
    assert_eq!(state.focus, "HubSwitchEngineBtn");

    let current = open_menu(&mut state);
    input::activate_in_layout(&mut state, &current, "HubSwitchEngineChoice_1");
    assert_eq!(state.binding_confirmation().unwrap().to.build, "b");
    input::activate_in_layout(&mut state, &previous_confirmation, "HubBindingConfirm");
    assert!(state.binding_confirmation().is_some() && !state.binding_busy());
    input::key(&mut state, &previous_confirmation, &Key::Named(NamedKey::Escape), ModifiersState::empty(), None);
    assert!(state.binding_confirmation().is_none());
}

#[test]
fn binding_rejects_a_manifest_edited_after_paint() {
    let fixture = Fixture::new();
    let mut state = fixture.state();
    let menu = open_menu(&mut state);
    let root = state.selected.clone().unwrap();
    let path = root.join(PROJECT_FILE);
    let mut source = fs::read(&path).unwrap();
    source.extend_from_slice(b"\n// External edit\n");
    fs::write(&path, &source).unwrap();
    input::activate_in_layout(&mut state, &menu, "HubSwitchEngineChoice_0");
    assert!(state.binding_confirmation().is_none() && !state.binding_busy());
    assert_eq!(state.binding_error(&root).unwrap().code, "EngineBindingChanged");
    assert_eq!(fs::read(path).unwrap(), source);
}
