//! Pure CanvasGroup normalization and inheritance.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasGroupSpec {
    pub alpha: f32,
    pub interactable: bool,
    pub blocks_raycasts: bool,
    pub ignore_parent_groups: bool,
}

impl Default for CanvasGroupSpec {
    fn default() -> Self {
        Self { alpha: 1.0, interactable: true, blocks_raycasts: true, ignore_parent_groups: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveCanvasGroup {
    pub effective_alpha: f32,
    pub effective_interactable: bool,
    pub effective_blocks_raycasts: bool,
}

impl EffectiveCanvasGroup {
    pub const IDENTITY: Self = Self { effective_alpha: 1.0, effective_interactable: true, effective_blocks_raycasts: true };
}

impl Default for EffectiveCanvasGroup {
    fn default() -> Self { Self::IDENTITY }
}

pub fn normalize_group_alpha(alpha: f32) -> f32 {
    if alpha.is_nan() { 1.0 } else if alpha <= 0.0 { 0.0 } else { alpha.min(1.0) }
}

pub fn resolve_effective_group(parent: EffectiveCanvasGroup, local: Option<CanvasGroupSpec>) -> EffectiveCanvasGroup {
    let Some(local) = local else { return parent };
    let parent = if local.ignore_parent_groups { EffectiveCanvasGroup::IDENTITY } else { parent };
    EffectiveCanvasGroup {
        effective_alpha: normalize_group_alpha(parent.effective_alpha * normalize_group_alpha(local.alpha)),
        effective_interactable: parent.effective_interactable && local.interactable,
        effective_blocks_raycasts: parent.effective_blocks_raycasts && local.blocks_raycasts,
    }
}
