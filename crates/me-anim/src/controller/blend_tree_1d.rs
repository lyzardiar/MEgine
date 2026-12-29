use super::{AnimatorParam, AnimatorParamValue, ClipRef};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BlendTree1D<C = ClipRef> {
    pub parameter: String,
    pub children: Vec<BlendTreeChild1D<C>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BlendTreeChild1D<C = ClipRef> {
    pub threshold: f32,
    pub clip: C,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlendTreeError1D {
    Parameter,
    TooFewChildren,
    NonFiniteThreshold(usize),
    EmptyClip(usize),
    DuplicateThreshold(usize),
    UnsortedThreshold(usize),
}

impl fmt::Display for BlendTreeError1D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Parameter => write!(f, "parameter must name one Float with a finite author default"),
            Self::TooFewChildren => write!(f, "children must contain at least two rows"),
            Self::NonFiniteThreshold(row) => write!(f, "children[{row}].threshold must be finite"),
            Self::EmptyClip(row) => write!(f, "children[{row}].clip is empty"),
            Self::DuplicateThreshold(row) => write!(f, "children[{row}].threshold is duplicated"),
            Self::UnsortedThreshold(row) => write!(f, "children[{row}].threshold is out of order"),
        }
    }
}

impl std::error::Error for BlendTreeError1D {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlendTreeWeights1D {
    pub low: usize,
    pub high: usize,
    pub low_weight: f64,
    pub high_weight: f64,
    pub dominant: usize,
}

impl BlendTreeWeights1D {
    pub fn weight(self, index: usize) -> f64 {
        if index == self.low { self.low_weight } else if index == self.high { self.high_weight } else { 0.0 }
    }
}

impl BlendTree1D {
    /// Validate stored order and return the authored Float default. Asset resolution is host-owned.
    pub fn validate(&self, parameters: &[AnimatorParam]) -> Result<f32, BlendTreeError1D> {
        self.validate_clips(parameters, clip_ref_is_empty)
    }

    /// Validate and sort an author draft atomically. Returns the old row indices in new order.
    /// A rejected draft is left intact, and errors reference its original row indices.
    pub fn canonicalize(&mut self, parameters: &[AnimatorParam]) -> Result<Vec<usize>, BlendTreeError1D> {
        self.canonicalize_clips(parameters, clip_ref_is_empty)
    }
}

pub(super) fn clip_ref_is_empty(clip: &ClipRef) -> bool { clip.guid.is_zero() && clip.path.trim().is_empty() }

pub(super) fn finite_float_parameter(parameters: &[AnimatorParam], name: &str) -> Option<f32> {
    let mut matches = parameters.iter().filter(|param| param.name == name);
    match matches.next().map(|param| &param.value) {
        Some(AnimatorParamValue::Float(value)) if value.is_finite() && !name.is_empty() && matches.next().is_none() => Some(*value),
        _ => None,
    }
}

impl<C> BlendTree1D<C> {
    fn validate_rows(&self, parameters: &[AnimatorParam], clip_is_empty: impl Fn(&C) -> bool) -> Result<f32, BlendTreeError1D> {
        let default = finite_float_parameter(parameters, &self.parameter).ok_or(BlendTreeError1D::Parameter)?;
        if self.children.len() < 2 { return Err(BlendTreeError1D::TooFewChildren); }
        for (row, child) in self.children.iter().enumerate() {
            if !child.threshold.is_finite() { return Err(BlendTreeError1D::NonFiniteThreshold(row)); }
            if clip_is_empty(&child.clip) { return Err(BlendTreeError1D::EmptyClip(row)); }
        }
        Ok(default)
    }

    pub(super) fn validate_clips(&self, parameters: &[AnimatorParam], clip_is_empty: impl Fn(&C) -> bool) -> Result<f32, BlendTreeError1D> {
        let default = self.validate_rows(parameters, clip_is_empty)?;
        for (row, pair) in self.children.windows(2).enumerate() {
            if pair[0].threshold == pair[1].threshold { return Err(BlendTreeError1D::DuplicateThreshold(row + 1)); }
            if pair[0].threshold > pair[1].threshold { return Err(BlendTreeError1D::UnsortedThreshold(row + 1)); }
        }
        Ok(default)
    }

    pub(super) fn canonicalize_clips(&mut self, parameters: &[AnimatorParam], clip_is_empty: impl Fn(&C) -> bool) -> Result<Vec<usize>, BlendTreeError1D> where C: Clone {
        self.validate_rows(parameters, clip_is_empty)?;
        let mut order: Vec<_> = (0..self.children.len()).collect();
        order.sort_by(|&a, &b| self.children[a].threshold.partial_cmp(&self.children[b].threshold).unwrap());
        for pair in order.windows(2) {
            if self.children[pair[0]].threshold == self.children[pair[1]].threshold {
                return Err(BlendTreeError1D::DuplicateThreshold(pair[1]));
            }
        }
        self.children = order.iter().map(|&row| {
            let mut child = self.children[row].clone();
            if child.threshold == 0.0 { child.threshold = 0.0; }
            child
        }).collect();
        Ok(order)
    }

    /// Evaluate a validated tree with a finite effective Float parameter.
    pub fn weights(&self, parameter: f32) -> BlendTreeWeights1D {
        let high = self.children.partition_point(|child| child.threshold < parameter).min(self.children.len() - 1);
        if high == 0 || self.children[high].threshold <= parameter {
            return BlendTreeWeights1D { low: high, high, low_weight: 1.0, high_weight: 0.0, dominant: high };
        }
        let low = high - 1;
        let from_low = f64::from(parameter) - f64::from(self.children[low].threshold);
        let from_high = f64::from(self.children[high].threshold) - f64::from(parameter);
        let span = f64::from(self.children[high].threshold) - f64::from(self.children[low].threshold);
        BlendTreeWeights1D { low, high, low_weight: from_high / span, high_weight: from_low / span,
            dominant: if from_low < from_high { low } else { high } }
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;
    use crate::controller::AnimatorController;

    fn tree(thresholds: impl IntoIterator<Item = f32>) -> BlendTree1D {
        BlendTree1D { parameter: "Speed".into(), children: thresholds.into_iter().enumerate().map(|(row, threshold)| {
            BlendTreeChild1D { threshold, clip: ClipRef { guid: me_base::AssetGuid::from_hash(&row.to_le_bytes()), path: format!("{row}.anim2d.ron") } }
        }).collect() }
    }

    #[test]
    fn blend_tree_author_validation_sorts_paired_rows_and_rejects_bad_drafts_atomically() {
        let mut graph = AnimatorController::default();
        let mut draft = tree([6.0, -2.0, -0.0]);
        assert_eq!(draft.validate(&graph.parameters), Err(BlendTreeError1D::UnsortedThreshold(1)));
        assert_eq!(draft.canonicalize(&graph.parameters), Ok(vec![1, 2, 0]));
        assert_eq!(draft.children[0].clip.path, "1.anim2d.ron");
        assert_eq!(draft.children[1].threshold.to_bits(), 0);
        assert_eq!(draft.children[2].clip.path, "0.anim2d.ron");
        graph.states[0].blend_tree_1d = Some(draft.clone());
        let roundtrip: AnimatorController = ron::from_str(&ron::to_string(&graph).unwrap()).unwrap();
        assert_eq!(roundtrip.states[0].blend_tree_1d, Some(draft));

        let mut duplicate = tree([6.0, -0.0, 0.0]);
        let before = duplicate.clone();
        assert_eq!(duplicate.canonicalize(&graph.parameters), Err(BlendTreeError1D::DuplicateThreshold(2)));
        assert_eq!(duplicate, before);
        assert_eq!(tree([1.0]).validate(&graph.parameters), Err(BlendTreeError1D::TooFewChildren));
        assert_eq!(tree([0.0, f32::INFINITY]).validate(&graph.parameters), Err(BlendTreeError1D::NonFiniteThreshold(1)));
        let mut empty = tree([0.0, 1.0]);
        empty.children[1].clip = ClipRef { guid: me_base::AssetGuid::ZERO, path: String::new() };
        assert_eq!(empty.validate(&graph.parameters), Err(BlendTreeError1D::EmptyClip(1)));
        graph.parameters[0].value = AnimatorParamValue::Float(f32::NAN);
        assert_eq!(tree([0.0, 1.0]).validate(&graph.parameters), Err(BlendTreeError1D::Parameter));
        graph.parameters[0].value = AnimatorParamValue::Float(0.0);
        graph.parameters.push(graph.parameters[0].clone());
        assert_eq!(tree([0.0, 1.0]).validate(&graph.parameters), Err(BlendTreeError1D::Parameter));
    }

    #[test]
    fn blend_tree_weights_use_f64_distances_without_a_tie_tolerance() {
        let extreme = tree([-f32::MAX, f32::MAX]);
        let tie = extreme.weights(0.0);
        assert_eq!((tie.low_weight, tie.high_weight, tie.dominant), (0.5, 0.5, 1));
        assert_eq!(extreme.weights(-f32::MAX / 2.0).dominant, 0);
        let adjacent = tree([-1.0, 1.0]);
        let near_tie = adjacent.weights(-f32::EPSILON / 8.0);
        assert_eq!(near_tie.high_weight as f32, 0.5);
        assert!(near_tie.low_weight > near_tie.high_weight);
        assert_eq!(near_tie.dominant, 0);
    }
}
