//! Pipeline render state stored optionally in a surface graph header.
use serde::{Deserialize, Serialize};

pub const QUEUE_BACKGROUND: i32 = 1000;
pub const QUEUE_GEOMETRY: i32 = 2000;
pub const QUEUE_ALPHA_TEST: i32 = 2450;
pub const QUEUE_TRANSPARENT: i32 = 3000;
pub const QUEUE_OVERLAY: i32 = 4000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlendMode {
    #[default]
    Opaque,
    AlphaBlend,
    Additive,
    Multiply,
    Premultiplied,
}

impl BlendMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Opaque => "Opaque",
            Self::AlphaBlend => "AlphaBlend",
            Self::Additive => "Additive",
            Self::Multiply => "Multiply",
            Self::Premultiplied => "Premultiplied",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Opaque => Self::AlphaBlend,
            Self::AlphaBlend => Self::Additive,
            Self::Additive => Self::Multiply,
            Self::Multiply => Self::Premultiplied,
            Self::Premultiplied => Self::Opaque,
        }
    }

    pub fn is_transparent(self) -> bool {
        self != Self::Opaque
    }

    pub fn tag(self) -> u8 {
        match self {
            Self::Opaque => 0,
            Self::AlphaBlend => 1,
            Self::Additive => 2,
            Self::Multiply => 3,
            Self::Premultiplied => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CullMode {
    #[default]
    Back,
    Front,
    None,
}

impl CullMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Back => "Back",
            Self::Front => "Front",
            Self::None => "None",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Back => Self::Front,
            Self::Front => Self::None,
            Self::None => Self::Back,
        }
    }

    pub fn tag(self) -> u8 {
        match self {
            Self::Back => 0,
            Self::Front => 1,
            Self::None => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DepthCompare {
    #[default]
    Less,
    LessEqual,
    Equal,
    Greater,
    GreaterEqual,
    NotEqual,
    Always,
    Never,
}

impl DepthCompare {
    pub fn label(self) -> &'static str {
        match self {
            Self::Less => "Less",
            Self::LessEqual => "LessEqual",
            Self::Equal => "Equal",
            Self::Greater => "Greater",
            Self::GreaterEqual => "GreaterEqual",
            Self::NotEqual => "NotEqual",
            Self::Always => "Always",
            Self::Never => "Never",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Less => Self::LessEqual,
            Self::LessEqual => Self::Equal,
            Self::Equal => Self::Greater,
            Self::Greater => Self::GreaterEqual,
            Self::GreaterEqual => Self::NotEqual,
            Self::NotEqual => Self::Always,
            Self::Always => Self::Never,
            Self::Never => Self::Less,
        }
    }

    pub fn tag(self) -> u8 {
        match self {
            Self::Less => 0,
            Self::LessEqual => 1,
            Self::Equal => 2,
            Self::Greater => 3,
            Self::GreaterEqual => 4,
            Self::NotEqual => 5,
            Self::Always => 6,
            Self::Never => 7,
        }
    }
}

fn default_depth_write() -> bool {
    true
}

fn default_render_queue() -> i32 {
    QUEUE_GEOMETRY
}

fn default_color_write_mask() -> u8 {
    0xF
}

fn is_default_depth_compare(v: &DepthCompare) -> bool {
    *v == DepthCompare::Less
}

fn is_default_render_queue(v: &i32) -> bool {
    *v == QUEUE_GEOMETRY
}

fn is_default_color_write_mask(v: &u8) -> bool {
    *v == 0xF
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderState {
    #[serde(default)]
    pub blend: BlendMode,
    #[serde(default)]
    pub cull: CullMode,
    #[serde(default = "default_depth_write")]
    pub depth_write: bool,
    #[serde(default)]
    pub alpha_cutoff: f32,
    #[serde(default, skip_serializing_if = "is_default_depth_compare")]
    pub depth_compare: DepthCompare,
    #[serde(default = "default_render_queue", skip_serializing_if = "is_default_render_queue")]
    pub render_queue: i32,
    #[serde(default = "default_color_write_mask", skip_serializing_if = "is_default_color_write_mask")]
    pub color_write_mask: u8,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub depth_bias: i32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub slope_scale_bias: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
}

impl Default for RenderState {
    fn default() -> Self {
        Self {
            blend: BlendMode::Opaque,
            cull: CullMode::Back,
            depth_write: true,
            alpha_cutoff: 0.0,
            depth_compare: DepthCompare::Less,
            render_queue: QUEUE_GEOMETRY,
            color_write_mask: 0xF,
            depth_bias: 0,
            slope_scale_bias: 0.0,
            keywords: Vec::new(),
        }
    }
}

impl RenderState {
    pub fn is_default(&self) -> bool {
        self.blend == BlendMode::Opaque
            && self.cull == CullMode::Back
            && self.depth_write
            && self.alpha_cutoff == 0.0
            && !self.has_v4_fields()
    }

    /// Whether every field participating in `pipeline_hash_bytes()` is at its default value.
    pub fn is_default_pipeline_state(&self) -> bool {
        self.blend == BlendMode::Opaque
            && self.cull == CullMode::Back
            && self.depth_write
            && self.depth_compare == DepthCompare::Less
            && self.color_write_mask == 0xF
            && self.depth_bias == 0
            && self.slope_scale_bias == 0.0
    }

    pub fn has_v4_fields(&self) -> bool {
        self.blend == BlendMode::Premultiplied
            || self.depth_compare != DepthCompare::Less
            || self.render_queue != QUEUE_GEOMETRY
            || self.color_write_mask != 0xF
            || self.depth_bias != 0
            || self.slope_scale_bias != 0.0
            || !self.keywords.is_empty()
    }

    pub fn normalized(&self) -> Self {
        let alpha_cutoff = if self.alpha_cutoff == 0.0 { 0.0 } else { self.alpha_cutoff };
        let slope_scale_bias = if self.slope_scale_bias == 0.0 { 0.0 } else { self.slope_scale_bias };
        let mut keywords = self.keywords.clone();
        keywords.sort();
        keywords.dedup();
        Self { alpha_cutoff, slope_scale_bias, keywords, ..self.clone() }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.alpha_cutoff.is_finite() || !(0.0..=1.0).contains(&self.alpha_cutoff) {
            return Err(format!(
                "Invalid surface shader alpha cutoff {}: expected a finite value in 0.0..=1.0.",
                self.alpha_cutoff
            ));
        }
        if !self.slope_scale_bias.is_finite() {
            return Err(format!("Invalid surface shader slope_scale_bias {}.", self.slope_scale_bias));
        }
        if self.color_write_mask > 0xF {
            return Err(format!(
                "Invalid surface shader color_write_mask 0x{:x}: expected 0x0..=0xF.",
                self.color_write_mask
            ));
        }
        for kw in &self.keywords {
            let trimmed = kw.trim();
            if trimmed.is_empty() || trimmed.len() > 64 || trimmed.chars().any(char::is_control) {
                return Err(format!("Invalid surface shader keyword '{kw}'."));
            }
        }
        Ok(())
    }

    /// Canonical byte representation for full asset/program cache keys (includes `alpha_cutoff`).
    pub fn hash_bytes(&self) -> Vec<u8> {
        let state = self.normalized();
        let cutoff = state.alpha_cutoff.to_le_bytes();
        let mut out = vec![
            state.blend.tag(),
            state.cull.tag(),
            u8::from(state.depth_write),
            cutoff[0],
            cutoff[1],
            cutoff[2],
            cutoff[3],
        ];
        if state.has_v4_fields() {
            out.push(state.depth_compare.tag());
            out.extend_from_slice(&state.render_queue.to_le_bytes());
            out.push(state.color_write_mask);
            out.extend_from_slice(&state.depth_bias.to_le_bytes());
            out.extend_from_slice(&state.slope_scale_bias.to_le_bytes());
            out.extend_from_slice(&(state.keywords.len() as u32).to_le_bytes());
            for kw in &state.keywords {
                out.extend_from_slice(&(kw.len() as u32).to_le_bytes());
                out.extend_from_slice(kw.as_bytes());
            }
        }
        out
    }

    /// Real GPU PSO state hash bytes. Explicitly excludes `alpha_cutoff`, `render_queue`, and `keywords`.
    pub fn pipeline_hash_bytes(&self) -> [u8; 16] {
        let slope = if self.slope_scale_bias == 0.0 { 0.0 } else { self.slope_scale_bias };
        let bias = self.depth_bias.to_le_bytes();
        let slope_b = slope.to_le_bytes();
        [
            self.blend.tag(),
            self.cull.tag(),
            u8::from(self.depth_write),
            self.depth_compare.tag(),
            self.color_write_mask & 0xF,
            bias[0], bias[1], bias[2], bias[3],
            slope_b[0], slope_b[1], slope_b[2], slope_b[3],
            0, 0, 0,
        ]
    }
}
