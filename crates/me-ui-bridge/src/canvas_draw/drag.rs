//! Transient Canvas drag rendering. Preview graphics are never inserted into the World.

use std::collections::HashMap;
use me_base::{Mat3, Vec2};
use me_ecs::{ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_scene::{RectTransform, UiDragSource, UiDropZone};
use me_ui::drag_drop::{DragPreviewMode, MAX_DRAG_PREVIEW_GRAPHICS, normalize_preview_alpha, normalize_preview_offset};
use me_ui::rect_layout::CanvasRect;

use super::*;
use crate::canvas_drag_drop::{DropZoneVisualOverride, bindings::graphic_target};
use crate::{CanvasReceiver, rect_spec};

struct Graphic {
    entity: Entity,
    rect: CanvasRect,
    plane: Mat3,
    image: Option<UiImage>,
    text: Option<UiText>,
    group_alpha: f32,
}

pub(crate) struct ActiveDragPreview {
    canvas: Entity,
    press_plane: Vec2,
    grab_offset: Vec2,
    template_delta: Vec2,
    alpha: f32,
    offset: Vec2,
    graphics: Vec<Graphic>,
}

impl std::fmt::Debug for ActiveDragPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveDragPreview").field("canvas", &self.canvas).field("graphics", &self.graphics.len()).finish()
    }
}

impl ActiveDragPreview {
    pub fn new(frame: &CanvasFrame, world: &World, source: CanvasReceiver, data: &UiDragSource, origin: [f32; 2]) -> Option<Self> {
        if data.preview_mode == DragPreviewMode::None || normalize_preview_alpha(data.preview_alpha) == 0.0 { return None; }
        let source_node = frame.node(source.entity)?;
        let press_plane = Vec2::from_array(frame.window_to_local(source.entity, origin)?.plane);
        let source_center = center(source_node.local_rect, source_node.plane_from_local);
        let mut graphics = Vec::new();
        let mut template_delta = Vec2::ZERO;
        if data.preview_mode == DragPreviewMode::CustomEntity && let Some(template) = data.preview_entity.resolve(world)
            && canvas_of(world, template) == Some(source.canvas)
        {
            if let Some(node) = frame.node(template) {
                template_delta = source_center - center(node.local_rect, node.plane_from_local);
                collect_frame(frame, world, template, &mut graphics);
            } else if let Some((rect, plane)) = inactive_template(frame, world, template) {
                template_delta = source_center - center(rect, plane);
                // try_query may fail before the first optional sibling component
                // has been registered. The parent edge alone defines membership.
                let mut query = world.try_query::<(Entity, &ParentEntity)>();
                let mut children: HashMap<Entity, Vec<_>> = HashMap::new();
                if let Some(query) = query.as_mut() {
                    for (entity, parent) in query.iter(world) {
                        let key = sibling_sort_key(entity, world.get::<SiblingIndex>(entity), world.get::<SiblingOrdinal>(entity));
                        children.entry(parent.0).or_default().push((key, entity));
                    }
                }
                children.values_mut().for_each(|entries| entries.sort_unstable());
                collect_template(world, &children, template, rect, plane, frame.effective_group(source.entity).effective_alpha, &mut graphics);
            }
        }
        if graphics.is_empty() {
            template_delta = Vec2::ZERO;
            collect_frame(frame, world, source.entity, &mut graphics);
        }
        (!graphics.is_empty()).then_some(Self { canvas: source.canvas, press_plane, grab_offset: source_center - press_plane,
            template_delta, alpha: normalize_preview_alpha(data.preview_alpha),
            offset: normalize_preview_offset(data.preview_offset).into(), graphics })
    }

    pub fn keep_grab_offset(&mut self, previous: &Self) {
        self.template_delta += previous.grab_offset - self.grab_offset;
        self.grab_offset = previous.grab_offset;
    }
}

// Rebuild inactive ancestors up to the nearest solved node. Their own
// pivot-relative scale and rotation affect both the graphic and its children.
fn inactive_template(frame: &CanvasFrame, world: &World, template: Entity) -> Option<(CanvasRect, Mat3)> {
    world.get::<RectTransform>(template)?;
    let mut path = Vec::new();
    let mut entity = template;
    // canvas_of has already verified that the chain terminates at our Canvas.
    let parent = loop {
        if let Some(node) = frame.node(entity) { break node; }
        if let Some(rect) = world.get::<RectTransform>(entity) { path.push((entity, rect)); }
        entity = world.get::<ParentEntity>(entity)?.0;
    };
    if parent.scale_collapsed { return None; }
    path.into_iter().rev().try_fold((parent.local_rect, parent.plane_from_local), |(rect, plane), (entity, transform)| {
        place_template(world, entity, transform, rect, plane)
    })
}

fn place_template(world: &World, entity: Entity, transform: &RectTransform, parent: CanvasRect, parent_plane: Mat3) -> Option<(CanvasRect, Mat3)> {
    let scale = crate::canvas::rect_local_scale(world, entity);
    if !crate::canvas::rect_is_finite(transform) || !scale.is_finite() || scale.x == 0.0 || scale.y == 0.0 { return None; }
    let placed = rect_spec(transform).solve(parent);
    let (local, plane) = crate::canvas::place_rect(parent_plane, transform, placed, scale);
    (local.size().is_finite() && plane.is_finite()).then_some((local, plane))
}

fn center(rect: CanvasRect, plane: Mat3) -> Vec2 { plane.transform_point2(Vec2::from_array(rect.min) + rect.size() * 0.5) }

fn canvas_of(world: &World, mut entity: Entity) -> Option<Entity> {
    for _ in 0..=world.entities().len() {
        if world.get::<me_scene::UiCanvas>(entity).is_some() { return Some(entity); }
        entity = world.get::<ParentEntity>(entity)?.0;
    }
    None
}

fn collect_frame(frame: &CanvasFrame, world: &World, template: Entity, out: &mut Vec<Graphic>) {
    let canvas = frame.node(template).map(|node| node.canvas);
    for node in frame.nodes.iter().filter(|node| Some(node.canvas) == canvas) {
        let mut cursor = node.entity;
        for _ in 0..=world.entities().len() {
            if cursor == template {
                if !node.clipped_out { collect_graphic(world, node.entity, node.local_rect, node.plane_from_local, node.effective_group.effective_alpha, out); }
                break;
            }
            let Some(parent) = world.get::<ParentEntity>(cursor) else { break; };
            cursor = parent.0;
        }
        if out.len() >= MAX_DRAG_PREVIEW_GRAPHICS { break; }
    }
}

type TemplateChildren = HashMap<Entity, Vec<((u32, usize, u32), Entity)>>;

fn collect_template(world: &World, children: &TemplateChildren, entity: Entity, rect: CanvasRect, plane: Mat3, inherited_alpha: f32, out: &mut Vec<Graphic>) {
    let alpha = world.get::<me_scene::CanvasGroup>(entity).map_or(inherited_alpha, |group| {
        me_ui::normalize_group_alpha(group.alpha) * if group.ignore_parent_groups { 1.0 } else { inherited_alpha }
    });
    collect_graphic(world, entity, rect, plane, alpha, out);
    for &(_, child) in children.get(&entity).into_iter().flatten() {
        if out.len() >= MAX_DRAG_PREVIEW_GRAPHICS { break; }
        if world.get::<SceneActive>(child).is_some_and(|active| !active.0) || world.get::<me_scene::UiCanvas>(child).is_some() { continue; }
        let Some(transform) = world.get::<RectTransform>(child) else { continue; };
        let Some((child_rect, child_plane)) = place_template(world, child, transform, rect, plane) else { continue; };
        collect_template(world, children, child, child_rect, child_plane, alpha, out);
    }
}

fn collect_graphic(world: &World, entity: Entity, rect: CanvasRect, plane: Mat3, group_alpha: f32, out: &mut Vec<Graphic>) {
    if group_alpha <= 0.0 { return; }
    let image = world.get::<UiImage>(entity).filter(|image| image.color[3] > 0.0).cloned();
    let text = world.get::<UiText>(entity).filter(|text| text.color[3] > 0.0 && !text.text.is_empty()).cloned();
    if let Some(image) = image && out.len() < MAX_DRAG_PREVIEW_GRAPHICS { out.push(Graphic { entity, rect, plane, image: Some(image), text: None, group_alpha }); }
    if let Some(text) = text && out.len() < MAX_DRAG_PREVIEW_GRAPHICS { out.push(Graphic { entity, rect, plane, image: None, text: Some(text), group_alpha }); }
}

impl CanvasRuntime {
    pub fn canvas_drop_zone_visual(&self, world: &World, entity: Entity) -> Option<DropZoneVisualOverride> {
        let zone = world.get::<UiDropZone>(entity).filter(|zone| zone.enabled)?;
        Some(self.drag_drop.visual(self.frame(), entity, zone))
    }

    pub(super) fn canvas_drop_tints(&self, world: &World) -> HashMap<Entity, [f32; 4]> {
        if !self.standard.playing { return HashMap::new(); }
        // When several zones bind to one graphic, the last painted zone supplies its tint.
        self.frame().nodes.iter().filter_map(|node| {
            let zone = world.get::<UiDropZone>(node.entity).filter(|zone| zone.enabled)?;
            let target = graphic_target(world, node.entity, zone)?;
            let (color, fallback) = match self.drag_drop.visual(self.frame(), node.entity, zone) {
                DropZoneVisualOverride::Normal => (zone.normal_color, me_ui::drag_drop::DROP_NORMAL_COLOR),
                DropZoneVisualOverride::Accepted => (zone.hover_accept_color, me_ui::drag_drop::DROP_ACCEPT_COLOR),
                DropZoneVisualOverride::Rejected => (zone.hover_reject_color, me_ui::drag_drop::DROP_REJECT_COLOR),
                DropZoneVisualOverride::Disabled => (zone.disabled_color, me_ui::drag_drop::DROP_DISABLED_COLOR),
            };
            Some((target, me_scene::normalize_state_color(color, fallback)))
        }).collect()
    }

    #[inline(never)]
    pub(super) fn append_drag_previews(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, engine: &mut TextEngine,
        resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, out: &mut Vec<OrderedPrimitive>,
    ) {
        let frame = self.frame();
        let Some(view) = frame.view() else { return; };
        let mut glyphs = Vec::new();
        frame.fonts.with_draw_text(engine, |engine| {
            for (preview, window) in self.drag_drop.previews() {
                let Some(root) = frame.root(preview.canvas) else { continue; };
                let Some(target) = view.viewport.window_to_target_unbounded(window) else { continue; };
                let Some((point, _)) = root.projection.unproject(target.into()) else { continue; };
                let translation = Mat3::from_translation(point - preview.press_plane + preview.template_delta + preview.offset);
                let clip = root.projection.visible;
                let root_clip = crate::canvas_dropdown::popup_root_clip(root);
                for graphic in &preview.graphics {
                    let Some(command) = graphic.command(frame, preview.alpha, resolve_sprite) else { continue; };
                    let transform = mat4_from_2d(translation * graphic.plane * Mat3::from_scale(Vec2::new(1.0, -1.0)));
                    self.emit_quads(world, [command], gpu, atlas, engine, &mut glyphs, |command, quad| {
                        command.project_quad(quad, transform, root.projection.plane_to_clip, &[root_clip], Some([clip.x, clip.y, clip.width, clip.height]),
                            |quad| out.push(OrderedPrimitive::Projected(quad)));
                    });
                }
            }
        });
    }
}

impl Graphic {
    fn command(&self, frame: &CanvasFrame, alpha: f32, resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>) -> Option<CanvasDrawCommand<'_>> {
        let rect = self.rect.top_down();
        let mut command = CanvasDrawCommand { entity: self.entity, rect, clip: rect, color: [1.0; 4], projected: true, sectors: None,
            primitive: CanvasPrimitive::Solid { corner_radius: 0.0 }, text_source: None, authored_font_size: None, sprite_guid: None, sprite_slice_id: 0,
            mask_source: false, image_source: false, gradient: None };
        if let Some(image) = &self.image {
            let has_reference = image.sprite_guid.is_some() || !image.sprite_path.is_empty() || image.sprite_slice_id != 0;
            let sprite = has_reference.then(|| resolve_sprite(image.sprite_guid, &image.sprite_path, image.sprite_slice_id)).flatten();
            command.color = image.color;
            command.image_source = true;
            command.gradient = CanvasGradient::for_rect(image.linear_gradient.as_ref(), rect);
            command.sprite_guid = image.sprite_guid;
            command.sprite_slice_id = image.sprite_slice_id;
            command.primitive = if image.draw_mode == SpriteDrawMode::Filled {
                let fill = filled_image(image, sprite, has_reference, rect, rect, false)?;
                command.rect = fill.rect;
                command.sectors = fill.sectors;
                fill.primitive
            } else if let Some(sprite) = sprite {
                if image.preserve_aspect { command.rect = contain_aspect(rect, sprite.size()); }
                CanvasPrimitive::Sprite(sprite)
            } else if has_reference { CanvasPrimitive::MissingSprite }
            else { CanvasPrimitive::Solid { corner_radius: image.corner_radius } };
        } else if let Some(text) = &self.text {
            command.color = text.color;
            if !frame.input_text_owners.contains_key(&self.entity) {
                command.gradient = CanvasGradient::for_rect(text.linear_gradient.as_ref(), rect);
            }
            command.text_source = Some(self.entity);
            command.authored_font_size = Some(text.font_size);
            command.primitive = CanvasPrimitive::Text { text: &text.text, font_size: text.font_size, horizontal: crate::canvas_text_links::text_align(text.h_align),
                layout: crate::canvas_content_fit::canvas_text_layout(text, false), rich: None };
        }
        command.color[3] = (command.color[3] * self.group_alpha * alpha).clamp(0.0, 1.0);
        Some(command)
    }
}

#[test]
fn rect_scale_inactive_drag_template_matches_live_graphics() {
    use me_ecs::LocalTransform;
    use me_scene::{RuntimeCanvasEntityBinding, UiCanvas};
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let source = world.spawn((ParentEntity(canvas), UiImage::default())).id();
    let group = world.spawn((ParentEntity(canvas), SceneActive(false), RectTransform { rotation_degrees: 90.0, ..Default::default() },
        LocalTransform { scale: [2.0, -3.0, 1.0], ..Default::default() })).id();
    let template = world.spawn((ParentEntity(group), UiImage::default(), RectTransform { pivot: [0.25, 0.0], ..Default::default() },
        LocalTransform { scale: [0.5, 2.0, 1.0], ..Default::default() })).id();
    let child = world.spawn((ParentEntity(template), UiImage::default(), RectTransform { rotation_degrees: -90.0, ..Default::default() },
        LocalTransform { scale: [3.0, 1.0, 1.0], ..Default::default() })).id();
    let data = UiDragSource { preview_mode: DragPreviewMode::CustomEntity, preview_entity: RuntimeCanvasEntityBinding::bind(template), ..Default::default() };
    let viewport = crate::CanvasViewport::from_target(640, 480, 1.0);
    let frame = crate::layout_frame(&mut world, viewport.into());
    assert!(frame.node(template).is_none() && frame.node(child).is_none());
    let preview = ActiveDragPreview::new(&frame, &world, CanvasReceiver { entity: source, canvas }, &data, [320.0, 240.0]).unwrap();
    assert_eq!(preview.graphics.len(), 2);
    assert_eq!([preview.graphics[0].entity, preview.graphics[1].entity], [template, child]);
    assert_eq!(preview.graphics[1].plane.transform_vector2(Vec2::X), Vec2::new(-18.0, 0.0));
    world.entity_mut(group).insert(SceneActive(true));
    let live = crate::layout_frame(&mut world, viewport.into());
    for graphic in preview.graphics {
        let node = live.node(graphic.entity).unwrap();
        assert_eq!(graphic.rect, node.local_rect);
        assert_eq!(graphic.plane, node.plane_from_local);
    }
}
