//! Pipeline render state stored optionally in a surface graph header.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlendMode {
    #[default]
    Opaque,
    AlphaBlend,
    Additive,
    Multiply,
}

impl BlendMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Opaque => "Opaque",
            Self::AlphaBlend => "AlphaBlend",
            Self::Additive => "Additive",
            Self::Multiply => "Multiply",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Opaque => Self::AlphaBlend,
            Self::AlphaBlend => Self::Additive,
            Self::Additive => Self::Multiply,
            Self::Multiply => Self::Opaque,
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

fn default_depth_write() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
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
}

impl Default for RenderState {
    fn default() -> Self {
        Self {
            blend: BlendMode::Opaque,
            cull: CullMode::Back,
            depth_write: true,
            alpha_cutoff: 0.0,
        }
    }
}

impl RenderState {
    pub fn is_default(&self) -> bool {
        self.blend == BlendMode::Opaque
            && self.cull == CullMode::Back
            && self.depth_write
            && self.alpha_cutoff == 0.0
    }

    pub fn normalized(self) -> Self {
        let alpha_cutoff = if self.alpha_cutoff == 0.0 { 0.0 } else { self.alpha_cutoff };
        Self { alpha_cutoff, ..self }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.alpha_cutoff.is_finite() || !(0.0..=1.0).contains(&self.alpha_cutoff) {
            return Err(format!(
                "Invalid surface shader alpha cutoff {}: expected a finite value in 0.0..=1.0.",
                self.alpha_cutoff
            ));
        }
        Ok(())
    }

    /// Canonical byte representation for pipeline cache keys.
    pub fn hash_bytes(&self) -> [u8; 7] {
        let state = self.normalized();
        let cutoff = state.alpha_cutoff.to_le_bytes();
        [
            state.blend.tag(),
            state.cull.tag(),
            u8::from(state.depth_write),
            cutoff[0],
            cutoff[1],
            cutoff[2],
            cutoff[3],
        ]
    }
}
