//! Fixed-candidate Hub polish acceptance. Native desktop coverage is tracked separately.

use super::{FixtureExecutable, LaunchBaseline, Review, check, cli_exits, entry, fixture_executable, io, new_attempt, node, opened_at, read_receipt, ready, verify_error, verify_legacy, wait};
use crate::{catalog::{Catalog, Store}, input, install::{Install, scaffold}, launch_runner::Request, projects_view, shell::{self, Layout}, state::{Modal, Page, Prompt, State}};
use me_project::{ENGINE_FILE, EngineInfo, LaunchStatus, PROJECT_FILE, Project, ProjectError, ProjectTemplate, Result, Role, atomic_ron, same_directory};
use me_ui::{UiRect, WidgetKind};
use std::{collections::HashSet, fs, path::{Path, PathBuf}, thread, time::{Duration, Instant}};
use winit::keyboard::{ModifiersState, NamedKey};

const PROJECT_NAME: &str = "已迁移 星海 2D 工程";
const DESKTOP: &str = "HP-07 PENDING: IFileOpenDialog, borderless move/resize to 640x480, cross-monitor DPI, system Chinese IME, windowed Editor/Player Ready";

pub(super) fn verify(review: &mut Review<'_>, install: &Install, legacy: Store) -> Result<()> {
    let info = EngineInfo::current(Role::Cli);
    let mut report = format!("Hub {} [{}]\nEngine {} [{}]\nCandidate: {}\n", info.engine_version, info.build_id, install.manifest.engine_version, install.manifest.build_id,
        std::env::var("ME_HUB_VERIFY_CANDIDATE").unwrap_or_else(|_| "use the integration build receipt for commit and SHA-256 identities".into()));
    let mut failed = 0;
    let mut run = |review: &mut Review<'_>, id: &str, test: &mut dyn FnMut(&mut Review<'_>) -> Result<()>| {
        review.size = [1120, 900];
        review.dpi = 1.0;
        let status = match test(review) {
            Ok(()) => format!("{id} PASS"),
            Err(error) => { failed += 1; format!("{id} FAIL: {error}") }
        };
        println!("{status}");
        report.push_str(&format!("{status}\n"));
    };
    run(review, "HP-01", &mut |r| narrow(r, &mut Fixture::new(r.root, "hp01", install)?));
    run(review, "HP-02", &mut |r| paths(r, &Fixture::new(r.root, "hp02", install)?));
    run(review, "HP-03", &mut |r| keyboard(r, &Fixture::new(r.root, "hp03", install)?));
    run(review, "HP-04", &mut |r| retry(r, &mut Fixture::new(r.root, "hp04", install)?));
    run(review, "HP-05", &mut |r| dpi_menu(r, &mut Fixture::new(r.root, "hp05", install)?));
    run(review, "HP-06 H1-H10", &mut |r| {
        r.size = [1120, 720];
        verify_legacy(r, legacy.clone())
    });
    run(review, "HP-06 CLI 0/3/4/5", &mut |r| {
        let mut fixture = Fixture::new(r.root, "hp06", install)?;
        let cli_only = fixture.cli_only(false)?;
        cli_exits(&fixture.store, &fixture.project.root, &fixture.install.root, &cli_only, &fixture.dir.join("Missing Project"))
    });
    println!("{DESKTOP}");
    report.push_str(DESKTOP);
    report.push('\n');
    report.push_str(&format!("Captures: {}\n", review.shots));
    let path = review.root.join("hp-results.txt");
    fs::write(&path, report).map_err(|err| ProjectError::at("UiVerificationFailed", &path, err))?;
    check(failed == 0, &format!("{failed} Hub verification groups failed; see {}", path.display()))
}

struct Fixture {
    dir: PathBuf,
    store: Store,
    project: Project,
    install: Install,
    executables: Vec<FixtureExecutable>,
}

impl Fixture {
    fn new(root: &Path, name: &str, install: &Install) -> Result<Self> {
        let dir = root.join(name);
        let parent = dir.join("工程 工作区").join("超长层级一 中文空格项目目录用于验证路径显示完整性").join("超长层级二 中文空格项目目录用于验证路径显示完整性");
        io(&parent, fs::create_dir_all(&parent))?;
        let store = Store::new(dir.join("state"));
        store.update(|catalog| { catalog.engines = vec![install.root.clone()]; Ok(()) })?;
        let target = parent.join(PROJECT_NAME);
        let project = scaffold(&store, &target, PROJECT_NAME, ProjectTemplate::Basic3D, &install.root)?;
        Ok(Self { dir, store, project, install: install.clone(), executables: Vec::new() })
    }

    fn state(&self) -> Result<State> {
        let mut state = State::new(self.store.clone(), true);
        wait(&mut state, |s| s.snapshot.recent.iter().any(|row| row.entry.root == self.project.root), "fixture snapshot")?;
        state.select(self.project.root.clone());
        Ok(state)
    }

    fn scene(&self) -> PathBuf { self.project.root.join(&self.project.manifest.startup_scene) }

    fn editor_alias(&mut self) -> Result<PathBuf> {
        let alias = self.dir.join(format!("Editor Install {}", self.executables.len() + 2));
        io(&alias, fs::create_dir(&alias))?;
        let mut manifest = self.install.manifest.clone();
        let executable = self.install.verify(Role::Editor)?;
        manifest.editor = PathBuf::from(executable.file_name().ok_or_else(|| verify_error("missing Editor executable name"))?);
        self.executables.push(fixture_executable(&executable, &alias.join(&manifest.editor))?);
        manifest.player = None;
        atomic_ron(&alias.join(ENGINE_FILE), &manifest, false)?;
        self.store.update(|catalog| { catalog.engines.push(alias.clone()); Ok(()) })?;
        Ok(alias)
    }

    fn cli_only(&mut self, registered: bool) -> Result<PathBuf> {
        let dir = self.dir.join("CLI Only");
        io(&dir, fs::create_dir(&dir))?;
        let mut manifest = self.install.manifest.clone();
        let executable = self.install.verify(Role::Cli)?;
        manifest.cli = PathBuf::from(executable.file_name().ok_or_else(|| verify_error("missing CLI executable name"))?);
        self.executables.push(fixture_executable(&executable, &dir.join(&manifest.cli))?);
        manifest.player = None;
        atomic_ron(&dir.join(ENGINE_FILE), &manifest, false)?;
        if registered { self.store.update(|catalog| { catalog.engines.insert(0, dir.clone()); Ok(()) })?; }
        io(&dir, dir.canonicalize())
    }
}

fn center(rect: UiRect) -> (f32, f32) { (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0) }

fn enclosed(inner: UiRect, outer: UiRect, inset_bottom: f32) -> bool {
    inner.width > 0.0 && inner.height > 0.0 && inner.x >= outer.x && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width + 0.01 && inner.y + inner.height <= outer.y + outer.height - inset_bottom + 0.01
}

fn wheel(layout: &Layout, state: &mut State, point: (f32, f32), down: bool) {
    input::scroll(state, layout, layout.detail_contains(point.0, point.1), down);
}

fn details_hit(layout: &Layout, id: &str, inset_bottom: f32) -> Result<()> {
    let rect = node(layout, id)?.computed_rect;
    let scroll = node(layout, "HubProjectDetailsScroll")?.computed_rect;
    let (x, y) = center(rect);
    check(enclosed(rect, scroll, inset_bottom) && layout.hit(x, y).as_deref() == Some(id), &format!("{id} is clipped or cannot be clicked in the details viewport"))
}

fn bad_scene(review: &Review<'_>, fixture: &Fixture, state: &mut State) -> Result<()> {
    let scene = fixture.scene();
    io(&scene, fs::write(&scene, "invalid scene"))?;
    review.click(state, "HubOpenEditorBtn")?;
    diagnostic(state, &fixture.project.root, super::CORRUPT_SCENE)
}

fn diagnostic(state: &mut State, root: &Path, code: &str) -> Result<()> {
    wait(state, |s| !s.active.contains(root), code)?;
    check(state.diagnostics.get(root).is_some_and(|f| f.error.code == code), &format!("expected {code}, got {:?}", state.diagnostics.get(root)))
}

fn narrow(review: &mut Review<'_>, fixture: &mut Fixture) -> Result<()> {
    let mut state = fixture.state()?;
    bad_scene(review, fixture, &mut state)?;
    fixture.editor_alias()?;
    state.refresh();
    wait(&mut state, |s| s.snapshot.engines(Role::Editor).len() == 2, "two matching Editor builds")?;
    review.click(&mut state, "HubProjEnginePickBtn")?;
    let controls = ["HubProjEnginePickBtn", "HubProjectEngine_0", "HubProjectEngine_1", "HubSceneOverridePickBtn", "HubRevealBtn", "HubRemoveRecordBtn"];
    for (size, tag) in [([680, 560], "680x560"), ([640, 480], "640x480")] {
        review.size = size;
        state.detail_offset = 0;
        let layout = review.layout(&state);
        let scroll = node(&layout, "HubProjectDetailsScroll")?.computed_rect;
        let details = node(&layout, "HubProjectDetails")?.computed_rect;
        let panel = node(&layout, "LaunchDiagnosticsCard")?.computed_rect;
        let thumb = node(&layout, "HubProjectDetailsScroll::thumb")?;
        let track = node(&layout, "HubProjectDetailsScroll::bar")?;
        check(enclosed(panel, scroll, 0.0) && thumb.computed_rect.width == 3.0 && track.computed_rect.width == 3.0
            && thumb.style.corner_radius == 0.0 && track.style.corner_radius == 0.0
            && (details.height - (size[1] as f32 * 0.42).clamp(210.0, 240.0)).abs() <= 1.0, &format!("{tag} top drawer geometry"))?;
        details_hit(&layout, "HubRetryLaunch", 0.0)?;
        let retry = center(node(&layout, "HubRetryLaunch")?.computed_rect);
        review.capture(&state, &format!("hp01-{tag}-top"))?;
        let mut reached = HashSet::new();
        let max_offset = layout.detail_scroll.as_ref().ok_or_else(|| verify_error("missing details scroll model"))?.max_offset;
        for step in 0..=max_offset {
            let layout = review.layout(&state);
            for id in controls { if details_hit(&layout, id, 0.0).is_ok() { reached.insert(id); } }
            wheel(&layout, &mut state, center(scroll), true);
            check(state.detail_offset == (step + 1).min(max_offset) && state.offset == 0, &format!("{tag} wheel step {step} reached detail offset {}", state.detail_offset))?;
        }
        let layout = review.layout(&state);
        check(max_offset > 4 && reached.len() == controls.len(), &format!("{tag} scroll ended at {}; reachable controls {reached:?}", state.detail_offset))?;
        check(layout.hit(retry.0, retry.1).as_deref() != Some("HubRetryLaunch"), "offscreen diagnostic intercepted a click")?;
        check(enclosed(node(&layout, "HubDetailActions")?.computed_rect, scroll, 4.0), &format!("{tag} bottom action row overlaps the scroll gutter"))?;
        for id in ["HubRevealBtn", "HubRemoveRecordBtn"] { details_hit(&layout, id, 0.0)?; }
        review.capture(&state, &format!("hp01-{tag}-bottom"))?;
        state.detail_offset = 0;
        state.set_focus("HubRetryLaunch");
        for _ in 0..(review.layout(&state).focus.len() + controls.len()) {
            review.key(&mut state, NamedKey::Tab, ModifiersState::empty());
            if state.focus == "HubRemoveRecordBtn" { break; }
        }
        check(state.focus == "HubRemoveRecordBtn" && state.detail_offset > 0, &format!("{tag} Tab did not auto-scroll to Remove Record"))?;
        details_hit(&review.layout(&state), "HubRemoveRecordBtn", 0.0)?;
    }
    Ok(())
}

fn text<'a>(layout: &'a Layout, id: &str) -> Result<&'a str> {
    match &node(layout, id)?.kind {
        WidgetKind::Label { text, .. } => Ok(text),
        WidgetKind::Button { label, .. } => Ok(label),
        _ => Err(verify_error(format!("{id} is not a text label"))),
    }
}

fn clean(layout: &Layout) -> Result<()> {
    for (_, item) in layout.tree.iter() {
        let bad = match &item.kind {
            WidgetKind::Label { text, .. } => text.contains(r"\\?\"),
            WidgetKind::TextInput { value, placeholder, ime_preedit, .. } => [value, placeholder, ime_preedit].iter().any(|text| text.contains(r"\\?\")),
            _ => false,
        };
        check(!bad, &format!("{} leaks a Windows extended path", item.name))?;
    }
    Ok(())
}

fn wrapped(layout: &Layout, id: &str, tail: &str) -> Result<()> {
    clean(layout)?;
    let mut lines = vec![node(layout, id)?];
    let prefix = format!("{id}::line_");
    lines.extend(layout.tree.iter().filter_map(|(_, item)| item.name.starts_with(&prefix).then_some(item)));
    lines.sort_by(|a, b| a.computed_rect.y.total_cmp(&b.computed_rect.y));
    let mut joined = String::new();
    for item in &lines {
        let parent = item.parent.and_then(|id| layout.tree.get(id)).ok_or_else(|| verify_error(format!("{} has no parent", item.name)))?;
        check(enclosed(item.computed_rect, parent.computed_rect, 0.0), &format!("{} exceeds its parent", item.name))?;
        joined.push_str(text(layout, &item.name)?);
    }
    let compact = |value: &str| value.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    check(compact(&joined).contains(&compact(tail)), &format!("{id} lost diagnostic tail {tail:?}: {joined:?}"))
}

fn paths(review: &mut Review<'_>, fixture: &Fixture) -> Result<()> {
    let corrupt = Store::new(fixture.project.root.join("损坏 状态 目录"));
    io(&corrupt.dir, fs::create_dir(&corrupt.dir))?;
    let source = "(\n    schema_version: invalid\n)";
    io(&corrupt.path(), fs::write(corrupt.path(), source))?;
    let error = ron::from_str::<Catalog>(source).expect_err("malformed state fixture");
    let broken = State::new(corrupt, true);
    check(broken.state_error.as_ref().is_some_and(|e| e.code == "StateCorrupt"), "corrupt state fixture did not fail to parse")?;
    wrapped(&review.layout(&broken), "HubStateCorruptBanner::message", &error.span.to_string())?;
    review.capture(&broken, "hp02-corrupt-wrapped")?;

    let mut state = fixture.state()?;
    review.size = [680, 560];
    let layout = review.layout(&state);
    clean(&layout)?;
    for id in ["ProjRow_0::path", "HubDetails::0"] {
        let path = text(&layout, id)?;
        check(path.contains(PROJECT_NAME) && path.contains("..."), &format!("{id} did not elide the middle of the long project path: {path:?}"))?;
    }
    let parent = fixture.project.root.parent().ok_or_else(|| verify_error("missing fixture parent"))?;
    let conflict = "新增 冲突 文件夹";
    io(parent, fs::create_dir(parent.join(conflict)))?;
    review.new_project(&mut state, parent, conflict, false)?;
    wrapped(&review.layout(&state), "NewProjTargetPreview", conflict)?;
    review.capture(&state, "hp02-modal-conflict-wrapped")?;
    review.key(&mut state, NamedKey::Escape, ModifiersState::empty());

    review.click(&mut state, "HubAddBtn")?;
    review.click(&mut state, "HubAddFolder")?;
    let picked_scene = fixture.scene();
    review.fill(&mut state, "HubPathInput", &picked_scene.display().to_string())?;
    review.click(&mut state, "ConfirmPath")?;
    check(state.modal_error.as_ref().is_some_and(|e| e.code == "SelectProjectRoot"), "scene import did not suggest the project root")?;
    wrapped(&review.layout(&state), "HubPathModal::error", "select the folder containing meproject.ron")?;
    wrapped(&review.layout(&state), "HubPathModal::error", PROJECT_NAME)?;
    review.clickable(&state, "HubImportDetected")?;
    review.key(&mut state, NamedKey::Escape, ModifiersState::empty());

    bad_scene(review, fixture, &mut state)?;
    let failure = &state.diagnostics[&fixture.project.root];
    let receipt = read_receipt(&failure.attempt_dir.as_ref().ok_or_else(|| verify_error("missing scene failure attempt directory"))?.join("result.ron"))?;
    check(receipt.status == LaunchStatus::Failed && receipt.error_code.as_deref() == Some(super::CORRUPT_SCENE), "unexpected corrupt scene receipt")?;
    let message = receipt.message.ok_or_else(|| verify_error("missing child scene diagnostic"))?;
    let scene = fixture.scene();
    let absolute = io(&scene, scene.canonicalize())?;
    let tail = message.trim_start_matches(&format!("{}: ", absolute.display()));
    wrapped(&review.layout(&state), "LaunchDiagnosticsCard::message", tail.split_once(" failed: ").map_or(tail, |(_, cause)| cause))
}

fn keyboard(review: &Review<'_>, fixture: &Fixture) -> Result<()> {
    let mut state = fixture.state()?;
    let ring = review.layout(&state).focus;
    check(ring.first().is_some_and(|id| id == "Nav_Projects") && ring.ends_with(&["HubMinimize".into(), "HubMaximize".into(), "HubClose".into()])
        && ring.windows(3).any(|pair| pair == ["HubSearchInput", "HubPinnedOnly", "HubAddBtn"])
        && ring.windows(2).any(|pair| pair == ["HubNewProjectBtn", "ProjRow_0"]), &format!("unexpected focus order: {ring:?}"))?;
    state.set_focus("Nav_Projects");
    for (shift, direction) in [(ModifiersState::empty(), 1), (ModifiersState::SHIFT, ring.len() - 1)] {
        for index in 1..=ring.len() {
            review.key(&mut state, NamedKey::Tab, shift);
            check(state.focus == ring[index * direction % ring.len()], &format!("Tab {shift:?} step {index} reached {}", state.focus))?;
        }
    }

    let root = &fixture.project.root;
    let renamed = fixture.dir.join("Keyboard 暂移");
    io(root, fs::rename(root, &renamed))?;
    row_status(review, &mut state, "ProjectMissing")?;
    review.key(&mut state, NamedKey::Enter, ModifiersState::empty());
    check(prompt(&state, Prompt::Relocate), "Missing row Enter did not open Relocate")?;
    review.key(&mut state, NamedKey::Escape, ModifiersState::empty());
    io(root, fs::rename(&renamed, root))?;

    let manifest = root.join(PROJECT_FILE);
    let original = io(&manifest, fs::read(&manifest))?;
    let mut mismatch = fixture.project.manifest.clone();
    mismatch.engine_version = "999.0.0".into();
    atomic_ron(&manifest, &mismatch, true)?;
    row_status(review, &mut state, "VersionMismatch")?;
    review.key(&mut state, NamedKey::Enter, ModifiersState::empty());
    check(state.page == Page::Installs && state.focus == "HubAddEngineBtn", "VersionMismatch row Enter did not focus Locate Engine")?;
    review.click(&mut state, "Nav_Projects")?;
    io(&manifest, fs::write(&manifest, original))?;

    let scene = fixture.scene();
    let original = io(&scene, fs::read(&scene))?;
    io(&scene, fs::remove_file(&scene))?;
    let listed = fixture.project.manifest.scenes.is_some();
    row_status(review, &mut state, if listed { "SceneFileMissing" } else { "StartupSceneMissing" })?;
    review.key(&mut state, NamedKey::Enter, ModifiersState::empty());
    if listed {
        diagnostic(&mut state, root, "SceneFileMissing")?;
        review.click(&mut state, "HubSceneOverridePickBtn")?;
    }
    check(prompt(&state, Prompt::Scene), "missing startup scene did not expose scene recovery")?;
    review.key(&mut state, NamedKey::Escape, ModifiersState::empty());
    io(&scene, fs::write(&scene, original))?;

    for (mods, role) in [(ModifiersState::empty(), Role::Editor), (ModifiersState::SHIFT, Role::Player)] {
        row_status(review, &mut state, "Available")?;
        let baseline = LaunchBaseline::read(&fixture.store, root)?;
        review.key(&mut state, NamedKey::Enter, mods);
        check(state.active.contains(root) && opened_at(&fixture.store, root)? == baseline.opened, "row launch updated recents before Ready")?;
        check(review.layout(&state).focus.iter().all(|id| id != "ProjQuick_0"), "Opening row quick action remained enabled")?;
        review.key(&mut state, NamedKey::Enter, if mods.is_empty() { ModifiersState::SHIFT } else { ModifiersState::empty() });
        ready(&mut state, &fixture.install, root, Path::new(&fixture.project.manifest.startup_scene), role, &baseline)?;
    }
    Ok(())
}

fn row_status(review: &Review<'_>, state: &mut State, expected: &str) -> Result<()> {
    state.refresh();
    wait(state, |s| s.visible_rows().next().is_some_and(|(_, row)| projects_view::status(s, row).0 == expected), expected)?;
    review.clickable(state, "ProjRow_0")?;
    state.set_focus("ProjRow_0");
    Ok(())
}

fn prompt(state: &State, expected: Prompt) -> bool { matches!(state.modal, Some(Modal::Path { kind, .. }) if kind == expected) }

fn retry(review: &mut Review<'_>, fixture: &mut Fixture) -> Result<()> {
    let cli = fixture.cli_only(true)?;
    let mut state = fixture.state()?;
    let name = "改绑 启动工程";
    review.new_project(&mut state, &fixture.dir, name, true)?;
    let index = state.snapshot.engines(Role::Cli).iter().position(|install| install.root == cli).ok_or_else(|| verify_error("CLI-only choice missing"))?;
    review.click(&mut state, "NewProjEnginePickBtn")?;
    review.click(&mut state, &format!("NewProjEngineChoice_{index}"))?;
    review.create_project(&mut state, "NewProjCreateOpenBtn")?;
    wait(&mut state, |s| s.modal.is_none() && s.selected_row().is_some_and(|r| r.entry.name == name) && s.active.is_empty(), "CLI-only Create & Open")?;
    let project = Project::open(&fixture.dir.join(name))?;
    let root = &project.root;
    diagnostic(&mut state, root, "EngineUnavailable")?;
    let manifest = root.join(PROJECT_FILE);
    let bytes = io(&manifest, fs::read(&manifest))?;
    check(opened_at(&state.store, root)?.is_none(), "CLI-only Create & Open updated recents")?;

    review.click(&mut state, "HubProjEnginePickBtn")?;
    let index = state.snapshot.project_engines(&project).iter().position(|install| install.root == fixture.install.root).ok_or_else(|| verify_error("complete engine choice missing"))?;
    review.click(&mut state, &format!("HubProjectEngine_{index}"))?;
    check(entry(&state.store, root)?.engine.as_deref().is_some_and(|engine| same_directory(engine, &fixture.install.root)), "engine binding was not saved")?;
    check(text(&review.layout(&state), "LaunchDiagnosticsCard::code")?.contains("EngineUpdated · Ready to Retry") && opened_at(&state.store, root)?.is_none(),
        "engine rebind did not enter Ready to Retry with unchanged recents")?;
    review.capture(&state, "hp04-rebind-ready-to-retry")?;
    let baseline = LaunchBaseline::read(&state.store, root)?;
    review.click(&mut state, "HubRetryLaunch")?;
    check(opened_at(&state.store, root)?.is_none(), "engine retry updated recents before Ready")?;
    let default_scene = Path::new(&project.manifest.startup_scene);
    ready(&mut state, &fixture.install, root, default_scene, Role::Editor, &baseline)?;
    check(node(&review.layout(&state), "LaunchDiagnosticsCard").is_err(), "successful retry left its diagnostic card")?;
    review.capture(&state, "hp04-retry-succeeded")?;

    let previous = opened_at(&state.store, root)?;
    let default_path = root.join(default_scene);
    let override_path = default_path.with_file_name("备用 中文场景.mscene.ron");
    io(&override_path, fs::copy(&default_path, &override_path))?;
    let relative = override_path.strip_prefix(root).map_err(|err| verify_error(err.to_string()))?;
    io(&default_path, fs::write(&default_path, "invalid scene"))?;
    review.click(&mut state, "HubOpenEditorBtn")?;
    diagnostic(&mut state, root, super::CORRUPT_SCENE)?;
    check(opened_at(&state.store, root)? == previous, "failed default scene advanced recents")?;
    review.click(&mut state, "HubSceneOverridePickBtn")?;
    review.fill(&mut state, "HubPathInput", &override_path.display().to_string())?;
    review.click(&mut state, "ConfirmPath")?;
    check(state.override_path() == Some(relative) && opened_at(&state.store, root)? == previous, "scene override did not preserve recents")?;
    let baseline = LaunchBaseline::read(&state.store, root)?;
    review.click(&mut state, "HubRetryLaunch")?;
    check(state.override_path().is_none() && opened_at(&state.store, root)? == previous, "retry failed to consume the one-shot override or updated recents early")?;
    ready(&mut state, &fixture.install, root, relative, Role::Editor, &baseline)?;
    io(&default_path, fs::copy(&override_path, &default_path))?;
    let previous = opened_at(&state.store, root)?;
    state.start(Request { root: root.clone(), role: Role::Editor, engine: Some(cli), scene: None, headless: true });
    diagnostic(&mut state, root, "EngineUnavailable")?;
    review.click(&mut state, "Nav_Installs")?;
    review.click(&mut state, "HubReverifyEnginesBtn")?;
    wait(&mut state, |s| s.retry_hint(root).is_some_and(|hint| hint.contains("Matching engine verified")), "verified matching engine retry hint")?;
    review.click(&mut state, "Nav_Projects")?;
    let baseline = LaunchBaseline::read(&state.store, root)?;
    review.click(&mut state, "HubRetryLaunch")?;
    check(opened_at(&state.store, root)? == previous, "re-verified engine retry updated recents before Ready")?;
    ready(&mut state, &fixture.install, root, default_scene, Role::Editor, &baseline)?;
    mismatch_receipt(review, &mut state, root)?;
    check(io(&manifest, fs::read(&manifest))? == bytes, "Hub rewrote meproject.ron")
}

fn mismatch_receipt(review: &Review<'_>, state: &mut State, root: &Path) -> Result<()> {
    let baseline = LaunchBaseline::read(&state.store, root)?;
    review.click(state, "HubOpenEditorBtn")?;
    let deadline = Instant::now() + Duration::from_secs(35);
    // Let the real child produce Ready first. State has not polled this attempt yet.
    let path = loop {
        if let Ok(dir) = new_attempt(&state.store, &baseline.dirs) {
            let path = dir.join("result.ron");
            if path.is_file() { break path; }
        }
        check(Instant::now() < deadline, "mismatch fixture child did not publish a receipt")?;
        thread::sleep(Duration::from_millis(15));
    };
    let mut report = read_receipt(&path)?;
    check(report.status == LaunchStatus::Ready && opened_at(&state.store, root)? == baseline.opened, "mismatch fixture expected a fresh, unconsumed Ready")?;
    report.scene = PathBuf::from("assets/scenes/wrong.mscene.ron");
    atomic_ron(&path, &report, true)?;
    diagnostic(state, root, "InvalidLaunchReceipt")?;
    check(opened_at(&state.store, root)? == baseline.opened, "mismatched Ready advanced recents")
}

fn unique(layout: &Layout, expected: &[&str]) -> Result<()> {
    let mut names = HashSet::new();
    for (_, item) in layout.tree.iter() { check(names.insert(item.name.as_str()), &format!("duplicate UiTree ID {}", item.name))?; }
    for id in expected { check(names.contains(id), &format!("missing UiTree ID {id}"))?; }
    Ok(())
}

fn dpi_menu(review: &mut Review<'_>, fixture: &mut Fixture) -> Result<()> {
    let scans = [fixture.dir.join("Scan 一"), fixture.dir.join("Scan 二")];
    for dir in &scans { io(dir, fs::create_dir(dir))?; }
    fixture.store.update(|catalog| {
        catalog.scan_dirs.extend(scans);
        let index = catalog.lookup(&fixture.project.root).ok_or_else(|| verify_error("DPI project was not registered"))?;
        catalog.entries[index].engine = Some(fixture.install.root.clone());
        Ok(())
    })?;
    let mut state = fixture.state()?;
    bad_scene(review, fixture, &mut state)?;
    let alias = fixture.editor_alias()?;
    state.refresh();
    wait(&mut state, |s| s.snapshot.engines(Role::Editor).len() == 2, "150% DPI installs snapshot")?;
    review.size = [1260, 900];
    review.dpi = 1.5;
    let layout = review.layout(&state);
    check(node(&layout, "HubNavigation")?.computed_rect.width == 84.0, "150% navigation physical width is not 84 px")?;
    let path = fixture.project.root.display().to_string();
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    let row_hint = format!("{PROJECT_NAME} · Available · {path}");
    for (id, expected) in [("Nav_Projects", "Navigation · Projects (1 recent, 0 discovered)"), ("Nav_Installs", "Navigation · Engine Installs (2 registered)"),
        ("Nav_ScanDirs", "Navigation · Scan Folders (2 configured)"), ("HubRefreshBtn", "Action · Refresh Projects, Installs & Scan Folders (F5)"), ("ProjRow_0", &row_hint)] {
        let (x, y) = center(node(&layout, id)?.computed_rect);
        let hover = layout.hit(x, y);
        check(hover.as_deref() == Some(id), &format!("150% DPI hover missed {id}"))?;
        let hovered = shell::build(&state, review.size, review.dpi, hover.as_deref());
        let actual = text(&hovered, "HubStatusBar")?;
        check(actual == expected, &format!("{id} hint {actual:?}, expected {expected:?}"))?;
    }
    let detail = node(&layout, "HubProjectDetails")?.computed_rect;
    let main = node(&layout, "HubPage")?.computed_rect;
    let cursor = (detail.x + detail.width / 2.0, detail.y + detail.height - 8.0);
    check(main.contains(cursor.0, cursor.1) && !detail.contains(cursor.0 / review.dpi, cursor.1 / review.dpi), "DPI fixture does not distinguish physical and logical cursor positions")?;
    // Expand enough real, same-build choices to overflow the tall details pane.
    for _ in 0..8 { fixture.editor_alias()?; }
    state.refresh();
    wait(&mut state, |s| s.snapshot.engines(Role::Editor).len() == 10, "150% DPI overflow fixture")?;
    review.click(&mut state, "HubProjEnginePickBtn")?;
    wheel(&review.layout(&state), &mut state, cursor, true);
    check(state.detail_offset > 0 && state.offset == 0, "physical wheel did not scroll details independently")?;
    wheel(&review.layout(&state), &mut state, cursor, false);
    check(state.detail_offset == 0 && state.offset == 0, "physical wheel did not return details to the top")?;
    review.click(&mut state, "HubProjEnginePickBtn")?;
    fixture.store.update(|catalog| { catalog.engines = vec![fixture.install.root.clone(), alias]; Ok(()) })?;
    state.refresh();
    wait(&mut state, |s| s.snapshot.installs.len() == 2, "restore two engine rows")?;

    review.click(&mut state, "ProjMenu_0")?;
    node(&review.layout(&state), "HubRowMenu")?;
    check(state.modal.is_none(), "row menu opened a modal")?;
    for id in ["ProjMenuPin_0", "ProjMenuPlayer_0", "ProjMenuCache_0", "ProjMenuReveal_0", "ProjMenuRemove_0"] {
        review.clickable(&state, id)?;
        review.key(&mut state, NamedKey::Tab, ModifiersState::empty());
        check(state.focus == id, &format!("row menu Tab skipped {id}"))?;
    }
    review.capture_hover(&state, "hp05-dpi150-hover-and-menu", Some("ProjRow_0"))?;
    review.key(&mut state, NamedKey::Escape, ModifiersState::empty());
    check(state.focus == "ProjMenu_0" && node(&review.layout(&state), "HubRowMenu").is_err(), "row menu Esc did not restore trigger focus")?;
    review.click(&mut state, "ProjMenu_0")?;
    review.click(&mut state, "ProjMenuRemove_0")?;
    check(prompt(&state, Prompt::Remove), "row menu Remove did not open confirmation")?;
    review.key(&mut state, NamedKey::Escape, ModifiersState::empty());
    review.click(&mut state, "Nav_Installs")?;
    unique(&review.layout(&state), &["HubInstall_0::role_editor", "HubInstall_1::role_editor"])?;
    review.click(&mut state, "Nav_ScanDirs")?;
    unique(&review.layout(&state), &["HubScanRoot_0", "HubScanRoot_1"])
}
