use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

#[derive(Deserialize)]
pub(super) struct Plan {
    pub schema_version: u32,
    #[serde(alias = "manifest", alias = "project_manifest_path")]
    project_manifest: Option<PathBuf>,
    #[serde(alias = "samples")]
    pub frames: Vec<Frame>,
}

impl Plan {
    pub fn manifest(&self, path: &Path, project: &Path) -> PathBuf {
        if let Some(manifest) = &self.project_manifest { return relative_to(path, manifest); }
        let parent = path.parent().unwrap_or(Path::new("."));
        let name = "project-manifest.json";
        [parent.join(name), parent.join("lod-editor").join(name), project.join(name), project.join("..").join(name)]
            .into_iter().find(|candidate| candidate.is_file()).unwrap_or_else(|| parent.join(name))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub(super) enum Target {
    #[serde(alias = "game", alias = "GameView")]
    Game,
    #[serde(alias = "scene", alias = "SceneView")]
    Scene,
}

impl Target {
    pub fn debug_view(self) -> me_render::frame_debugger::FrameDebugTarget {
        use me_render::frame_debugger::FrameDebugTarget;
        match self { Self::Game => FrameDebugTarget::GameView, Self::Scene => FrameDebugTarget::SceneView }
    }

    pub fn label(self) -> &'static str { match self { Self::Game => "game", Self::Scene => "scene" } }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Archive {
    #[default]
    #[serde(alias = "count", alias = "counting_scene")]
    Counting,
    #[serde(alias = "new_ron", alias = "ron")]
    ReopenedRon,
    #[serde(alias = "new_bin", alias = "bin")]
    ReopenedBin,
    #[serde(alias = "old_ron")]
    LegacyRon,
    #[serde(alias = "old_bin")]
    LegacyBin,
}

impl Archive {
    pub fn legacy(self) -> bool { matches!(self, Self::LegacyRon | Self::LegacyBin) }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Frame {
    pub case: String,
    pub frame: u32,
    pub target: Target,
    #[serde(default, alias = "scene")]
    pub archive: Archive,
    #[serde(default)]
    pub sequence: Option<String>,
    #[serde(default)]
    pub reset: bool,
    pub depth: Option<f64>,
    pub half_height: Option<f64>,
    pub viewport: [u32; 2],
    #[serde(default)]
    pub changes: Changes,
    pub scale: Option<[f32; 3]>,
    pub group_translation: Option<[f32; 3]>,
    #[serde(default, alias = "freeze_each_target")]
    pub freeze: bool,
    pub replay_camera: Option<ReplayCamera>,
    #[serde(default, alias = "expect")]
    pub expected: Expected,
    #[serde(flatten)]
    pub inline_expected: Expected,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Changes {
    #[serde(alias = "translation")]
    pub group_translation: Option<[f32; 3]>,
    pub scale: Option<[f32; 3]>,
    pub rotation: Option<[f32; 4]>,
    #[serde(default)]
    pub members: Vec<MemberChange>,
    pub local_light: Option<bool>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MemberChange {
    pub level: usize,
    #[serde(alias = "loaded", alias = "mesh_available")]
    pub resident: Option<bool>,
    pub enabled: Option<bool>,
    pub cast_shadows: Option<ShadowMode>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub(super) enum ShadowMode { Off, On, TwoSided, ShadowsOnly }

impl ShadowMode {
    pub fn mode(self) -> me_render::ShadowCastingMode {
        use me_render::ShadowCastingMode;
        match self { Self::Off => ShadowCastingMode::Off, Self::On => ShadowCastingMode::On,
            Self::TwoSided => ShadowCastingMode::TwoSided, Self::ShadowsOnly => ShadowCastingMode::ShadowsOnly }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct ReplayCamera {
    pub target: Target,
    pub depth: f64,
    pub half_height: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Expected {
    pub coverage: Option<f64>,
    #[serde(alias = "effective_level")]
    pub level: Option<usize>,
    pub requested_level: Option<usize>,
    pub forward_triangles: Option<u64>,
    pub main_shadow_triangles: Option<u64>,
    pub local_shadow_triangles: Option<u64>,
    pub status: Option<String>,
    pub unavailable: Option<BTreeMap<usize, String>>,
    pub color_visible: Option<bool>,
    pub cast_shadows: Option<ShadowMode>,
    #[serde(default, alias = "two_sided_shadow")]
    pub two_sided: bool,
}

impl Frame {
    pub fn expected(&self) -> Expected {
        let a = &self.expected;
        let b = &self.inline_expected;
        Expected { coverage: a.coverage.or(b.coverage), level: a.level.or(b.level), requested_level: a.requested_level.or(b.requested_level),
            forward_triangles: a.forward_triangles.or(b.forward_triangles), main_shadow_triangles: a.main_shadow_triangles.or(b.main_shadow_triangles),
            local_shadow_triangles: a.local_shadow_triangles.or(b.local_shadow_triangles), status: a.status.clone().or_else(|| b.status.clone()),
            unavailable: a.unavailable.clone().or_else(|| b.unavailable.clone()), color_visible: a.color_visible.or(b.color_visible),
            cast_shadows: a.cast_shadows.or(b.cast_shadows),
            two_sided: a.two_sided || b.two_sided }
    }

    pub fn check(&self) -> Result<(), String> {
        if !matches!(self.case.as_str(), "LD-01" | "LD-02" | "LD-03" | "LD-04" | "LD-05" | "LD-06" | "LD-07") {
            return Err(format!("unknown LOD case {:?}", self.case));
        }
        if self.archive.legacy() && self.case != "LD-07" { return Err("legacy archives belong to LD-07".into()); }
        if !self.archive.legacy() && self.depth.is_none() { return Err("LOD sample requires depth".into()); }
        if self.archive.legacy() && self.viewport.contains(&0) { return Err("legacy archive requires a visible viewport".into()); }
        if self.depth.is_some_and(|depth| !positive_camera_value(depth))
            || self.half_height.is_some_and(|height| !positive_camera_value(height))
            || (self.target == Target::Scene && self.depth.is_some() && self.half_height.is_none())
        { return Err("invalid LOD camera depth or orthographic half height".into()); }
        let expected = self.expected();
        if !self.archive.legacy() && !self.viewport.contains(&0)
            && (expected.coverage.is_none_or(|coverage| !(0.0..=1.0).contains(&coverage)) || expected.forward_triangles.is_none() || expected.main_shadow_triangles.is_none())
        {
            return Err("visible LOD sample requires coverage and triangle expectations".into());
        }
        if let Some(camera) = self.replay_camera {
            if self.case != "LD-06" || camera.target == self.target || expected.level != Some(1) || expected.forward_triangles != Some(48)
                || !positive_camera_value(camera.depth) || camera.half_height.is_some_and(|height| !positive_camera_value(height))
                || (camera.target == Target::Scene && camera.half_height.is_none())
            { return Err("frozen replay requires a visible LD-06 LOD1, with a different valid live target".into()); }
        }
        Ok(())
    }
}

fn positive_camera_value(value: f64) -> bool { (value as f32).is_finite() && (value as f32) > 0.0 }

#[derive(Deserialize)]
pub(super) struct Manifest {
    pub schema_version: u32,
    #[serde(default, alias = "project_root")]
    pub project: Option<PathBuf>,
    #[serde(alias = "counting", alias = "count_scene")]
    pub counting_scene: PathBuf,
    #[serde(alias = "new_ron", alias = "new_scene_ron")]
    pub reopened_ron: Option<PathBuf>,
    #[serde(alias = "new_bin", alias = "new_scene_bin")]
    pub reopened_bin: Option<PathBuf>,
    pub legacy_project: Option<PathBuf>,
    pub legacy_ron: Option<PathBuf>,
    pub legacy_bin: Option<PathBuf>,
    #[serde(default)]
    pub archives: Vec<ArchiveFile>,
    #[serde(default = "group_id", alias = "group_stable_id")]
    pub group: u64,
    #[serde(default, alias = "camera_stable_id")]
    pub camera: Option<u64>,
    #[serde(default = "members", alias = "meshes")]
    pub members: Vec<Member>,
}

fn group_id() -> u64 { 10 }

fn members() -> Vec<Member> {
    (0..3).map(|level| Member { stable_id: 11 + level, mesh: format!("assets/meshes/CubeLOD{level}.glb").into(), mesh_id: None, index_count: None, index_sha256: None }).collect()
}

#[derive(Deserialize)]
pub(super) struct Member {
    #[serde(alias = "member_stable_id", alias = "entity_id")]
    pub stable_id: u64,
    #[serde(alias = "path", alias = "mesh_path")]
    pub mesh: PathBuf,
    pub mesh_id: Option<u32>,
    pub index_count: Option<usize>,
    pub index_sha256: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct ArchiveFile {
    pub path: PathBuf,
    pub blake3: String,
}

pub(super) fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let data = fs::read(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    serde_json::from_slice(&data).map_err(|error| format!("decode {}: {error}", path.display()))
}

pub(super) fn relative_to(file: &Path, input: &Path) -> PathBuf {
    let relative = file.parent().unwrap_or(Path::new(".")).join(input);
    if relative.exists() || !input.exists() { relative } else { input.to_owned() }
}
