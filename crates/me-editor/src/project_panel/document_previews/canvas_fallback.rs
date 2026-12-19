//! Bounded static presentation of authored native Canvas graphics. This never
//! instantiates a Scene, executes behaviour, or reads an external project.

use super::*;
use me_ui::{EffectiveCanvasGroup, resolve_effective_group};
use render::Clip;

#[derive(Clone)]
struct Branch {
    canvas: Canvas,
    clips: Vec<Clip>,
    group: EffectiveCanvasGroup,
    mask_depth: usize,
    hidden: bool,
}

impl Node {
    pub(super) fn needs_canvas_fallback(&self) -> bool {
        self.unsupported_components()
            || self.ui_image.as_ref().is_some_and(|image| {
                image.draw_mode != SpriteDrawMode::Simple
                    || image.corner_radius > 0.0
                    || image.clip_children
                    || image.linear_gradient.is_some()
                    || image.has_render_texture()
            })
    }
}

impl Document {
    pub(super) fn canvas_fallback_candidate(&self, prefab: bool) -> bool {
        if self.entities.iter().any(|node| {
            node.visible_mesh().is_some()
                || node.sprite.is_some()
                || node.static_mesh_3d.is_some()
                || node.skinned_mesh_3d.is_some()
                || node.sprite_skin_2d.is_some()
                || node.tilemap.is_some()
                || node.sprite_shape_2d.is_some()
        }) {
            return false;
        }
        self.entities.iter().any(|node| {
            node.ui_canvas
                .is_some_and(|canvas| canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay)
        }) || prefab
            && self
                .entities
                .iter()
                .any(|node| node.parent_id.is_none() && node.rect_transform.is_some())
    }

    pub(super) fn canvas_fallback(
        &self,
        prefab: bool,
        host: Option<[f32; 2]>,
        assets: &mut Assets<'_>,
        placed: &[Placement],
        order: &[usize],
        cancelled: &impl Fn() -> bool,
    ) -> Option<Picture> {
        let active_canvases: Vec<_> = order
            .iter()
            .copied()
            .filter(|&i| placed[i].active && self.entities[i].ui_canvas.is_some())
            .collect();
        let root = if let [root] = active_canvases.as_slice() {
            *root
        } else if prefab && active_canvases.is_empty() {
            let mut roots = order
                .iter()
                .copied()
                .filter(|&i| placed[i].active && placed[i].parent.is_none());
            let root = roots.next()?;
            if roots.next().is_some() {
                return None;
            }
            root
        } else {
            return None;
        };
        let root_node = &self.entities[root];
        let authored = root_node.ui_canvas;
        let reference = if let Some(canvas) = authored {
            if canvas.render_mode != CanvasRenderMode::ScreenSpaceOverlay {
                return None;
            }
            canvas.reference_resolution
        } else {
            host.unwrap_or(root_node.rect_transform?.size_delta)
        };
        if reference
            .into_iter()
            .any(|side| !side.is_finite() || !(16.0..=8192.0).contains(&side))
        {
            return None;
        }
        let viewport = reference.map(|side| side.round() as u32);
        let spec = authored.unwrap_or(SerializedUiCanvas {
            reference_resolution: reference,
            ..Default::default()
        });
        let root_canvas = Canvas::root(spec, root_node.rect_transform, Mat4::IDENTITY, viewport)?;
        let mut picture = Picture::new(viewport, None)?;
        picture.require_foreground = true;
        let mut branches: Vec<Option<Branch>> = vec![None; self.entities.len()];
        for (paint_order, &index) in order.iter().enumerate() {
            if cancelled() {
                return None;
            }
            if !placed[index].active {
                continue;
            }
            let node = &self.entities[index];
            let mut branch = if index == root {
                Branch {
                    canvas: root_canvas,
                    clips: Vec::new(),
                    group: Default::default(),
                    mask_depth: 0,
                    hidden: false,
                }
            } else if let Some(parent) = placed[index]
                .parent
                .and_then(|parent| branches[parent].clone())
            {
                parent
            } else {
                if node.ui_image.is_some() {
                    return None;
                }
                continue;
            };
            if branch.hidden {
                branches[index] = Some(branch);
                continue;
            }
            if let Some(rect) = node.rect_transform {
                if ![
                    rect.anchor_min,
                    rect.anchor_max,
                    rect.pivot,
                    rect.anchored_position,
                    rect.size_delta,
                ]
                .into_iter()
                .flatten()
                .all(f32::is_finite)
                    || !rect.rotation_degrees.is_finite()
                {
                    return None;
                }
                if index != root || (authored.is_none() && host.is_some()) {
                    branch.canvas = branch
                        .canvas
                        .child(rect, Vec2::new(node.scale[0], node.scale[1]))?;
                }
            } else if index != root
                && (node.ui_image.is_some()
                    || node.ui_mask.is_some()
                    || node.ui_rect_mask_2d.is_some())
            {
                return None;
            }
            let canvas = branch.canvas;
            branch.group =
                resolve_effective_group(branch.group, node.ui_canvas_group.map(Into::into));

            // Layout-driven rects require the runtime layout pass. Preserve safe
            // siblings and omit the affected branch, rather than misplace its contents.
            if canvas.collapsed
                || node.layout_group.is_some()
                || node.content_size_fitter.is_some()
                || node.aspect_ratio_fitter.is_some()
                || node.ui_raw_image.is_some()
                || node.ui_scroll_rect.is_some()
            {
                branch.hidden = true;
                branches[index] = Some(branch);
                continue;
            }
            let mask = node.ui_mask.filter(|mask| mask.enabled);
            let image_clip = node
                .ui_image
                .as_ref()
                .is_some_and(|image| image.clip_children);
            let graphic = node.ui_image.as_ref().filter(|image| {
                image.draw_mode != SpriteDrawMode::Tiled
                    && image.corner_radius == 0.0
                    && image.linear_gradient.is_none()
                    && !image.has_render_texture()
                    && (image.fill_center || image.draw_mode != SpriteDrawMode::Sliced)
            });
            let size = canvas.rect.size();
            if !size.is_finite() || size.min_element() < 0.0 {
                return None;
            }
            let draw = if let Some(image) = graphic.filter(|_| size.min_element() > 0.0) {
                let mut image = image.clone();
                image.color[3] *= branch.group.effective_alpha;
                Some(image_draw(assets, &image, canvas, paint_order)?.canvas_sampling(&image)?)
            } else {
                None
            };
            if let Some(mut draw) = draw
                .clone()
                .filter(|_| mask.is_none_or(|mask| mask.show_mask_graphic))
            {
                draw.clips.clone_from(&branch.clips);
                picture.draws.push(draw);
            }

            if let Some(mask) = mask {
                branch.mask_depth += 1;
                if branch.mask_depth > usize::from(me_scene::MAX_UI_MASK_DEPTH) {
                    return None;
                }
                if let Some(clip) = draw.and_then(|draw| Clip::mask(draw, mask.alpha_cutoff)) {
                    branch.clips.push(clip);
                } else {
                    branch.hidden = true;
                }
            }
            if let Some(rect_mask) = node.ui_rect_mask_2d.filter(|mask| mask.enabled) {
                if !rect_mask.padding.into_iter().all(f32::is_finite) {
                    return None;
                }
                if let Some(clip) =
                    me_ui::scroll_math::padded_mask_rect(canvas.rect, rect_mask.padding, image_clip)
                        .and_then(|rect| Clip::rect(rect, canvas.from_local))
                {
                    branch.clips.push(clip);
                } else {
                    branch.hidden = true;
                }
            } else if image_clip {
                if let Some(clip) = Clip::rect(canvas.rect, canvas.from_local) {
                    branch.clips.push(clip);
                } else {
                    branch.hidden = true;
                }
            }
            branches[index] = Some(branch);
        }
        Some(picture)
    }
}
