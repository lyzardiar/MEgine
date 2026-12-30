//! Exercises a disposable project through the same rendered controls, worker and catalog as the Hub.
use super::*;
use crate::binding::Target;
use me_project::{ProjectManifest, atomic_ron};

const SWITCH: &str = "HubSwitchEngineBtn";
const ROLLBACK: &str = "HubRollbackEngineBtn";
const CANCEL: &str = "HubBindingCancel";
const CONFIRM: &str = "HubBindingConfirm";

pub fn verify_binding(store: Store, from: &Path, to: &Path, output: &Path) -> Result<()> {
    let (a, b) = (Install::load(from)?, Install::load(to)?);
    let run = format!("binding-{}", unique_id()?);
    let dir = output.join(&run);
    io(&dir, fs::create_dir_all(&dir))?;
    let dir = io(&dir, dir.canonicalize())?;
    let store = Store::new(store.dir.join(&run));
    let root = dir.join("Project A");
    io(&root, fs::create_dir(&root))?;
    let file = root.join(PROJECT_FILE);
    let manifest = ProjectManifest { schema_version: SCHEMA_VERSION, name: "Engine binding".into(), engine_version: a.manifest.engine_version.clone(),
        engine_build: Some(a.manifest.build_id.clone()), template: Some(ProjectTemplate::Canvas2D), startup_scene: "Main.mscene.ron".into(),
        script_entry: String::new(), scenes: None };
    check(!manifest.matches(&b.manifest.engine_version, &b.manifest.build_id), "provide two different builds")?;
    atomic_ron(&file, &manifest, false)?;
    io(&root, fs::write(root.join(&manifest.startup_scene), "()"))?;
    io(&root, fs::write(root.join("Main.mscene.ron.meta"), "(schema_version:2, guid:((17,1,0,0,0,0,0,0,0,0,0,0,0,0,0,1)), importer:Scene)"))?;
    let (project, original) = Project::open_with_manifest_source(&root)?;
    check(project.scene_list()?.issues.is_empty(), "binding fixture scene is invalid")?;
    store.update(|catalog| {
        catalog.engines = vec![a.root.clone(), b.root.clone()];
        catalog.register(&project);
        catalog.entries[0].engine = Some(a.root.clone());
        Ok(())
    })?;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|err| verify_error(err.to_string()))?;
    let mut renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut review = Review { gpu: &gpu, renderer: &mut renderer, root: &dir, size: [1120, 720], dpi: 1.0, shots: 0 };
    let mut state = State::new(store.clone(), true);
    wait(&mut state, |state| !state.projects_loading, "waiting for binding installations")?;
    if state.selected.as_ref() != Some(&project.root) { review.binding_click(&mut state, "ProjRow_0")?; }
    check(state.selected.as_ref() == Some(&project.root), "project row did not select the isolated project")?;
    let (from, to) = (Target::of(&a), Target::of(&b));
    let choice = state.binding_targets(&project).position(|target| target == to).ok_or_else(|| verify_error("target roles were not verified"))?;
    let id = format!("HubSwitchEngineChoice_{choice}");
    let initial_catalog = io(&store.path(), fs::read(store.path()))?;
    for (label, size, dpi) in [("desktop", [1120, 720], 1.0), ("small", [640, 480], 1.0), ("scaled", [960, 720], 1.5)] {
        review.size = size;
        review.dpi = dpi;
        review.binding_click(&mut state, SWITCH)?;
        review.binding_reveal(&mut state, &id)?;
        review.capture(&state, &format!("{label}-choices"))?;
        review.binding_click(&mut state, &id)?;
        review.binding_modal(&state, &from, &to, false)?;
        review.capture(&state, &format!("{label}-switch"))?;
        review.key(&mut state, NamedKey::Enter, ModifiersState::empty());
        check(state.modal.is_none() && state.focus == SWITCH && !state.binding_busy(), "default activation must cancel and restore focus")?;
        check(io(&file, fs::read(&file))? == original && io(&store.path(), fs::read(store.path()))? == initial_catalog, "cancel changed project or catalog")?;
    }

    review.binding_click(&mut state, SWITCH)?;
    review.binding_click(&mut state, &id)?;
    review.binding_modal(&state, &from, &to, false)?;
    review.key(&mut state, NamedKey::Tab, ModifiersState::empty());
    check(state.focus == CONFIRM, "switch did not receive focus")?;
    review.key(&mut state, NamedKey::Space, ModifiersState::empty());
    review.binding_wait(&mut state, &project.root, &to)?;
    review.binding_reveal(&mut state, ROLLBACK)?;
    review.capture(&state, "scaled-switched")?;
    review.binding_click(&mut state, ROLLBACK)?;
    review.binding_modal(&state, &to, &from, true)?;
    review.capture(&state, "scaled-rollback")?;
    review.key(&mut state, NamedKey::Escape, ModifiersState::empty());
    check(state.focus == ROLLBACK && !state.binding_busy() && b.matches(&Project::open(&root)?), "Escape must retain the switch")?;
    review.size = [1120, 720];
    review.dpi = 1.0;
    review.binding_click(&mut state, ROLLBACK)?;
    review.binding_modal(&state, &to, &from, true)?;
    review.capture(&state, "desktop-rollback")?;
    review.binding_click(&mut state, CONFIRM)?;
    review.binding_wait(&mut state, &project.root, &from)?;
    check(io(&file, fs::read(&file))? == original, "rollback did not restore the original binding")?;
    check(store.load()?.entries[0].binding.is_none() && node(&review.layout(&state), ROLLBACK).is_err(), "a second rollback is still available")?;
    review.capture(&state, "desktop-restored")?;
    println!("Hub engine binding passed: {} captures at {}", review.shots, dir.display());
    Ok(())
}

impl Review<'_> {
    fn binding_reveal(&self, state: &mut State, id: &str) -> Result<()> {
        let layout = self.layout(state);
        if let Some(scroll) = &layout.detail_scroll && let Some(offset) = scroll.reveal(id, state.detail_offset) {
            let down = offset > state.detail_offset;
            for _ in 0..state.detail_offset.abs_diff(offset) { input::scroll(state, &layout, true, down); }
        }
        self.clickable(state, id)
    }

    fn binding_click(&self, state: &mut State, id: &str) -> Result<()> {
        self.binding_reveal(state, id)?;
        let layout = self.layout(state);
        input::activate_in_layout(state, &layout, id);
        Ok(())
    }

    fn binding_modal(&self, state: &State, from: &Target, to: &Target, rollback: bool) -> Result<()> {
        check(state.focus == CANCEL && state.binding_confirmation().is_some_and(|draft| &draft.from == from && &draft.to == to
            && draft.rollback == rollback && draft.pinned), "incorrect confirmation or default focus")?;
        self.clickable(state, CANCEL)?;
        self.clickable(state, CONFIRM)?;
        let layout = self.layout(state);
        let a = node(&layout, CANCEL)?.computed_rect;
        let b = node(&layout, CONFIRM)?.computed_rect;
        check(a.x + a.width <= b.x && !layout.actionable("HubOpenEditorBtn"), "modal controls overlap or background is active")
    }

    fn binding_wait(&self, state: &mut State, root: &Path, target: &Target) -> Result<()> {
        check(state.binding_locked(root) && state.active.contains(root) && !self.layout(state).actionable("HubRemoveRecordBtn"), "binding worker did not lock the project")?;
        wait(state, |state| !state.binding_busy(), "engine switch did not finish")?;
        if let Some(error) = state.binding_error(root) { return Err(verify_error(error.to_string())); }
        let project = Project::open(root)?;
        check(project.manifest.engine_version == target.version && project.manifest.engine_build.as_ref() == Some(&target.build)
            && state.selected_row().is_some_and(|row| row.entry.engine.as_ref() == Some(&target.root)), "project and refreshed installation disagree")
    }
}
