use super::{AnimatorParam, BlendTree1D, BlendTree2DDirectional};
use serde::{Deserialize, Serialize};

/// Blend tree whose children name clips in the state's glTF model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum BlendTree3D {
    Linear(BlendTree1D<String>),
    Directional(BlendTree2DDirectional<String>),
}

impl BlendTree3D {
    /// Check the stored order and authored parameters without resolving model assets.
    pub fn validate(&self, parameters: &[AnimatorParam]) -> Result<(), String> {
        match self {
            Self::Linear(tree) => tree.validate_clips(parameters, String::is_empty).map(|_| ()).map_err(|error| error.to_string()),
            Self::Directional(tree) => tree.validate_clips(parameters, String::is_empty).map(|_| ()),
        }
    }

    /// Sort the authored rows and return the previous row indices in the new order.
    pub fn canonicalize(&mut self, parameters: &[AnimatorParam]) -> Result<Vec<usize>, String> {
        match self {
            Self::Linear(tree) => tree.canonicalize_clips(parameters, String::is_empty).map_err(|error| error.to_string()),
            Self::Directional(tree) => tree.canonicalize_clips(parameters, String::is_empty),
        }
    }

    /// Iterate all clip names in stored order, with the optional center first.
    pub fn clips(&self) -> impl Iterator<Item = &str> {
        let (center, directions, children) = match self {
            Self::Linear(tree) => (None, &[][..], tree.children.as_slice()),
            Self::Directional(tree) => (tree.center.as_deref(), tree.directions.as_slice(), &[][..]),
        };
        center.into_iter().chain(directions.iter().map(|child| child.clip.as_str())).chain(children.iter().map(|child| child.clip.as_str()))
    }

    /// Evaluate the effective parameters without allocating. Unused entries contain an empty name and zero weight.
    pub fn samples<'a>(&'a self, parameters: &[AnimatorParam]) -> Option<[(&'a str, f32); 3]> {
        let mut samples = [("", 0.0); 3];
        let mut len = 0;
        let mut push = |clip: &'a str, weight: f64| {
            let weight = weight as f32;
            if weight > 0.0 {
                samples[len] = (clip, weight);
                len += 1;
            }
        };
        match self {
            Self::Linear(tree) => {
                let input = tree.validate_clips(parameters, String::is_empty).ok()?;
                let weights = tree.weights(input);
                push(&tree.children[weights.low].clip, weights.low_weight);
                push(&tree.children[weights.high].clip, weights.high_weight);
            }
            Self::Directional(tree) => {
                let input = tree.validated_input(parameters, String::is_empty)?;
                let offset = usize::from(tree.center.is_some());
                for (index, weight) in tree.weight_slots(input).into_iter().flatten() {
                    let clip = if index < offset { tree.center.as_deref()? } else { tree.directions[index - offset].clip.as_str() };
                    push(clip, weight);
                }
            }
        }
        Some(samples)
    }
}

#[cfg(test)]
mod tests;
