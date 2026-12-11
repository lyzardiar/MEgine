//! Rectangle clip chains in a common Y-up Canvas plane.

use crate::{UiRect, rect_layout::{CanvasRect, contains_pixel}};
use me_base::{Mat3, Vec2};

/// Valid for the layout frame that created it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClipChainId(usize);

#[derive(Clone, Copy, Debug)]
pub struct ClipRect {
    pub rect: CanvasRect,
    pub plane_to_local: Option<Mat3>,
    pub target_rect: Option<UiRect>,
    parent: Option<ClipChainId>,
    softness: [u32; 2],
    soft_chain: Option<ClipChainId>,
}

#[derive(Clone, Default)]
pub struct CanvasClip {
    rects: Vec<ClipRect>,
}

impl CanvasClip {
    pub fn clear(&mut self) { self.rects.clear(); }

    pub fn push_rect(&mut self, parent: Option<ClipChainId>, rect: CanvasRect, plane_to_local: Option<Mat3>) -> ClipChainId {
        self.push(parent, rect, plane_to_local, [0; 2])
    }

    /// Append an axis-aligned hard rectangle in the common plane with optional paint softness.
    pub fn push_plane_rect(&mut self, parent: Option<ClipChainId>, rect: CanvasRect, softness: [u32; 2]) -> ClipChainId {
        self.push(parent, rect, Some(Mat3::IDENTITY), softness)
    }

    /// Append an axis-aligned clip with exact bounds in the render target as well as its plane.
    pub fn push_target_rect(&mut self, parent: Option<ClipChainId>, rect: CanvasRect, target_rect: UiRect, softness: [u32; 2]) -> ClipChainId {
        let id = self.push_plane_rect(parent, rect, softness);
        self.rects[id.0].target_rect = Some(target_rect);
        id
    }

    fn push(&mut self, parent: Option<ClipChainId>, rect: CanvasRect, plane_to_local: Option<Mat3>, softness: [u32; 2]) -> ClipChainId {
        let id = ClipChainId(self.rects.len());
        let soft_chain = if softness == [0; 2] { self.soft_chain_id(parent) } else { Some(id) };
        self.rects.push(ClipRect { rect, plane_to_local, target_rect: None, parent, softness, soft_chain });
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

    pub fn contains_at(&self, id: Option<ClipChainId>, plane: Vec2, target: [f32; 2]) -> bool {
        self.chain(id).all(|clip| match clip.target_rect {
            Some(rect) => contains_pixel(rect, target),
            None => clip.plane_to_local.is_some_and(|inverse| clip.rect.contains(inverse.transform_point2(plane))),
        })
    }

    /// The innermost soft member identifies the paint chain, including across intervening hard clips.
    pub fn soft_chain_id(&self, id: Option<ClipChainId>) -> Option<ClipChainId> { self.rects.get(id?.0)?.soft_chain }

    pub fn soft_chain(&self, id: ClipChainId) -> impl Iterator<Item = (CanvasRect, [u32; 2])> {
        let mut next = self.soft_chain_id(Some(id));
        std::iter::from_fn(move || {
            let clip = self.rects.get(next?.0)?;
            next = self.soft_chain_id(clip.parent);
            Some((clip.rect, clip.softness))
        })
    }
}
