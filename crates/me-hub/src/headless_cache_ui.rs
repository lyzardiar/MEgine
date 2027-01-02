//! HCU acceptance drives the real Hub controls and shared cache transactions.

use crate::{catalog::{Entry, Store}, input, install::{self, Install}, launch_runner::Failure, path_fmt::clean_error_text,
    renderer::Renderer, shell::{self, Layout}, state::{Effect, State}};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_project::{Project, ProjectError, ProjectManifest, ProjectTemplate, Role, StagingDir, PROJECT_FILE, SCHEMA_VERSION, atomic_ron};
use me_ui::{UiNode, WidgetKind};
use serde::Serialize;
use std::{fs, path::{Path, PathBuf}, sync::Arc, thread, time::{Duration, Instant}};
use winit::keyboard::{Key, ModifiersState, NamedKey};

#[path = "headless_cache_ui/cases.rs"]
mod cases;
#[path = "headless_cache_ui/rebuild.rs"]
mod rebuild;
#[cfg(test)]
#[path = "headless_cache_ui_tests.rs"]
mod tests;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
type Check = fn(&mut Replay<'_>) -> Result;

const CASES: [(&str, Check); 10] = [
    ("Empty project pre-cook", rebuild::empty), ("Manage Cache, Esc, clean and preservation", cases::clean),
    ("Long-path rebuild and logs", rebuild::long), ("Activity lock and external handle retries", cases::locked),
    ("Read-only consent", cases::readonly), ("Reparse point and re-scan", cases::reparse), ("CLI engine binding", rebuild::engine),
    ("Rebuild failure and cancellation drain", rebuild::cancel), ("Journal rollback and purge", cases::recover), ("Narrow drawer, DPI and focus ring", cases::layout),
];

#[derive(Serialize)]
struct Verdict { id: String, status: &'static str, scenario: &'static str, error: Option<String> }

pub fn verify(store: Store, output: &Path) -> std::result::Result<(), Failure> {
    let error = |message: String| ProjectError::new("CacheIoFailed", clean_error_text(&message));
    fs::create_dir_all(output).map_err(|err| error(err.to_string()))?;
    let output = output.canonicalize().map_err(|err| error(err.to_string()))?;
    let fixture_dir = StagingDir::new(&output)?;
    let engine = install::roots(&store)?.iter().find_map(|path| Install::load(path).ok().filter(|install| install.verify(Role::Cli).is_ok()));
    let mut captures = Captures { output: output.clone(), renderer: None };
    let mut verdicts = Vec::new();
    for (index, (scenario, run)) in CASES.into_iter().enumerate() {
        let id = format!("HCU-{:02}", index + 1);
        let result = Replay::new(fixture_dir.path().join(&id), engine.as_ref(), &mut captures).and_then(|mut replay| run(&mut replay));
        let failure = result.err().map(|err| clean_error_text(&err.to_string()));
        let status = if failure.is_none() { "Passed" } else { "Failed" };
        println!("{id} {status} · {scenario}{}", failure.as_ref().map_or(String::new(), |detail| format!(" · {detail}")));
        verdicts.push(Verdict { id, status, scenario, error: failure });
    }
    atomic_ron(&output.join("hub-cache-ui.ron"), &verdicts, true)?;
    let failed = verdicts.iter().filter(|case| case.error.is_some()).count();
    if failed != 0 { return Err(error(format!("{failed}/10 HCU scenarios failed; see hub-cache-ui.ron")).into()); }
    Ok(())
}

struct Captures { output: PathBuf, renderer: Option<(Arc<GpuDevice>, Renderer)> }

impl Captures {
    fn save(&mut self, layout: &Layout, [w, h]: [u32; 2], name: &str) -> Result {
        if self.renderer.is_none() {
            let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
            let renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
            self.renderer = Some((gpu, renderer));
        }
        let (gpu, renderer) = self.renderer.as_mut().expect("initialized capture renderer");
        let target = OffscreenCaptureTarget::new(gpu, w, h);
        renderer.draw(gpu, &layout.tree, &target.view, [w, h]);
        image::save_buffer(self.output.join(format!("{name}.png")), &target.readback_rgba8(gpu)?, w, h, image::ColorType::Rgba8)?;
        Ok(())
    }
}

struct Replay<'a> {
    home: PathBuf,
    state: State,
    engine: Option<&'a Install>,
    output: &'a mut Captures,
    size: [u32; 2],
    dpi: f32,
}

impl<'a> Replay<'a> {
    fn new(home: PathBuf, engine: Option<&'a Install>, output: &'a mut Captures) -> Result<Self> {
        fs::create_dir(&home)?;
        let state = State::new(Store::new(home.join("state")), true);
        Ok(Self { home, state, engine, output, size: [1280, 800], dpi: 1.0 })
    }

    fn project(&mut self, name: &str, long: bool) -> Result<PathBuf> {
        let mut path = self.home.clone();
        if long {
            for index in 0..8 { path.push(format!("中文 空格 缓存验收 {index} 深目录abcdefghijklmnopqrstuvwxyz12345")); }
        }
        path.push(name);
        fs::create_dir_all(&path)?;
        let manifest = ProjectManifest { schema_version: SCHEMA_VERSION, name: name.into(),
            engine_version: self.engine.map_or(me_project::ENGINE_VERSION, |install| &install.manifest.engine_version).into(),
            engine_build: self.engine.map(|install| install.manifest.build_id.clone()), template: Some(ProjectTemplate::Canvas2D),
            startup_scene: "Main.mscene.ron".into(), script_entry: String::new(), scenes: None };
        atomic_ron(&path.join(PROJECT_FILE), &manifest, false)?;
        fs::write(path.join("Main.mscene.ron"), br#"(schema_version: 114, name: "Hub Cache Fixture", entities: [])"#)?;
        let project = Project::open(&path)?;
        let root = project.root.clone();
        self.state.store.update(|catalog| {
            let mut entry = Entry::from_project(&project);
            entry.last_opened_at = Some(1000 - catalog.entries.len() as u64);
            catalog.entries.push(entry);
            Ok(())
        })?;
        self.state.refresh();
        self.wait(|s| s.snapshot.recent.iter().any(|row| row.entry.root == root), "registered fixture is visible")?;
        Ok(root)
    }

    fn layout(&self) -> Layout { shell::build(&self.state, self.size, self.dpi, None) }

    fn select(&mut self, root: &Path) -> Result {
        let index = self.index(root)?;
        self.click(&format!("ProjRow_{index}"))?;
        self.scanned(root)
    }

    fn index(&self, root: &Path) -> Result<usize> {
        self.state.visible_rows().position(|(_, row)| row.entry.root == root).ok_or_else(|| "missing project row".into())
    }

    fn scanned(&mut self, root: &Path) -> Result { self.wait(|s| s.cache.report(root).is_some(), "cache scan completion") }

    fn reveal(&mut self, id: &str) {
        if let Some(offset) = self.layout().detail_scroll.and_then(|scroll| scroll.reveal(id, self.state.detail_offset)) { self.state.detail_offset = offset; }
    }

    fn click(&mut self, id: &str) -> Result<Option<Effect>> {
        self.reveal(id);
        check(hit(&self.layout(), id)?, &format!("{id} was not hittable"))?;
        Ok(input::activate(&mut self.state, id))
    }

    fn key(&mut self, key: NamedKey) {
        let layout = self.layout();
        input::key(&mut self.state, &layout, &Key::Named(key), ModifiersState::empty(), None);
    }

    fn wait(&mut self, condition: impl Fn(&State) -> bool, label: &str) -> Result {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.state.poll();
            if condition(&self.state) { return Ok(()); }
            if Instant::now() >= deadline { return Err(format!("Timed out waiting for {label}").into()); }
            thread::sleep(Duration::from_millis(4));
        }
    }

    fn confirm(&mut self, id: &str) -> Result {
        self.click(id)?;
        self.click("HubCacheConfirmGoBtn")?;
        Ok(())
    }

    fn completed(&mut self, root: &Path, code: Option<&str>) -> Result {
        self.wait(|s| !s.cache.is_running(root) && s.cache.results.contains_key(root), "maintenance completion")?;
        self.scanned(root)?;
        let result = &self.state.cache.results[root].result;
        match (result, code) {
            (Ok(_), None) => Ok(()),
            (Err(failure), Some(code)) if failure.error.code == code => Ok(()),
            (Err(failure), _) => Err(failure.error.to_string().into()),
            (Ok(_), Some(code)) => Err(format!("Expected {code}, maintenance succeeded").into()),
        }
    }

    fn capture(&mut self, name: &str, focus: &str) -> Result {
        self.reveal(focus);
        let layout = self.layout();
        self.output.save(&layout, self.size, name)
    }
}

fn check(condition: bool, message: &str) -> Result { if condition { Ok(()) } else { Err(message.to_owned().into()) } }

fn node<'a>(layout: &'a Layout, id: &str) -> Result<&'a UiNode> {
    layout.tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).ok_or_else(|| format!("Missing {id}").into())
}

fn hit(layout: &Layout, id: &str) -> Result<bool> {
    let target = node(layout, id)?.computed_rect;
    Ok(layout.hit(target.x + target.width * 0.5, target.y + target.height * 0.5).as_deref() == Some(id))
}

fn contains(layout: &Layout, sample: &str) -> bool {
    layout.tree.iter().any(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } | WidgetKind::Button { label: text, .. } => text.contains(sample), _ => false,
    })
}

fn write(path: &Path, bytes: &[u8]) -> Result {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    fs::write(path, bytes)?;
    Ok(())
}
