//! Shared fill extraction for Canvas nodes and dropdown option images.

use crate::{CanvasPrimitive, CanvasSprite};
use me_base::{ImageFillGeometry, UnitPolygonList};
use me_scene::UiImage;
use me_ui::UiRect;
use me_ui::rect_layout::{contain_aspect, intersect_rect, snap_rect};

pub(crate) struct FilledImage {
    pub rect: UiRect,
    pub clip: UiRect,
    pub primitive: CanvasPrimitive<'static>,
    pub sectors: Option<UnitPolygonList>,
}

pub(crate) fn filled_image(image: &UiImage, sprite: Option<CanvasSprite>, has_reference: bool, raw: UiRect, clip: UiRect, pixel_perfect: bool) -> Option<FilledImage> {
    let sprite = sprite.filter(|sprite| !sprite.size().contains(&0));
    let mut rect = if let Some(sprite) = sprite.filter(|_| image.preserve_aspect) { contain_aspect(raw, sprite.size()) } else { raw };
    if pixel_perfect { rect = snap_rect(rect); }
    if rect.width <= 0.0 || rect.height <= 0.0 || ![rect.x, rect.y, rect.width, rect.height].into_iter().all(f32::is_finite) { return None; }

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
