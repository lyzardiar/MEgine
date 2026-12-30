//! Offscreen verification uses the same hit tests, controls, state, and launch runner as the window.

use crate::{catalog::Store, input, install::Install, renderer::Renderer, shell::{self, Layout}, state::{Modal, State}};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_project::{LaunchReport, LaunchStatus, PROJECT_FILE, Project, ProjectError, ProjectTemplate, Result, Role, SCHEMA_VERSION, unique_id};
use me_ui::{UiNode, UiRect};
use std::{collections::HashSet, fs, path::{Path, PathBuf}, process::Command, thread, time::{Duration, Instant}};
use winit::keyboard::{Key, ModifiersState, NamedKey};

#[path = "headless_polish.rs"]
mod polish;
#[path = "headless_templates.rs"]
pub(crate) mod templates;
#[path = "headless_offline.rs"]
mod offline;
pub use offline::verify_offline;
#[path = "headless_pinning.rs"]
mod pinning;
pub use pinning::verify_pinning;
#[path = "headless_binding.rs"]
mod binding;
pub use binding::verify_binding;

const CORRUPT_SCENE: &str = "SceneCorruptOrUnsupported";

pub fn verify(store: Store, output: &Path) -> Result<()> {
    let error = |err: std::io::Error| ProjectError::at("UiVerificationFailed", output, err);
    fs::create_dir_all(output).map_err(error)?;
    let root = output.canonicalize().map_err(error)?.join(format!("run-{}", unique_id()?));
    fs::create_dir(&root).map_err(error)?;
    let bundled = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
    let engines = match bundled.filter(|dir| dir.join(me_project::ENGINE_FILE).is_file()) {
        Some(dir) => vec![dir],
        None => crate::install::roots(&store)?,
    };
    let install = engines.iter().filter_map(|path| Install::load(path).ok()).find(|install| install.manifest.player.is_some() && install.verify_registration().is_ok())
        .ok_or_else(|| verify_error("a verified CLI, Editor and Player installation is required"))?;
    templates::verify(&root, &install)?;
    let isolated = Store::new(root.join("legacy-state"));
    isolated.update(|catalog| { catalog.engines = vec![install.root.clone()]; Ok(()) })?;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|err| verify_error(err.to_string()))?;
    let mut renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut review = Review { gpu: &gpu, renderer: &mut renderer, root: &root, size: [1120, 720], dpi: 1.0, shots: 0 };
    polish::verify(&mut review, &install, isolated)?;
    println!("Hub UI verification passed: {} captures at {}", review.shots, root.display());
    Ok(())
}

fn verify_legacy(review: &mut Review<'_>, store: Store) -> Result<()> {
    let root = review.root;
    let error = |err: std::io::Error| ProjectError::at("UiVerificationFailed", root, err);
    let mut state = State::new(store, true);
    wait(&mut state, |state| !state.snapshot.engines(Role::Cli).is_empty(), "an installed CLI is required")?;
    for id in ["HubEmptyNewBtn", "HubEmptyAddBtn", "HubEmptyScanBtn"] { review.clickable(&state, id)?; }
    review.capture(&state, "h1-empty")?;
    review.click(&mut state, "Nav_Installs")?;
    let layout = review.layout(&state);
    check(["editor", "cli", "player"].iter().all(|role| node(&layout, &format!("HubInstall_0::role_{role}")).is_ok_and(|node| node.computed_rect.width >= 110.0)), "engine verification badges collapsed")?;
    review.capture(&state, "h5-install-roles")?;
    review.click(&mut state, "Nav_Projects")?;
    let corrupt_dir = root.join("Corrupt State");
    fs::create_dir(&corrupt_dir).map_err(error)?;
    let corrupt = Store::new(corrupt_dir);
    let original = b"(broken";
    fs::write(corrupt.path(), original).map_err(error)?;
    let mut broken = State::new(corrupt.clone(), true);
    review.capture(&broken, "h1-corrupt")?;
    check(fs::read(corrupt.path()).map_err(error)? == original, "invalid state was changed before recovery")?;
    review.click(&mut broken, "HubBackupResetStateBtn")?;
    wait(&mut broken, |state| state.state_error.is_none(), "state recovery")?;
    check(fs::read_dir(&corrupt.dir).map_err(error)?.filter_map(std::io::Result::ok).any(|entry| {
        entry.file_name().to_string_lossy().starts_with("hub_projects.ron.corrupt.") && fs::read(entry.path()).is_ok_and(|bytes| bytes == original)
    }), "recovery did not preserve the original")?;

    let projects = root.join("本地 工程");
    fs::create_dir(&projects).map_err(error)?;
    let canvas = projects.join("互动 UI 工程");
    let world = projects.join("基础 3D 工程");
    review.new_project(&mut state, &projects, "互动 UI 工程", false)?;
    review.click(&mut state, "NewProjEnginePickBtn")?;
    review.click(&mut state, "NewProjEngineChoice_0")?;
    review.capture(&state, "h2-create-2d")?;
    review.create_project(&mut state, "NewProjCreateOnlyBtn")?;
    wait(&mut state, |state| state.snapshot.recent.iter().any(|row| row.entry.name == "互动 UI 工程"), "Canvas project creation")?;
    check(Project::open(&canvas)?.manifest.template == Some(ProjectTemplate::Canvas2D), "Canvas template mismatch")?;
    review.new_project(&mut state, &projects, "基础 3D 工程", true)?;
    review.create_project(&mut state, "NewProjCreateOpenBtn")?;
    wait(&mut state, |state| state.snapshot.recent.iter().any(|row| row.entry.root == world && row.entry.last_opened_at.is_some()), "Basic 3D Editor Ready")?;
    check(Project::open(&world)?.manifest.template == Some(ProjectTemplate::Basic3D), "Basic 3D template mismatch")?;
    review.new_project(&mut state, &projects, "基础 3D 工程", true)?;
    let layout = review.layout(&state);
    check(!layout.focus.iter().any(|name| name.starts_with("NewProjCreate")), "destination collision did not disable creation")?;
    review.capture(&state, "h2-destination-exists")?;
    review.key(&mut state, NamedKey::Escape, ModifiersState::empty());

    let external = projects.join("外部 已有工程");
    let install = state.snapshot.engines(Role::Cli)[0].root.clone();
    let outside = Store::new(root.join("Other Hub State"));
    crate::install::scaffold(&outside, &external, "外部 已有工程", ProjectTemplate::Basic3D, &install)?;
    review.click(&mut state, "Nav_ScanDirs")?;
    review.click(&mut state, "HubAddScanDir")?;
    review.fill(&mut state, "HubPathInput", &projects.display().to_string())?;
    review.click(&mut state, "ConfirmPath")?;
    wait(&mut state, |state| state.snapshot.discovered.len() == 1, "external scan candidate")?;
    review.click(&mut state, "Nav_Projects")?;
    review.capture(&state, "h3-discovered")?;
    for path in [external.clone(), external.join(PROJECT_FILE)] {
        review.click(&mut state, "HubAddBtn")?;
        review.click(&mut state, "HubAddFolder")?;
        review.fill(&mut state, "HubPathInput", &path.display().to_string())?;
        review.click(&mut state, "ConfirmPath")?;
        wait(&mut state, |state| state.snapshot.recent.len() == 3 && state.selected.as_ref() == Some(&external), "import existing project")?;
    }
    check(state.notice.contains("already registered"), "duplicate import feedback missing")?;
    review.capture(&state, "h3-duplicate")?;

    let moved = projects.join("迁移 后的 UI 工程");
    fs::rename(&canvas, &moved).map_err(error)?;
    review.click(&mut state, "HubRefreshBtn")?;
    wait(&mut state, |state| state.snapshot.recent.iter().any(|row| row.entry.root == canvas && row.project.as_ref().is_err_and(|err| err.code == "ProjectMissing")), "missing moved project")?;
    let index = state.visible_rows().position(|(_, row)| row.entry.root == canvas).ok_or_else(|| verify_error("missing project row"))?;
    review.click(&mut state, &format!("ProjQuick_{index}"))?;
    review.fill(&mut state, "HubPathInput", &moved.display().to_string())?;
    review.click(&mut state, "ConfirmPath")?;
    wait(&mut state, |state| state.snapshot.recent.iter().any(|row| row.entry.root == moved), "relocated project")?;
    review.capture(&state, "h4-relocated")?;
    review.click(&mut state, "HubRunPlayerBtn")?;
    wait(&mut state, |state| state.snapshot.recent.first().is_some_and(|row| row.entry.root == moved && row.entry.last_opened_at.is_some()), "Canvas Player Ready")?;
    review.capture(&state, "h6-projects-ready")?;

    let scene = external.join("assets/scenes/Main.mscene.ron");
    let original = fs::read(&scene).map_err(error)?;
    fs::write(&scene, "invalid scene").map_err(error)?;
    let index = state.visible_rows().position(|(_, row)| row.entry.root == external).ok_or_else(|| verify_error("missing imported row"))?;
    review.click(&mut state, &format!("ProjRow_{index}"))?;
    review.click(&mut state, "HubOpenEditorBtn")?;
    wait(&mut state, |state| state.diagnostics.get(&external).is_some_and(|failure| failure.error.code == CORRUPT_SCENE && failure.attempt_dir.is_some()), "child scene failure")?;
    let catalog = state.store.load()?;
    check(catalog.entries[catalog.lookup(&external).expect("registered")].last_opened_at.is_none(), "failed startup reordered the project")?;
    review.capture(&state, "h8-launch-failed")?;
    fs::write(&scene, original).map_err(error)?;
    review.click(&mut state, "HubRetryLaunch")?;
    wait(&mut state, |state| state.snapshot.recent.first().is_some_and(|row| row.entry.root == external && row.entry.last_opened_at.is_some()), "Editor retry Ready")?;

    let cli_only = root.join("CLI Only");
    fs::create_dir(&cli_only).map_err(error)?;
    let install = crate::install::Install::load(&install)?;
    let cli_name = install.manifest.cli.file_name().expect("CLI filename").to_owned();
    let _cli_fixture = fixture_executable(&install.verify(Role::Cli)?, &cli_only.join(&cli_name))?;
    let mut only = install.manifest;
    only.cli = cli_name.into();
    me_project::atomic_ron(&cli_only.join(me_project::ENGINE_FILE), &only, false)?;
    state.store.update(|catalog| { catalog.engines.insert(0, cli_only.clone()); Ok(()) })?;
    state.refresh();
    wait(&mut state, |state| state.snapshot.engines(Role::Cli).first().is_some_and(|install| install.root == cli_only), "CLI-only fixture available")?;
    let auto_open = root.join("Auto Open");
    fs::create_dir(&auto_open).map_err(error)?;
    let partial = auto_open.join("启动失败 工程");
    review.new_project(&mut state, &auto_open, "启动失败 工程", true)?;
    review.create_project(&mut state, "NewProjCreateOpenBtn")?;
    wait(&mut state, |state| state.modal.is_none() && state.selected.as_ref() == Some(&partial)
        && state.diagnostics.get(&partial).is_some_and(|failure| failure.error.code == "EngineUnavailable")
        && state.snapshot.recent.iter().any(|row| row.entry.root == partial), "created project retained after failed auto-open")?;
    check(Project::open(&partial).is_ok(), "scaffold disappeared after launch failure")?;
    review.capture(&state, "h9-created-launch-blocked")?;

    for (size, name) in [([1120, 720], "1120x720"), ([840, 600], "840x600"), ([680, 560], "680x560"), ([640, 480], "640x480")] {
        review.size = size;
        state.offset = 0;
        state.select(external.clone());
        let layout = review.layout(&state);
        let nav = node(&layout, "HubNavigation")?.computed_rect;
        let detail = node(&layout, "HubProjectDetails")?.computed_rect;
        check((size[0] >= 1040 && nav.width == 192.0 && detail.width == 320.0)
            || ((760..1040).contains(&size[0]) && nav.width == 56.0 && detail.width == 256.0)
            || (size[0] < 760 && nav.height == 36.0 && (detail.height - (size[1] as f32 * 0.42).clamp(210.0, 240.0)).abs() <= 1.0), "responsive navigation/detail layout")?;
        review.clickable(&state, "HubOpenEditorBtn")?;
        check(node(&layout, "HubDragTitle::name")?.computed_rect.width >= 100.0, "Hub title has insufficient width")?;
        if !(760..1040).contains(&size[0]) {
            check(node(&layout, "Nav_Projects::label")?.computed_rect.width >= 66.0, "navigation label collapsed")?;
        }
        review.capture(&state, &format!("h10-{name}"))?;
        review.new_project(&mut state, &projects, "IME 中文", false)?;
        state.set_focus("NewProjFolderInput");
        state.ime.preedit = "候选".into();
        let layout = review.layout(&state);
        let card_a = node(&layout, "TemplateCard_2D")?.computed_rect;
        let card_b = node(&layout, "TemplateCard_Pixel2D")?.computed_rect;
        check((size[0] >= 760 && card_a.y == card_b.y && card_a.x < card_b.x)
            || (size[0] < 760 && card_a.x == card_b.x && card_a.y < card_b.y), "template cards did not follow breakpoint")?;
        review.clickable(&state, "NewProjCreateOpenBtn")?;
        review.key(&mut state, NamedKey::Tab, ModifiersState::empty());
        check(review.layout(&state).focus.contains(&state.focus) && !state.focus.starts_with("Nav_"), "focus escaped modal")?;
        review.capture(&state, &format!("h10-{name}-modal"))?;
        if size == [1120, 720] || size == [640, 480] {
            review.click(&mut state, "NewProjSamplesTab")?;
            review.clickable(&state, "TemplateCard_CavernLantern")?;
            review.clickable(&state, "NewProjCreateOpenBtn")?;
            review.capture(&state, &format!("h11-cavern-lantern-{name}"))?;
        }
        review.key(&mut state, NamedKey::Escape, ModifiersState::empty());
        check(state.modal.is_none(), "Esc did not close modal")?;
    }
    review.size = [1260, 900];
    review.dpi = 1.5;
    check(node(&review.layout(&state), "HubNavigation")?.computed_rect.width == 84.0, "DPI did not use logical breakpoints")?;
    review.capture(&state, "h10-dpi150")?;
    review.new_project(&mut state, &projects, "Cavern Lantern", false)?;
    review.click(&mut state, "NewProjSamplesTab")?;
    review.clickable(&state, "NewProjCreateOpenBtn")?;
    review.capture(&state, "h11-cavern-lantern-dpi150")?;
    review.size = [960, 720];
    review.clickable(&state, "NewProjCreateOpenBtn")?;
    review.capture(&state, "h11-cavern-lantern-640x480-dpi150")?;
    Ok(())
}

struct Review<'a> {
    gpu: &'a GpuDevice,
    renderer: &'a mut Renderer,
    root: &'a Path,
    size: [u32; 2],
    dpi: f32,
    shots: usize,
}

impl Review<'_> {
    fn layout(&self, state: &State) -> Layout { shell::build(state, self.size, self.dpi, None) }

    fn hit_target(&self, state: &State, id: &str) -> Result<String> {
        let layout = self.layout(state);
        let UiRect { x, y, width, height } = node(&layout, id)?.computed_rect;
        check(x >= 0.0 && y >= 0.0 && x + width <= self.size[0] as f32 + 1.0 && y + height <= self.size[1] as f32 + 1.0
            && width > 0.0 && height > 0.0, &format!("{id} outside viewport: {x},{y} {width}x{height}"))?;
        layout.hit(x + width / 2.0, y + height / 2.0).filter(|hit| hit == id).ok_or_else(|| verify_error(format!("{id} is not hittable")))
    }

    fn clickable(&self, state: &State, id: &str) -> Result<()> { self.hit_target(state, id).map(|_| ()) }

    fn click(&self, state: &mut State, id: &str) -> Result<()> {
        let hit = self.hit_target(state, id)?;
        input::activate(state, &hit);
        Ok(())
    }

    fn key(&self, state: &mut State, key: NamedKey, mods: ModifiersState) {
        let layout = self.layout(state);
        input::key(state, &layout, &Key::Named(key), mods, None);
    }

    fn fill(&self, state: &mut State, id: &str, text: &str) -> Result<()> {
        self.click(state, id)?;
        state.replace_text = true;
        state.edit_text(Some(text));
        Ok(())
    }

    fn new_project(&self, state: &mut State, parent: &Path, name: &str, basic: bool) -> Result<()> {
        self.click(state, "HubNewProjectBtn")?;
        if basic { self.click(state, "TemplateCard_3D")?; }
        self.fill(state, "NewProjNameInput", name)?;
        self.fill(state, "NewProjParentInput", &parent.display().to_string())?;
        check(matches!(&state.modal, Some(Modal::New(draft)) if draft.folder == name), "project folder did not follow name")
    }

    fn create_project(&self, state: &mut State, button: &str) -> Result<()> {
        self.click(state, button)?;
        wait(state, |s| s.modal.is_none() || s.modal_error.is_some(), "project creation")?;
        state.modal_error.clone().map_or(Ok(()), Err)
    }

    fn capture(&mut self, state: &State, name: &str) -> Result<()> {
        self.capture_hover(state, name, None)
    }

    fn capture_hover(&mut self, state: &State, name: &str, hover: Option<&str>) -> Result<()> {
        let target = OffscreenCaptureTarget::new(self.gpu, self.size[0], self.size[1]);
        let layout = shell::build(state, self.size, self.dpi, hover);
        self.renderer.draw(self.gpu, &layout.tree, &target.view, self.size);
        let pixels = target.readback_rgba8(self.gpu).map_err(|err| verify_error(err.to_string()))?;
        let path: PathBuf = self.root.join(format!("{name}.png"));
        image::save_buffer(&path, &pixels, self.size[0], self.size[1], image::ColorType::Rgba8)
            .map_err(|err| ProjectError::at("UiVerificationFailed", &path, err))?;
        if layout.actionable("NewProjCreateOpenBtn") {
            let UiRect { x, y, width, height } = node(&layout, "NewProjCreateOpenBtn")?.computed_rect;
            let pink = shell::PINK.map(|channel| (channel * 255.0).round() as u8);
            let filled = pixels.chunks_exact(self.size[0] as usize * 4).skip(y as usize).take(height as usize)
                .flat_map(|row| row.chunks_exact(4).skip(x as usize).take(width as usize))
                .filter(|pixel| pixel.iter().zip(pink).all(|(&actual, expected)| actual.abs_diff(expected) <= 16)).count();
            check(filled as f32 > width * height * 0.5, &format!("{name}: Create & Open fill missing from hit bounds at {} DPI", self.dpi))?;
        }
        self.shots += 1;
        Ok(())
    }
}

fn node<'a>(layout: &'a Layout, id: &str) -> Result<&'a UiNode> {
    layout.tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).ok_or_else(|| verify_error(format!("missing node {id}")))
}

fn wait(state: &mut State, done: impl Fn(&State) -> bool, label: &str) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        state.poll();
        if done(state) { return Ok(()); }
        if Instant::now() > deadline { return Err(verify_error(format!("{label}: {} {:?} {:?}", state.notice, state.modal_error, state.diagnostics))); }
        thread::sleep(Duration::from_millis(15));
    }
}

fn check(value: bool, label: &str) -> Result<()> {
    if value { Ok(()) } else { Err(verify_error(label)) }
}

fn verify_error(message: impl Into<String>) -> ProjectError { ProjectError::new("UiVerificationFailed", message) }

fn io<T>(path: &Path, result: std::io::Result<T>) -> Result<T> { result.map_err(|err| ProjectError::at("UiVerificationFailed", path, err)) }

struct FixtureExecutable(PathBuf);

impl Drop for FixtureExecutable {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0) { eprintln!("Hub fixture cleanup {}: {error}", self.0.display()); }
    }
}

fn fixture_executable(source: &Path, target: &Path) -> Result<FixtureExecutable> {
    // Candidate executables are immutable. Remove the staged name when the case ends.
    io(target, fs::hard_link(source, target).or_else(|_| fs::copy(source, target).map(|_| ())))?;
    Ok(FixtureExecutable(target.to_owned()))
}

fn entry(store: &Store, root: &Path) -> Result<crate::catalog::Entry> {
    let catalog = store.load()?;
    catalog.lookup(root).map(|i| catalog.entries[i].clone()).ok_or_else(|| verify_error(format!("unregistered project {}", root.display())))
}

fn opened_at(store: &Store, root: &Path) -> Result<Option<u64>> { Ok(entry(store, root)?.last_opened_at) }

fn attempts(store: &Store) -> Result<HashSet<PathBuf>> {
    let dir = store.dir.join("launches");
    if !dir.exists() { return Ok(HashSet::new()); }
    io(&dir, fs::read_dir(&dir))?.map(|item| {
        let item = io(&dir, item)?;
        Ok(io(&item.path(), item.file_type())?.is_dir().then(|| item.path()))
    }).filter_map(Result::transpose).collect()
}

fn new_attempt(store: &Store, before: &HashSet<PathBuf>) -> Result<PathBuf> {
    let dirs = attempts(store)?;
    let mut added = dirs.difference(before);
    let dir = added.next().ok_or_else(|| verify_error("launch did not create an attempt directory"))?;
    check(added.next().is_none(), "one launch action created multiple attempt directories")?;
    Ok(dir.clone())
}

fn read_receipt(path: &Path) -> Result<LaunchReport> {
    ron::from_str(&io(path, fs::read_to_string(path))?).map_err(|err| ProjectError::at("UiVerificationFailed", path, err))
}

struct LaunchBaseline {
    dirs: HashSet<PathBuf>,
    opened: Option<u64>,
}

impl LaunchBaseline {
    fn read(store: &Store, root: &Path) -> Result<Self> {
        Ok(Self { dirs: attempts(store)?, opened: opened_at(store, root)? })
    }
}

fn ready(state: &mut State, install: &Install, root: &Path, scene: &Path, role: Role, baseline: &LaunchBaseline) -> Result<()> {
    wait(state, |s| !s.active.contains(root), "child Ready")?;
    check(!state.diagnostics.contains_key(root), &format!("launch retained diagnostic {:?}", state.diagnostics.get(root)))?;
    let report = read_receipt(&new_attempt(&state.store, &baseline.dirs)?.join("result.ron"))?;
    check(report.status == LaunchStatus::Ready && report.schema_version == SCHEMA_VERSION && report.role == role && report.pid != 0
        && report.matches_paths(root, scene) && report.build_id == install.manifest.build_id && report.engine_version == install.manifest.engine_version,
        &format!("unexpected Ready receipt: {report:?}"))?;
    let opened = opened_at(&state.store, root)?;
    check(opened > baseline.opened, "matching Ready did not advance last_opened_at")?;
    wait(state, |s| s.snapshot.recent.first().is_some_and(|row| row.entry.root == root && row.entry.last_opened_at == opened), "Ready recent ordering")
}

fn cli_exits(store: &Store, project: &Path, engine: &Path, cli_only: &Path, missing: &Path) -> Result<()> {
    let exe = std::env::current_exe().map_err(|err| verify_error(err.to_string()))?;
    for (root, engine, role, timeout, expected, code) in [
        (project, engine, "editor", "30000", 0, "Ready"),
        (missing, engine, "editor", "30000", 3, "ProjectMissing"),
        (project, cli_only, "editor", "30000", 4, "EngineUnavailable"),
        (project, engine, "player", "1", 5, "StartupTimeout"),
    ] {
        let mut command = Command::new(&exe);
        crate::install::hide_console(&mut command);
        let output = io(&exe, command.arg("--state-dir").arg(&store.dir).args(["project", "open"]).arg(root)
            .args(["--target", role, "--engine"]).arg(engine).args(["--headless", "--timeout-ms", timeout]).output())?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        check(output.status.code() == Some(expected) && stdout.contains(code), &format!("CLI expected {expected} {code}, got {} {}", output.status, stdout.trim()))?;
    }
    Ok(())
}
