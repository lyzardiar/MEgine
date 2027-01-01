//! Multi-bounce GI lightmap baker UI and background job orchestration for the Lighting Panel.

use crate::insp_widgets::{checkbox_row, component_header, property_rows, section_body};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_base::{CookedVertex, Vec3};
use me_ecs::World;
use me_render::{
    BakeProgress, BakedLightmapAtlas, LightmapBakeMode, LightmapBakeSettings, MeshRenderer,
    SceneRenderer, bake_scene_lightmaps,
};
use me_scene::lightmap_bake::{
    apply_baked_lightmap_atlas, build_bake_scene_input, clear_baked_lightmaps_from_world,
    clear_lightmap_sidecar, load_lightmap_sidecar, save_lightmap_sidecar,
};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

pub(crate) const SECTION: &str = "LightSec_GI";
const BAKE_BTN: &str = "LightGiBake";
const CANCEL_BTN: &str = "LightGiCancel";
const CLEAR_BTN: &str = "LightGiClear";
const DENOISE_TOGGLE: &str = "LightGiDenoiseToggle";
const MODE_INDIRECT: &str = "LightGiMode_Indirect";
const MODE_FULL: &str = "LightGiMode_Full";
const RESOLUTIONS: [(&str, &str, u32); 3] = [
    ("LightGiRes_128", "128", 128),
    ("LightGiRes_256", "256", 256),
    ("LightGiRes_512", "512", 512),
];
const BOUNCES: [(&str, &str, u32); 4] = [
    ("LightGiBounces_0", "0", 0),
    ("LightGiBounces_1", "1", 1),
    ("LightGiBounces_2", "2", 2),
    ("LightGiBounces_3", "3", 3),
];
const SAMPLES: [(&str, &str, u32); 4] = [
    ("LightGiSamples_16", "16", 16),
    ("LightGiSamples_32", "32", 32),
    ("LightGiSamples_64", "64", 64),
    ("LightGiSamples_128", "128", 128),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GiPhase {
    #[default]
    Idle,
    Baking,
    Cancelling,
    Succeeded,
    Cancelled,
    Failed,
}

struct GiJob {
    generation: u64,
    scene_path: Option<PathBuf>,
    progress: Arc<BakeProgress>,
    worker: JoinHandle<Result<BakedLightmapAtlas, String>>,
}

pub(crate) struct State {
    pub settings: LightmapBakeSettings,
    pub phase: GiPhase,
    pub status: String,
    pub last_summary: Option<String>,
    pub scene_generation: u64,
    needs_gpu_clear: bool,
    job: Option<GiJob>,
    pending_start: bool,
    pending_apply: Option<(u64, BakedLightmapAtlas, Option<PathBuf>)>,
    pending_clear: bool,
    pending_scene_load: Option<PathBuf>,
    redraw: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            settings: LightmapBakeSettings::default(),
            phase: GiPhase::Idle,
            status: "No baked GI lightmaps.".into(),
            last_summary: None,
            scene_generation: 0,
            needs_gpu_clear: false,
            job: None,
            pending_start: false,
            pending_apply: None,
            pending_clear: false,
            pending_scene_load: None,
            redraw: false,
        }
    }
}

impl State {
    pub(crate) fn running(&self) -> bool {
        self.job.is_some()
    }

    pub(crate) fn take_redraw(&mut self) -> bool {
        std::mem::take(&mut self.redraw)
    }

    pub(crate) fn progress_fraction(&self) -> f32 {
        self.job.as_ref().map_or(0.0, |j| j.progress.fraction())
    }

    pub(crate) fn queue_scene_load(&mut self, scene_path: PathBuf) {
        self.pending_scene_load = Some(scene_path);
    }

    pub(crate) fn reset_for_scene_change(&mut self) {
        self.scene_generation = self.scene_generation.wrapping_add(1);
        if let Some(job) = self.job.take() {
            job.progress.cancel();
        }
        self.pending_start = false;
        self.pending_apply = None;
        self.pending_clear = false;
        self.pending_scene_load = None;
        self.needs_gpu_clear = true;
        self.phase = GiPhase::Idle;
        self.status.clear();
        self.last_summary = None;
        self.redraw = true;
    }

    pub(crate) fn cancel_for_play(&mut self) {
        let had_job = if let Some(job) = self.job.take() {
            job.progress.cancel();
            true
        } else {
            false
        };
        self.pending_start = false;
        self.pending_apply = None;
        self.pending_clear = false;
        if had_job || matches!(self.phase, GiPhase::Baking | GiPhase::Cancelling) {
            self.phase = GiPhase::Cancelled;
            self.status = "GI bake cancelled for Play Mode.".into();
            self.redraw = true;
        }
    }

    pub(crate) fn take_valid_pending_apply(
        &mut self,
        is_playing: bool,
        current_scene: &Option<PathBuf>,
    ) -> Option<(BakedLightmapAtlas, Option<PathBuf>)> {
        let (apply_gen, atlas, scene_path) = self.pending_apply.take()?;
        if is_playing || apply_gen != self.scene_generation || &scene_path != current_scene {
            return None;
        }
        Some((atlas, scene_path))
    }

    #[cfg(test)]
    pub(crate) fn needs_gpu_clear(&self) -> bool {
        self.needs_gpu_clear
    }

    #[cfg(test)]
    pub(crate) fn set_pending_apply_for_test(
        &mut self,
        generation: u64,
        atlas: BakedLightmapAtlas,
        scene_path: Option<PathBuf>,
    ) {
        self.pending_apply = Some((generation, atlas, scene_path));
    }

    #[cfg(test)]
    pub(crate) fn spawn_test_job(&mut self, scene_path: Option<PathBuf>) -> Arc<BakeProgress> {
        let progress = Arc::new(BakeProgress::new());
        let progress_worker = Arc::clone(&progress);
        let worker = thread::spawn(move || {
            for _ in 0..200 {
                if progress_worker.is_cancelled() {
                    return Err("cancelled".into());
                }
                thread::yield_now();
            }
            Err("cancelled".into())
        });
        self.phase = GiPhase::Baking;
        self.job = Some(GiJob {
            generation: self.scene_generation,
            scene_path,
            progress: Arc::clone(&progress),
            worker,
        });
        progress
    }

    pub(crate) fn shutdown(&mut self) {
        if let Some(job) = self.job.take() {
            job.progress.cancel();
            let _ = job.worker.join();
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(crate) fn command(state: &mut EditorState, _app: &mut App, name: &str) -> bool {
    if name == SECTION {
        if !state.tools.light_folded.remove(SECTION) {
            state.tools.light_folded.insert(SECTION.into());
        }
        return true;
    }
    if let Some((_, _, res)) = RESOLUTIONS.iter().find(|(id, _, _)| *id == name) {
        if !state.tools.lightmap_gi.running() {
            state.tools.lightmap_gi.settings.resolution = *res;
        }
        return true;
    }
    if let Some((_, _, bounces)) = BOUNCES.iter().find(|(id, _, _)| *id == name) {
        if !state.tools.lightmap_gi.running() {
            state.tools.lightmap_gi.settings.bounces = *bounces;
        }
        return true;
    }
    if let Some((_, _, samples)) = SAMPLES.iter().find(|(id, _, _)| *id == name) {
        if !state.tools.lightmap_gi.running() {
            state.tools.lightmap_gi.settings.hemisphere_samples = *samples;
        }
        return true;
    }
    match name {
        MODE_INDIRECT => {
            if !state.tools.lightmap_gi.running() {
                state.tools.lightmap_gi.settings.mode = LightmapBakeMode::IndirectOnly;
            }
        }
        MODE_FULL => {
            if !state.tools.lightmap_gi.running() {
                state.tools.lightmap_gi.settings.mode = LightmapBakeMode::FullBaked;
            }
        }
        DENOISE_TOGGLE => {
            if !state.tools.lightmap_gi.running() {
                state.tools.lightmap_gi.settings.denoise = !state.tools.lightmap_gi.settings.denoise;
            }
        }
        BAKE_BTN => {
            let gi = &mut state.tools.lightmap_gi;
            if !gi.running() && !state.is_playing {
                gi.pending_start = true;
                gi.status = "Preparing GI bake snapshot…".into();
                gi.redraw = true;
            }
        }
        CANCEL_BTN => {
            let gi = &mut state.tools.lightmap_gi;
            if let Some(job) = &gi.job {
                job.progress.cancel();
                gi.phase = GiPhase::Cancelling;
                gi.status = "Cancelling GI bake…".into();
                gi.redraw = true;
            }
        }
        CLEAR_BTN => {
            let gi = &mut state.tools.lightmap_gi;
            if !gi.running() && !state.is_playing {
                gi.pending_clear = true;
                gi.pending_apply = None;
                gi.redraw = true;
            }
        }
        _ => return false,
    }
    true
}

fn snapshot_custom_meshes(world: &mut World, renderer: &SceneRenderer) -> HashMap<u32, (Vec<CookedVertex>, Vec<u32>)> {
    let mut map = HashMap::new();
    let mut query = world.query::<&MeshRenderer>();
    for mr in query.iter(world) {
        if mr.mesh_id <= 5 || map.contains_key(&mr.mesh_id) {
            continue;
        }
        let Some(pick) = renderer.cpu_mesh(mr.mesh_id) else {
            continue;
        };
        let mut normals = vec![Vec3::ZERO; pick.positions.len()];
        for tri in pick.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 < pick.positions.len() && i1 < pick.positions.len() && i2 < pick.positions.len() {
                let p0 = Vec3::from_array(pick.positions[i0]);
                let p1 = Vec3::from_array(pick.positions[i1]);
                let p2 = Vec3::from_array(pick.positions[i2]);
                let n = (p1 - p0).cross(p2 - p0);
                normals[i0] += n;
                normals[i1] += n;
                normals[i2] += n;
            }
        }
        let verts: Vec<CookedVertex> = pick
            .positions
            .iter()
            .enumerate()
            .map(|(i, &pos)| {
                let n = normals[i].normalize_or_zero();
                let normal = if n.length_squared() > 1e-4 { n.to_array() } else { [0.0, 1.0, 0.0] };
                let uv = pick.uvs.get(i).copied().unwrap_or([0.0, 0.0]);
                CookedVertex {
                    position: pos,
                    normal,
                    uv,
                    tangent: [1.0, 0.0, 0.0, 1.0],
                }
            })
            .collect();
        map.insert(mr.mesh_id, (verts, pick.indices.clone()));
    }
    map
}

fn project_scene_path(state: &EditorState) -> Option<PathBuf> {
    state
        .active_scene_path
        .as_deref()
        .filter(|path| crate::scene_document::is_scene_document(path) && path.starts_with(&state.project_root))
        .map(Path::to_path_buf)
}

impl EditorState {
    pub(crate) fn poll_lightmap_gi_bake(&mut self) -> bool {
        let current_scene = project_scene_path(self);
        let gi = &mut self.tools.lightmap_gi;
        if !gi.job.as_ref().is_some_and(|job| job.worker.is_finished()) {
            return false;
        }
        let job = gi.job.take().unwrap();
        if job.generation != gi.scene_generation || self.is_playing || job.scene_path != current_scene {
            job.progress.cancel();
            return true;
        }
        let result = job.worker.join().unwrap_or_else(|_| Err("GI bake worker stopped unexpectedly.".into()));
        match result {
            Ok(atlas) => {
                let summary = format!(
                    "{}px · {} slice(s) · {} meshes",
                    atlas.resolution,
                    atlas.slices_rgba16f.len(),
                    atlas.entities.len()
                );
                gi.phase = GiPhase::Succeeded;
                gi.status = format!("Baked: {summary}");
                gi.last_summary = Some(summary.clone());
                gi.pending_apply = Some((job.generation, atlas, job.scene_path));
                gi.redraw = true;
                self.log("INFO", format!("Baked GI lightmaps ({summary})"));
            }
            Err(err) if job.progress.is_cancelled() || err.contains("cancelled") => {
                gi.phase = GiPhase::Cancelled;
                gi.status = "GI bake cancelled.".into();
                gi.redraw = true;
                self.log("INFO", "Cancelled GI lightmap bake");
            }
            Err(err) => {
                gi.phase = GiPhase::Failed;
                gi.status = "GI bake failed. See Console.".into();
                gi.redraw = true;
                self.log("ERR", format!("GI lightmap bake failed: {err}"));
            }
        }
        true
    }

    pub(crate) fn sync_lightmap_gi(&mut self, app: &mut App, renderer: &mut SceneRenderer) {
        self.poll_lightmap_gi_bake();

        if std::mem::take(&mut self.tools.lightmap_gi.needs_gpu_clear) {
            renderer.clear_lightmap_atlas();
        }

        if let Some(scene_path) = self.tools.lightmap_gi.pending_scene_load.take() {
            renderer.clear_lightmap_atlas();
            match load_lightmap_sidecar(&scene_path) {
                Ok(Some(atlas)) => {
                    let meshes = snapshot_custom_meshes(&mut app.world, renderer);
                    let applied = apply_baked_lightmap_atlas(&mut app.world, renderer, &atlas, &|id| {
                        meshes.get(&id).cloned()
                    });
                    let summary = format!(
                        "{}px · {} slice(s) · {} applied",
                        atlas.resolution,
                        atlas.slices_rgba16f.len(),
                        applied
                    );
                    let gi = &mut self.tools.lightmap_gi;
                    gi.last_summary = Some(summary.clone());
                    gi.status = format!("Loaded: {summary}");
                    gi.phase = GiPhase::Succeeded;
                    gi.redraw = true;
                    self.log("INFO", format!("Loaded baked GI lightmaps ({summary})"));
                }
                Ok(None) => {
                    let gi = &mut self.tools.lightmap_gi;
                    gi.phase = GiPhase::Idle;
                    gi.last_summary = None;
                    gi.status = "No baked GI lightmaps.".into();
                    gi.redraw = true;
                }
                Err(err) => {
                    let gi = &mut self.tools.lightmap_gi;
                    gi.phase = GiPhase::Failed;
                    gi.last_summary = None;
                    gi.status = format!("Failed to load GI sidecar: {err}");
                    gi.redraw = true;
                    self.log("WARN", format!("Failed to load GI lightmap sidecar: {err}"));
                }
            }
        }

        if !self.is_playing && std::mem::take(&mut self.tools.lightmap_gi.pending_clear) {
            clear_baked_lightmaps_from_world(&mut app.world, renderer);
            if let Some(scene_path) = project_scene_path(self)
                && let Err(err) = clear_lightmap_sidecar(&scene_path)
            {
                self.log("WARN", format!("Failed to remove GI lightmap sidecar: {err}"));
            }
            self.tools.lightmap_gi.phase = GiPhase::Idle;
            self.tools.lightmap_gi.last_summary = None;
            self.tools.lightmap_gi.status = "Cleared baked GI lightmaps.".into();
            self.log("INFO", "Cleared baked GI lightmaps");
        }

        if !self.is_playing
            && std::mem::take(&mut self.tools.lightmap_gi.pending_start)
            && !self.tools.lightmap_gi.running()
        {
            let env = crate::preview_lighting::viewport_environment(self);
            let meshes = snapshot_custom_meshes(&mut app.world, renderer);
            let input = build_bake_scene_input(&mut app.world, &env, &|id| meshes.get(&id).cloned());
            let settings = self.tools.lightmap_gi.settings.clone();
            let scene_path = project_scene_path(self);
            let generation = self.tools.lightmap_gi.scene_generation;
            let progress = Arc::new(BakeProgress::new());
            let progress_worker = Arc::clone(&progress);
            match thread::Builder::new()
                .name("lightmap-gi-bake".into())
                .stack_size(8 * 1024 * 1024)
                .spawn(move || bake_scene_lightmaps(&input, &settings, Some(&progress_worker)))
            {
                Ok(worker) => {
                    let gi = &mut self.tools.lightmap_gi;
                    gi.phase = GiPhase::Baking;
                    gi.status = "Baking GI lightmaps…".into();
                    gi.job = Some(GiJob { generation, scene_path, progress, worker });
                    gi.redraw = true;
                }
                Err(err) => {
                    let gi = &mut self.tools.lightmap_gi;
                    gi.phase = GiPhase::Failed;
                    gi.status = "Failed to start GI bake thread.".into();
                    gi.redraw = true;
                    self.log("ERR", format!("Could not start GI bake thread: {err}"));
                }
            }
        }

        let current_scene = project_scene_path(self);
        if let Some((atlas, scene_path)) =
            self.tools.lightmap_gi.take_valid_pending_apply(self.is_playing, &current_scene)
        {
            if let Some(scene_path) = scene_path
                && scene_path.starts_with(&self.project_root)
            {
                if let Err(err) = save_lightmap_sidecar(&scene_path, &atlas) {
                    self.log("ERR", format!("Failed to save GI lightmap sidecar: {err}"));
                }
            }
            let meshes = snapshot_custom_meshes(&mut app.world, renderer);
            let applied = apply_baked_lightmap_atlas(&mut app.world, renderer, &atlas, &|id| {
                meshes.get(&id).cloned()
            });
            let summary = format!(
                "{}px · {} slice(s) · {} applied",
                atlas.resolution,
                atlas.slices_rgba16f.len(),
                applied
            );
            self.tools.lightmap_gi.last_summary = Some(summary.clone());
            self.tools.lightmap_gi.status = format!("Baked: {summary}");
        }
    }
}

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let open = !state.tools.light_folded.contains(SECTION);
    component_header(
        tree,
        state,
        parent,
        SECTION,
        Some((ic::SUN, pk::IC_LIGHT)),
        "Baked GI Lightmaps",
        open,
        None,
    );
    if !open {
        return;
    }
    let gi = &state.tools.lightmap_gi;
    let editable = !gi.running() && !state.is_playing;
    let body = section_body(tree, "LightGiBody");
    tree.add_child(parent, body);

    let (_, res_row) = property_rows(tree, body, "LightGiResRow", "Resolution", 114.0, 4.0);
    for (id, label, res) in RESOLUTIONS {
        let btn = button(tree, state, id, label, editable, gi.settings.resolution == res);
        let style = tree.get(btn).unwrap().style;
        tree.set_style(btn, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
        tree.add_child(res_row, btn);
    }

    let (_, b_row) = property_rows(tree, body, "LightGiBouncesRow", "Bounces", 114.0, 4.0);
    for (id, label, bounces) in BOUNCES {
        let btn = button(tree, state, id, label, editable, gi.settings.bounces == bounces);
        let style = tree.get(btn).unwrap().style;
        tree.set_style(btn, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
        tree.add_child(b_row, btn);
    }

    let (_, s_row) = property_rows(tree, body, "LightGiSamplesRow", "Samples", 114.0, 4.0);
    for (id, label, samples) in SAMPLES {
        let btn = button(tree, state, id, label, editable, gi.settings.hemisphere_samples == samples);
        let style = tree.get(btn).unwrap().style;
        tree.set_style(btn, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
        tree.add_child(s_row, btn);
    }

    let (_, m_row) = property_rows(tree, body, "LightGiModeRow", "Mode", 114.0, 4.0);
    for (id, label, mode) in [
        (MODE_INDIRECT, "IndirectOnly", LightmapBakeMode::IndirectOnly),
        (MODE_FULL, "FullBaked", LightmapBakeMode::FullBaked),
    ] {
        let btn = button(tree, state, id, label, editable, gi.settings.mode == mode);
        let style = tree.get(btn).unwrap().style;
        tree.set_style(btn, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
        tree.add_child(m_row, btn);
    }

    checkbox_row(tree, body, DENOISE_TOGGLE, "Denoise", gi.settings.denoise);

    let act_row = kit::row(tree, "LightGiActionRow", 26.0, 6.0, [0.0; 2]);
    tree.add_child(body, act_row);
    let primary = if gi.running() {
        button(tree, state, CANCEL_BTN, "Cancel", gi.phase == GiPhase::Baking, false)
    } else {
        button(tree, state, BAKE_BTN, "Bake GI Lightmaps", editable, true)
    };
    let clear = button(tree, state, CLEAR_BTN, "Clear Lightmaps", editable, false);
    tree.add_child(act_row, primary);
    tree.add_child(act_row, clear);

    let status_text = if gi.running() {
        format!("{} ({:.0}%)", gi.status, gi.progress_fraction() * 100.0)
    } else {
        gi.status.clone()
    };
    let color = if gi.phase == GiPhase::Failed { pk::ERR } else { pk::MUTED };
    let status = kit::text(tree, "LightGiStatus", &status_text, 11.0, color, FontKind::Sans, None);
    tree.add_child(body, status);
}

fn button(tree: &mut UiTree, state: &EditorState, id: &str, label: &str, enabled: bool, active: bool) -> UiNodeId {
    let id = kit::text_btn(
        tree,
        state,
        id,
        None,
        label,
        false,
        22.0,
        true,
        enabled && active,
        if !enabled {
            pk::MUTED
        } else if active {
            pk::PINK
        } else {
            pk::TEXT
        },
    );
    if !enabled {
        let style = tree.get(id).unwrap().style;
        tree.set_style(id, UiStyle { hit_test_transparent: true, fill_color: pk::INPUT, ..style });
    }
    id
}
