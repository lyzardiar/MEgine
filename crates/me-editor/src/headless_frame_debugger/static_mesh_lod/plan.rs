use super::{Result, require};
use crate::tool_state::frame_debugger_actions::Target;
use me_render::ShadowCastingMode;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize)]
pub(super) struct Plan {
    schema_version: u32,
    #[serde(default)]
    pub presentation: bool,
    #[serde(alias = "frames")]
    pub samples: Vec<Sample>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
pub(super) enum View {
    #[serde(alias = "scene", alias = "SceneView")]
    Scene,
    #[serde(alias = "game", alias = "GameView")]
    Game,
}

impl View {
    pub fn target(self) -> Target { match self { Self::Scene => Target::Scene, Self::Game => Target::Game } }
    pub fn debug_target(self) -> me_render::FrameDebugTarget {
        match self { Self::Scene => me_render::FrameDebugTarget::SceneView, Self::Game => me_render::FrameDebugTarget::GameView }
    }
    pub fn name(self) -> &'static str { match self { Self::Scene => "Scene", Self::Game => "Game" } }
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
    pub fn path(self) -> &'static str {
        use super::fixture::*;
        match self { Self::Counting => COUNT_SOURCE, Self::ReopenedRon => COUNT_RON, Self::ReopenedBin => COUNT_BIN,
            Self::LegacyRon => LEGACY_RON, Self::LegacyBin => LEGACY_BIN }
    }
    pub fn legacy(self) -> bool { matches!(self, Self::LegacyRon | Self::LegacyBin) }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Sample {
    pub case: String,
    pub frame: u32,
    pub target: View,
    pub depth: Option<f64>,
    pub half_height: Option<f64>,
    pub viewport: [u32; 2],
    #[serde(default, alias = "scene")]
    pub archive: Archive,
    pub sequence: Option<String>,
    #[serde(default)]
    pub reset: bool,
    #[serde(default)]
    pub changes: Changes,
    pub group_translation: Option<[f32; 3]>,
    pub scale: Option<[f32; 3]>,
    pub replay_camera: Option<ReplayCamera>,
    #[serde(default, alias = "expect", skip_serializing)]
    expected: Expected,
    #[serde(flatten, skip_serializing)]
    inline_expected: Expected,
}

impl Sample {
    pub fn key(&self) -> (&str, u32, Archive, Option<&str>) { (&self.case, self.frame, self.archive, self.sequence.as_deref()) }

    pub fn expected(&self) -> Expected {
        let a = &self.expected;
        let b = &self.inline_expected;
        Expected { coverage: a.coverage.or(b.coverage), level: a.level.or(b.level), requested_level: a.requested_level.or(b.requested_level),
            forward_triangles: a.forward_triangles.or(b.forward_triangles), main_shadow_triangles: a.main_shadow_triangles.or(b.main_shadow_triangles),
            local_shadow_triangles: a.local_shadow_triangles.or(b.local_shadow_triangles), status: a.status.clone().or_else(|| b.status.clone()),
            two_sided: a.two_sided || b.two_sided, color_visible: a.color_visible.or(b.color_visible), cast_shadows: a.cast_shadows.or(b.cast_shadows),
            unavailable: a.unavailable.clone().or_else(|| b.unavailable.clone()) }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub(super) struct ReplayCamera { pub target: View, pub depth: f64, pub half_height: Option<f64> }

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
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

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MemberChange {
    pub level: usize,
    #[serde(alias = "loaded", alias = "mesh_available")]
    pub resident: Option<bool>,
    pub enabled: Option<bool>,
    pub cast_shadows: Option<CastShadows>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub(super) enum CastShadows { Off, On, TwoSided, ShadowsOnly }

impl From<CastShadows> for ShadowCastingMode {
    fn from(value: CastShadows) -> Self {
        match value { CastShadows::Off => Self::Off, CastShadows::On => Self::On,
            CastShadows::TwoSided => Self::TwoSided, CastShadows::ShadowsOnly => Self::ShadowsOnly }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Expected {
    pub coverage: Option<f64>,
    pub requested_level: Option<usize>,
    #[serde(alias = "effective_level")]
    pub level: Option<usize>,
    pub forward_triangles: Option<u64>,
    pub main_shadow_triangles: Option<u64>,
    pub local_shadow_triangles: Option<u64>,
    pub status: Option<String>,
    pub color_visible: Option<bool>,
    pub cast_shadows: Option<CastShadows>,
    pub unavailable: Option<BTreeMap<usize, String>>,
    #[serde(default, alias = "two_sided_shadow")]
    pub two_sided: bool,
}

impl Plan {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let plan: Self = serde_json::from_slice(bytes)?;
        require(plan.schema_version == 1, "LOD plan requires schema_version 1")?;
        require(!plan.samples.is_empty(), "LOD plan has no samples")?;
        let mut seen = HashSet::new();
        for sample in &plan.samples {
            require(matches!(sample.case.as_str(), "LD-01" | "LD-02" | "LD-03" | "LD-04" | "LD-05" | "LD-06" | "LD-07"), "invalid LOD case identifier")?;
            require(seen.insert((sample.key(), sample.target)), format!("duplicate sample: {} frame {} {:?}", sample.case, sample.frame, sample.target))?;
            require(sample.archive.legacy() || sample.depth.is_some(), "counting sample requires camera depth")?;
            check_camera(sample.target, sample.depth, sample.half_height)?;
            require(sample.viewport.iter().all(|&axis| axis == 0 || axis >= 64), "viewport axes must be zero or at least 64 pixels")?;
            let expected = sample.expected();
            require(expected.requested_level.into_iter().chain(expected.level).all(|level| level < 3)
                && sample.changes.members.iter().all(|change| change.level < 3), "invalid level in LOD plan")?;
            if sample.archive.legacy() {
                require(sample.case == "LD-07" && !sample.viewport.contains(&0), "legacy archives require a visible LD-07 viewport")?;
            } else if !sample.viewport.contains(&0) {
                require(expected.coverage.is_some_and(|coverage| (0.0..=1.0).contains(&coverage))
                    && expected.forward_triangles.is_some() && expected.main_shadow_triangles.is_some(), "visible LOD sample requires coverage and triangle expectations")?;
            } else {
                require(expected.coverage.is_none() && expected.level.is_none() && expected.requested_level.is_none()
                    && [expected.forward_triangles, expected.main_shadow_triangles, expected.local_shadow_triangles].into_iter().flatten().all(|count| count == 0),
                    "suspended LOD sample must expect zero draws and no selection")?;
            }
            if let Some(camera) = sample.replay_camera {
                check_camera(camera.target, Some(camera.depth), camera.half_height)?;
                require(sample.case == "LD-06" && camera.target != sample.target && expected.level == Some(1)
                    && expected.forward_triangles == Some(48), "retained LD-06 frame requires visible LOD1 and a different replay target")?;
            }
        }
        let mut frames = HashSet::new();
        for frame in plan.frames() {
            require(frames.insert(frame[0].key()), "samples in a frame must be contiguous")?;
        }
        Ok(plan)
    }

    pub fn frames(&self) -> impl Iterator<Item = &[Sample]> {
        self.samples.chunk_by(|a, b| a.key() == b.key())
    }
}

fn check_camera(target: View, depth: Option<f64>, half_height: Option<f64>) -> Result {
    require(depth.is_none_or(|depth| (depth as f32).is_finite() && depth as f32 > 0.0)
        && half_height.is_none_or(|height| (height as f32).is_finite() && height >= 0.5)
        && (target != View::Scene || depth.is_none() || half_height.is_some()), "invalid camera depth or half_height")
}
