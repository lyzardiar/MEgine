//! Rectangle clip chains in a common Y-up Canvas plane.

use crate::rect_layout::CanvasRect;
use me_base::{Mat3, Vec2};

/// Valid for the layout frame that created it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipChainId(usize);

#[derive(Clone, Copy, Debug)]
pub struct ClipRect {
    pub rect: CanvasRect,
    pub plane_to_local: Option<Mat3>,
    parent: Option<ClipChainId>,
}

#[derive(Default)]
pub struct CanvasClip {
    rects: Vec<ClipRect>,
}

impl CanvasClip {
    pub fn clear(&mut self) { self.rects.clear(); }

    pub fn push_rect(&mut self, parent: Option<ClipChainId>, rect: CanvasRect, plane_to_local: Option<Mat3>) -> ClipChainId {
        let id = ClipChainId(self.rects.len());
        self.rects.push(ClipRect { rect, plane_to_local, parent });
        id
    }

    /// Walk the inherited chain from the innermost rectangle to the root.
    pub fn chain(&self, id: Option<ClipChainId>) -> impl Iterator<Item = &ClipRect> {
        let mut next = id;
        std::iter::from_fn(move || {
            let clip = self.rects.get(next?.0)?;
            next = clip.parent;
            Some(clip)
        })
    }

    pub fn contains(&self, id: Option<ClipChainId>, point: Vec2) -> bool {
        self.chain(id).all(|clip| clip.plane_to_local.is_some_and(|inverse| clip.rect.contains(inverse.transform_point2(point))))
    }
}
