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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_group_alpha_boundaries() {
        for (raw, expected) in [(f32::NAN, 1.0_f32), (f32::INFINITY, 1.0), (f32::NEG_INFINITY, 0.0),
            (-0.0, 0.0), (-0.25, 0.0), (0.25, 0.25), (1.25, 1.0)]
        {
            assert_eq!(normalize_group_alpha(raw).to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn canvas_group_inheritance_truth_table() {
        let effective = |effective_alpha, effective_interactable, effective_blocks_raycasts| {
            EffectiveCanvasGroup { effective_alpha, effective_interactable, effective_blocks_raycasts }
        };
        let local = |alpha, interactable, blocks_raycasts, ignore_parent_groups| {
            Some(CanvasGroupSpec { alpha, interactable, blocks_raycasts, ignore_parent_groups })
        };
        let identity = EffectiveCanvasGroup::IDENTITY;
        let shield = effective(0.5, false, true);
        let gated = effective(0.5, false, false);
        let island = resolve_effective_group(gated, local(0.8, true, true, true));
        let cases = [
            (identity, Some(CanvasGroupSpec::default()), identity),
            (shield, None, shield),
            (identity, local(-0.0, true, true, false), effective(0.0, true, true)),
            (identity, local(0.6, false, true, false), effective(0.6, false, true)),
            (identity, local(0.5, false, false, false), gated),
            (identity, local(1.0, true, false, false), effective(1.0, true, false)),
            (gated, local(0.5, true, true, false), effective(0.25, false, false)),
            (gated, local(0.8, true, true, true), effective(0.8, true, true)),
            (island, local(0.5, true, true, false), effective(0.4, true, true)),
        ];
        for (parent, local, expected) in cases {
            assert_eq!(resolve_effective_group(parent, local), expected);
        }
    }
}
