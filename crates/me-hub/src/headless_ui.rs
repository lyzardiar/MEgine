//! Offscreen verification uses the same hit tests, controls, state, and launch runner as the window.

use crate::{catalog::Store, input, renderer::Renderer, shell::{self, Layout}, state::{Modal, State}};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_project::{PROJECT_FILE, Project, ProjectError, ProjectTemplate, Result, Role, unique_id};
use me_ui::{UiNode, UiRect};
use std::{fs, path::{Path, PathBuf}, thread, time::{Duration, Instant}};
use winit::keyboard::{Key, ModifiersState, NamedKey};

pub fn verify(store: Store, output: &Path) -> Result<()> {
    let error = |err: std::io::Error| ProjectError::at("UiVerificationFailed", output, err);
    fs::create_dir_all(output).map_err(error)?;
    check(store.load()?.entries.is_empty(), "UI verification requires an empty project registry")?;
    let root = output.canonicalize().map_err(error)?.join(format!("run-{}", unique_id()?));
    fs::create_dir(&root).map_err(error)?;
    let mut state = State::new(store, true);
    wait(&mut state, |state| !state.snapshot.engines(Role::Cli).is_empty(), "an installed CLI is required")?;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|err| verify_error(err.to_string()))?;
    let mut renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut review = Review { gpu: &gpu, renderer: &mut renderer, root: &root, size: [1120, 720], dpi: 1.0, shots: 0 };

    for id in ["HubEmptyNewBtn", "HubEmptyAddBtn", "HubEmptyScanBtn"] { review.clickable(&state, id)?; }
    review.capture(&state, "h1-empty")?;
    review.click(&mut state, "Nav_Installs")?;
    let layout = review.layout(&state);
    check(layout.tree.iter().filter(|(_, node)| node.name == "HubInstall::role" && node.computed_rect.width >= 110.0).count() >= 3, "engine verification badges collapsed")?;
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
    review.click(&mut state, "NewProjCreateOnlyBtn")?;
    wait(&mut state, |state| state.snapshot.recent.iter().any(|row| row.entry.name == "互动 UI 工程"), "Canvas project creation")?;
    check(Project::open(&canvas)?.manifest.template == Some(ProjectTemplate::Canvas2D), "Canvas template mismatch")?;
    review.new_project(&mut state, &projects, "基础 3D 工程", true)?;
    review.click(&mut state, "NewProjCreateOpenBtn")?;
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
    wait(&mut state, |state| state.diagnostics.get(&external).is_some_and(|failure| failure.error.code == "SceneLoadFailed"), "child scene failure")?;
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
    fs::copy(install.verify(Role::Cli)?, cli_only.join(&cli_name)).map_err(error)?;
    let mut only = install.manifest;
    only.cli = cli_name.into();
    me_project::atomic_ron(&cli_only.join(me_project::ENGINE_FILE), &only, false)?;
    state.store.update(|catalog| { catalog.engines.insert(0, cli_only.clone()); Ok(()) })?;
    state.refresh();
    wait(&mut state, |state| state.snapshot.engines(Role::Cli).first().is_some_and(|install| install.root == cli_only), "CLI-only fixture available")?;
    let partial = projects.join("启动失败 工程");
    review.new_project(&mut state, &projects, "启动失败 工程", true)?;
    review.click(&mut state, "NewProjCreateOpenBtn")?;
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
            || (size[0] < 760 && nav.height == 36.0 && detail.height == 210.0), "responsive navigation/detail layout")?;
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
        let card_b = node(&layout, "TemplateCard_3D")?.computed_rect;
        check((size[0] >= 760 && card_a.y == card_b.y && card_a.x < card_b.x)
            || (size[0] < 760 && card_a.x == card_b.x && card_a.y < card_b.y), "template cards did not follow breakpoint")?;
        review.clickable(&state, "NewProjCreateOpenBtn")?;
        review.key(&mut state, NamedKey::Tab, ModifiersState::empty());
        check(review.layout(&state).focus.contains(&state.focus) && !state.focus.starts_with("Nav_"), "focus escaped modal")?;
        review.capture(&state, &format!("h10-{name}-modal"))?;
        review.key(&mut state, NamedKey::Escape, ModifiersState::empty());
        check(state.modal.is_none(), "Esc did not close modal")?;
    }
    review.size = [1260, 900];
    review.dpi = 1.5;
    check(node(&review.layout(&state), "HubNavigation")?.computed_rect.width == 84.0, "DPI did not use logical breakpoints")?;
    review.capture(&state, "h10-dpi150")?;
    println!("Hub UI verification passed: {} captures at {}", review.shots, root.display());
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

    fn clickable(&self, state: &State, id: &str) -> Result<()> {
        let layout = self.layout(state);
        let UiRect { x, y, width, height } = node(&layout, id)?.computed_rect;
        check(x >= 0.0 && y >= 0.0 && x + width <= self.size[0] as f32 + 1.0 && y + height <= self.size[1] as f32 + 1.0
            && width > 0.0 && height > 0.0, &format!("{id} outside viewport: {x},{y} {width}x{height}"))?;
        check(layout.hit(x + width / 2.0, y + height / 2.0).as_deref() == Some(id), &format!("{id} is not hittable"))
    }

    fn click(&self, state: &mut State, id: &str) -> Result<()> {
        self.clickable(state, id)?;
        input::activate(state, id);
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

    fn capture(&mut self, state: &State, name: &str) -> Result<()> {
        let target = OffscreenCaptureTarget::new(self.gpu, self.size[0], self.size[1]);
        self.renderer.draw(self.gpu, &self.layout(state).tree, &target.view, self.size);
        let pixels = target.readback_rgba8(self.gpu).map_err(|err| verify_error(err.to_string()))?;
        let path: PathBuf = self.root.join(format!("{name}.png"));
        image::save_buffer(&path, &pixels, self.size[0], self.size[1], image::ColorType::Rgba8)
            .map_err(|err| ProjectError::at("UiVerificationFailed", &path, err))?;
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
