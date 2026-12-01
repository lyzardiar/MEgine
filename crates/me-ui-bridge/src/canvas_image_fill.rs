//! Shared fill extraction for Canvas nodes and dropdown option images.

use crate::{CanvasFrame, CanvasNode, CanvasPrimitive, CanvasSprite};
use me_base::{ImageFillGeometry, SpriteDrawMode, UnitPolygonList};
use me_scene::UiImage;
use me_ui::UiRect;
use me_ui::rect_layout::{contain_aspect, intersect_rect, snap_rect};

pub(crate) struct FilledImage {
    pub rect: UiRect,
    pub clip: UiRect,
    pub primitive: CanvasPrimitive<'static>,
    pub sectors: Option<UnitPolygonList>,
}

impl CanvasFrame {
    /// Filled image rect before quantity and ancestor clipping. The flag identifies node-local
    /// top-down coordinates. Otherwise the returned rectangle is in render-target coordinates.
    pub fn image_fill_frame(&self, entity: me_ecs::Entity, image: &UiImage, sprite_size: Option<[u32; 2]>) -> Option<(UiRect, bool)> {
        let node = self.node(entity)?;
        if image.draw_mode != SpriteDrawMode::Filled { return None; }
        fill_frame(image, sprite_size, self.raw_fill_rect(node), node.pixel_perfect).map(|rect| (rect, !node.legacy))
    }

    pub(crate) fn raw_fill_rect(&self, node: &CanvasNode) -> UiRect {
        if !node.legacy { node.local_rect.top_down() }
        // The legacy target rect is already snapped. Fit the aspect ratio inside its solved bounds.
        else if node.pixel_perfect { self.roots[node.root_index].layout.to_target(node.logical_rect, false) }
        else { node.target_rect }
    }
}

fn fill_frame(image: &UiImage, sprite_size: Option<[u32; 2]>, raw: UiRect, pixel_perfect: bool) -> Option<UiRect> {
    let mut rect = sprite_size.filter(|size| image.preserve_aspect && !size.contains(&0)).map_or(raw, |size| contain_aspect(raw, size));
    if pixel_perfect { rect = snap_rect(rect); }
    (rect.width > 0.0 && rect.height > 0.0 && [rect.x, rect.y, rect.width, rect.height].into_iter().all(f32::is_finite)).then_some(rect)
}

pub(crate) fn filled_image(image: &UiImage, sprite: Option<CanvasSprite>, has_reference: bool, raw: UiRect, clip: UiRect, pixel_perfect: bool) -> Option<FilledImage> {
    let sprite = sprite.filter(|sprite| !sprite.size().contains(&0));
    let mut rect = fill_frame(image, sprite.map(CanvasSprite::size), raw, pixel_perfect)?;
    let mut clip = intersect_rect(rect, clip)?;
    let mut primitive = if let Some(sprite) = sprite { CanvasPrimitive::Sprite(sprite) }
        else if has_reference { CanvasPrimitive::MissingSprite }
        else { CanvasPrimitive::Solid { corner_radius: 0.0 } };
    let mut sectors = None;
    match image.fill.build_geometry() {
        ImageFillGeometry::Empty => return None,
        ImageFillGeometry::Full => (),
        ImageFillGeometry::Bar([u0, v0, u1, v1]) => {
            let sub = UiRect { x: rect.x + u0 * rect.width, y: rect.y + v0 * rect.height, width: (u1 - u0) * rect.width, height: (v1 - v0) * rect.height };
            let visible = intersect_rect(sub, clip)?;
            if let Some(sprite) = sprite {
                let sample = sprite.source_rect();
                let [w, h] = [sample[2], sample[3]];
                primitive = CanvasPrimitive::SpriteTile { sprite, source: [u0 * w, v0 * h, u1 * w, v1 * h], sample };
                rect = sub;
            } else if has_reference {
                // The clip moves while the quad's unit coordinates keep the checkerboard fixed.
                clip = visible;
            } else { rect = sub; }
        }
        ImageFillGeometry::Radial(pieces) => sectors = Some(pieces),
    }
    Some(FilledImage { rect, clip, primitive, sectors })
}

#[cfg(test)]
mod tests;
