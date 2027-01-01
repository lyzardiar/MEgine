//! Static authoring thumbnails from bounded Scene, Prefab or 2D clip documents;
//! construct no ECS world and run no project code.
mod assets;
mod canvas_fallback;
pub(super) mod clip;
mod mesh;
mod render;
mod sprite_atlas;
mod surface;
#[cfg(test)]
mod tests;

pub(in crate::project_panel) use assets::{Assets, Dependencies};
pub(in crate::project_panel) use surface::SurfaceMaps;
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use me_base::SpriteDrawMode;
use me_render::{Camera3D, SpriteRenderer};
use me_scene::{CanvasRenderMode, RectTransform, SerializedUiCanvas, UiImage};
use me_ui::rect_layout::{CanvasRect, CanvasViewport, rect_local_transform};
use render::{Draw, Picture};
use serde::{Deserialize, de::IgnoredAny};
use std::{collections::HashMap, path::Path};

const MAX_DOCUMENT_BYTES: u64 = 512 * 1024;
const MAX_NODES: usize = 384;
const MAX_CANVAS_DOCUMENT_BYTES: u64 = 1024 * 1024;
const MAX_CANVAS_NODES: usize = 768;
const MAX_DEPTH: usize = 24;
const MAX_EDGE: u32 = super::thumbnails::DETAIL_EDGE;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format { SceneRon, PrefabRon, SceneBinary, ClipRon }

fn format(path: &Path) -> Option<Format> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if name.ends_with(".mscene.bin") { Some(Format::SceneBinary) }
    else if name.ends_with(".mscene.ron") { Some(Format::SceneRon) }
    else if name.ends_with(".prefab.ron") { Some(Format::PrefabRon) }
    else if name.ends_with(".anim2d.ron") { Some(Format::ClipRon) }
    else { None }
}

pub(super) fn supports(path: &Path) -> bool {
    me_asset::SpriteAtlas::is_asset_path(path) || format(path).is_some()
}

#[cfg(test)]
pub(super) fn decode(project: &Path, path: &Path, edge: u32, cancelled: impl Fn() -> bool) -> (Option<image::RgbaImage>, Dependencies) {
    decode_indexed(project, path, edge, None, cancelled)
}

pub(super) fn decode_indexed(
    project: &Path, path: &Path, edge: u32,
    paths: Option<&crate::asset_db::refresh::PreviewPaths>, cancelled: impl Fn() -> bool,
) -> (Option<image::RgbaImage>, Dependencies) {
    let mut deps = Dependencies::default();
    let result = (|| {
        if edge == 0 || cancelled() { return None; }
        if super::model_previews::supports_external_buffers(path) {
            // Mount restrictions apply to dependency reads. A self-contained
            // model can still use the original preview path on a custom mount.
            if let Some(mut assets) = Assets::new(project, &mut deps)
                && let Some(file) = assets.document(path)
            {
                return super::model_previews::decode_with_buffers(&file, edge, |relative, limit| {
                    if cancelled() { return None; }
                    let source = assets.model_buffer(&file, relative)?;
                    assets::read_file(&source, limit)
                });
            }
            return super::model_previews::decode(path, edge);
        }
        let mut assets = Assets::new(project, &mut deps)?;
        assets.paths = paths;
        if me_asset::SpriteAtlas::is_asset_path(path) {
            let relative = path.strip_prefix(project).ok()?;
            return sprite_atlas::decode(&mut assets, relative, edge.min(MAX_EDGE), &cancelled);
        }
        if super::material_previews::supports(path) {
            return super::material_previews::decode_mapped_cached(Some(project), &mut assets, path, edge, &cancelled);
        }
        let format = format(path)?;
        if format == Format::ClipRon {
            return clip::decode(&mut assets, path, edge.min(MAX_EDGE), &cancelled);
        }
        let prefab = format == Format::PrefabRon;
        let file = assets.document(path)?;
        let limit = if format == Format::SceneBinary { MAX_DOCUMENT_BYTES } else { MAX_CANVAS_DOCUMENT_BYTES };
        let bytes = assets::read_file(&file, limit)?;
        let source = if format == Format::SceneBinary {
            let records = me_scene_importer::read_binary_scene_preview(&bytes, MAX_NODES, &cancelled).ok()?;
            Document {
                schema_version: me_scene::SCENE_SCHEMA_VERSION,
                entities: records.into_iter().map(Node::from).collect(),
            }
        } else {
            let text = std::str::from_utf8(&bytes).ok()?.trim_start_matches('\u{feff}');
            ron::Options::default().with_recursion_limit(24).from_str(text).ok()?
        };
        let edge = edge.min(MAX_EDGE);
        let host = if prefab && source.entities.iter().any(|node| node.parent_id.is_none() && node.ui_canvas.is_none() && node.rect_transform.is_some()) {
            assets.prefab_canvas(&file)
        } else { None };
        let fallback = format != Format::SceneBinary && source.canvas_fallback_candidate(prefab)
            && (host.is_some() || bytes.len() as u64 > MAX_DOCUMENT_BYTES || source.entities.len() > MAX_NODES
                || source.entities.iter().any(Node::needs_canvas_fallback)
                || source.entities.iter().filter(|node| node.ui_image.is_some()).count() > assets::MAX_IMAGES);
        if !fallback && bytes.len() as u64 > MAX_DOCUMENT_BYTES { return None; }
        let (placed, order) = source.placements(if fallback { MAX_CANVAS_NODES } else { MAX_NODES })?;
        if fallback {
            assets.enable_canvas_fallback(&cancelled);
            let picture = source.canvas_fallback(prefab, host, &mut assets, &placed, &order, &cancelled)?;
            return render::rasterize(picture, edge, &cancelled);
        }
        if order.iter().copied().any(|index| placed[index].active && source.entities[index].visible_mesh().is_some()) {
            return mesh::render(&source, &placed, &order, prefab, edge, &mut assets, &cancelled);
        }
        let picture = source.picture(prefab, &mut assets, placed, order, &cancelled)?;
        render::rasterize(picture, edge, &cancelled)
    })();
    (result, deps)
}

#[derive(Deserialize)]
struct Document {
    schema_version: u32,
    entities: Vec<Node>,
}

#[derive(Default, Deserialize)]
struct Node {
    stable_id: u64,
    #[serde(default = "active")]
    active: bool,
    #[serde(default)]
    parent_id: Option<u64>,
    #[serde(default)]
    sibling_index: u32,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    #[serde(default)]
    sprite: Option<SpriteRenderer>,
    #[serde(default)]
    camera: Option<Camera3D>,
    #[serde(default)]
    camera_target_texture: Option<IgnoredAny>,
    #[serde(default)]
    camera_stack_2d: Option<IgnoredAny>,
    #[serde(default)]
    virtual_camera_rig_2d: Option<IgnoredAny>,
    #[serde(default)]
    rect_transform: Option<RectTransform>,
    #[serde(default)]
    ui_canvas: Option<SerializedUiCanvas>,
    #[serde(default)]
    ui_image: Option<UiImage>,
    #[serde(default)]
    mesh: Option<me_scene::format::SerializedMeshRenderer>,
    #[serde(default)]
    mesh_textures: Option<me_scene::MeshTextureRefs>,
    #[serde(default)]
    ui_raw_image: Option<IgnoredAny>,
    #[serde(default)]
    ui_text: Option<IgnoredAny>,
    #[serde(default)]
    ui_mask: Option<me_scene::UiMask>,
    #[serde(default)]
    ui_rect_mask_2d: Option<me_scene::RectMask2D>,
    #[serde(default)]
    ui_scroll_rect: Option<IgnoredAny>,
    #[serde(default)]
    layout_group: Option<IgnoredAny>,
    #[serde(default)]
    content_size_fitter: Option<IgnoredAny>,
    #[serde(default)]
    aspect_ratio_fitter: Option<IgnoredAny>,
    #[serde(default)]
    ui_canvas_group: Option<me_scene::CanvasGroup>,
    #[serde(default)]
    sprite_skin_2d: Option<IgnoredAny>,
    #[serde(default)]
    sprite_mask_2d: Option<IgnoredAny>,
    #[serde(default)]
    sorting_group: Option<IgnoredAny>,
    #[serde(default)]
    tilemap: Option<IgnoredAny>,
    #[serde(default)]
    sprite_shape_2d: Option<IgnoredAny>,
    #[serde(default)]
    prefab_link: Option<me_scene::SerializedPrefabLink>,
    #[serde(default)]
    static_mesh_3d: Option<IgnoredAny>,
    #[serde(default)]
    skinned_mesh_3d: Option<IgnoredAny>,
    #[serde(default)]
    lod_group: Option<IgnoredAny>,
    #[serde(default)]
    virtual_camera_2d: Option<IgnoredAny>,
    #[serde(default)]
    animation_player_2d: Option<IgnoredAny>,
    #[serde(default)]
    animator_controller: Option<IgnoredAny>,
    #[serde(default)]
    timeline_player: Option<IgnoredAny>,
    #[serde(default)]
    particle_system_2d: Option<IgnoredAny>,
    #[serde(default)]
    particle_system_3d: Option<IgnoredAny>,
    #[serde(default)]
    scripts: Vec<IgnoredAny>,
    #[serde(default)]
    ui_button: Option<IgnoredAny>,
    #[serde(default)]
    trail_renderer_2d: Option<IgnoredAny>,
    #[serde(default)]
    line_renderer_2d: Option<IgnoredAny>,
    #[serde(default)]
    sprite_ik_2d: Option<IgnoredAny>,
    #[serde(default)]
    shared_sprite_skeleton_2d: Option<IgnoredAny>,
    #[serde(skip)]
    binary_unsupported: bool,
    #[serde(skip)]
    binary_unsupported_mesh: bool,
}

impl From<me_scene::format::BinaryPreviewNode> for Node {
    fn from(record: me_scene::format::BinaryPreviewNode) -> Self {
        Self {
            stable_id: record.stable_id,
            active: record.active,
            parent_id: record.parent_id,
            sibling_index: record.sibling_index,
            translation: record.translation,
            rotation: record.rotation,
            scale: record.scale,
            sprite: record.sprite,
            camera: record.camera,
            camera_target_texture: record.camera_target_texture.then_some(IgnoredAny),
            virtual_camera_2d: record.virtual_camera_2d.then_some(IgnoredAny),
            rect_transform: record.rect_transform,
            ui_canvas: record.ui_canvas,
            ui_image: record.ui_image,
            mesh: record.mesh,
            mesh_textures: record.mesh_textures,
            binary_unsupported: record.unsupported_components,
            binary_unsupported_mesh: record.unsupported_mesh_components,
            ..Self::default()
        }
    }
}

fn active() -> bool { true }

#[derive(Clone, Copy)]
struct Placement {
    parent: Option<usize>,
    world_from_local: Mat4,
    active: bool,
}

#[derive(Clone, Copy)]
struct Canvas {
    rect: CanvasRect,
    from_local: Mat4,
    order: i32,
    screen: bool,
    loose: bool,
    collapsed: bool,
}

impl Node {
    fn visible_mesh(&self) -> Option<&me_scene::format::SerializedMeshRenderer> {
        self.mesh.as_ref().filter(|mesh| mesh.enabled && mesh.cast_shadows != me_render::ShadowCastingMode::ShadowsOnly as u8)
    }

    fn unsupported(&self) -> bool {
        self.visible_mesh().is_some() || self.unsupported_components()
    }

    fn unsupported_components(&self) -> bool {
        self.binary_unsupported || self.sprite_skin_2d.is_some() || self.sprite_mask_2d.is_some() || self.sorting_group.is_some()
            || self.tilemap.is_some() || self.sprite_shape_2d.is_some() || self.prefab_link.is_some()
            || self.camera_stack_2d.is_some() || self.virtual_camera_rig_2d.is_some()
            || self.ui_raw_image.is_some() || self.ui_text.is_some() || self.ui_mask.is_some()
            || self.ui_rect_mask_2d.is_some() || self.ui_scroll_rect.is_some()
            || self.layout_group.is_some() || self.content_size_fitter.is_some()
            || self.aspect_ratio_fitter.is_some() || self.ui_canvas_group.is_some()
    }

    fn transform(&self) -> Option<Mat4> {
        let scale = Vec3::from_array(self.scale);
        let position = Vec3::from_array(self.translation);
        let rotation = Quat::from_array(self.rotation);
        if !position.is_finite() || !scale.is_finite() || !rotation.is_finite() || rotation.length_squared() < 1e-8 { return None; }
        Some(Mat4::from_scale_rotation_translation(scale, rotation.normalize(), position))
    }
}

impl Document {
    fn placements(&self, max_nodes: usize) -> Option<(Vec<Placement>, Vec<usize>)> {
        let count = self.entities.len();
        if !(1..=me_scene::SCENE_SCHEMA_VERSION).contains(&self.schema_version) || count == 0 || count > max_nodes { return None; }
        let ids: HashMap<_, _> = self.entities.iter().enumerate().map(|(index, node)| (node.stable_id, index)).collect();
        if ids.len() != count { return None; }
        let mut children = vec![Vec::new(); count + 1];
        for (index, node) in self.entities.iter().enumerate() {
            let parent = node.parent_id.map_or(Some(count), |id| ids.get(&id).copied())?;
            children[parent].push(index);
        }
        for entries in &mut children { entries.sort_unstable_by_key(|&i| (self.entities[i].sibling_index, i)); }
        let mut stack: Vec<_> = children[count].iter().rev().map(|&index| (index, None, 0usize)).collect();
        let mut order = Vec::with_capacity(count);
        let mut placed = vec![Placement { parent: None, world_from_local: Mat4::IDENTITY, active: false }; count];
        while let Some((index, parent, depth)) = stack.pop() {
            if depth > MAX_DEPTH { return None; }
            let node = &self.entities[index];
            // The thumbnail paints the serialized instance. Never follow a source
            // hint, and never trust a member detached from its declared root.
            if let Some(link) = &node.prefab_link {
                let hint = &link.source.path;
                if hint.is_empty() {
                    link.source.guid?;
                } else if !hint.starts_with("assets/") || hint.contains([':', '\\'])
                    || hint.split('/').any(|part| matches!(part, "" | "." | ".."))
                    || me_project::relative_path(Path::new(hint)).is_err()
                {
                    return None;
                }
                let root = *ids.get(&link.instance_root_id)?;
                let origin = self.entities[root].prefab_link.as_ref()?;
                if origin.instance_root_id != link.instance_root_id || origin.source != link.source { return None; }
                if index != root {
                    let mut ancestor: usize = parent?;
                    while ancestor != root { ancestor = placed[ancestor].parent?; }
                }
            }
            let (matrix, enabled) = parent.map_or((Mat4::IDENTITY, true), |i: usize| (placed[i].world_from_local, placed[i].active));
            let matrix = matrix * node.transform()?;
            if !matrix.is_finite() { return None; }
            placed[index] = Placement { parent, world_from_local: matrix, active: enabled && node.active };
            order.push(index);
            stack.extend(children[index].iter().rev().map(|&i| (i, Some(index), depth + 1)));
        }
        (order.len() == count).then_some((placed, order))
    }

    fn picture(&self, prefab: bool, assets: &mut Assets<'_>, placed: Vec<Placement>, order: Vec<usize>,
        cancelled: &impl Fn() -> bool) -> Option<Picture> {
        let viewport = order.iter().filter(|&&i| placed[i].active).find_map(|&i| {
            let canvas = self.entities[i].ui_canvas?;
            (canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay).then_some(canvas.reference_resolution)
        }).unwrap_or([1280.0, 720.0]);
        if viewport.into_iter().any(|side| !side.is_finite() || !(16.0..=8192.0).contains(&side)) { return None; }
        let viewport = viewport.map(|side| side.round() as u32);
        let camera = if prefab { None } else {
            order.iter().filter(|&&i| placed[i].active && self.entities[i].camera_target_texture.is_none()).find_map(|&i| {
                self.entities[i].camera.filter(|camera| camera.active).map(|camera| (camera, placed[i].world_from_local))
            })
        };
        let mut result = Picture::new(viewport, camera)?;
        let mut canvases: Vec<Option<Canvas>> = vec![None; self.entities.len()];
        let mut bare_image = false;
        let mut regular_sprite = false;
        for (order, index) in order.into_iter().enumerate() {
            if !placed[index].active { continue; }
            if cancelled() { return None; }
            let node = &self.entities[index];
            let pose = placed[index].world_from_local;
            if node.unsupported() { return None; }
            if let Some(sprite) = node.sprite.as_ref().filter(|sprite| sprite.enabled && sprite.color[3] > 0.0) {
                let draw = sprite_draw(assets, sprite, pose, order)?;
                result.draws.push(draw);
                regular_sprite = true;
            }
            let incoming = placed[index].parent.and_then(|parent| canvases[parent]);
            let (canvas, allow_image) = if let Some(canvas) = node.ui_canvas {
                (Some(Canvas::root(canvas, node.rect_transform, pose, viewport)?), true)
            } else if let Some(canvas) = incoming {
                let rect = node.rect_transform.or_else(|| node.ui_image.as_ref().map(|_| RectTransform::default()));
                let canvas = if let Some(rect) = rect {
                    canvas.child(rect, Vec2::new(node.scale[0], node.scale[1]))?
                } else {
                    canvas
                };
                (Some(canvas), rect.is_some())
            } else if prefab && let Some(rect) = node.rect_transform {
                // A loose UI Prefab has no screen owner until instantiation. Fit its own root.
                let local = CanvasRect { min: [0.0; 2], max: rect.size_delta };
                (Some(Canvas { rect: local, from_local: pose, order: 0, screen: false, loose: true, collapsed: false }), true)
            } else {
                (None, false)
            };
            if let Some(image) = node.ui_image.as_ref().filter(|image| image.color[3] > 0.0) {
                if !allow_image || image.draw_mode != SpriteDrawMode::Simple || image.corner_radius > 0.0
                    || image.clip_children || image.linear_gradient.is_some() || image.has_render_texture()
                {
                    return None;
                }
                let canvas = canvas?;
                let size = canvas.rect.size();
                if !size.is_finite() || size.min_element() < 0.0 { return None; }
                if !canvas.collapsed && size.min_element() > 0.0 {
                    bare_image |= canvas.loose;
                    result.draws.push(image_draw(assets, image, canvas, order)?);
                }
            }
            canvases[index] = canvas;
        }
        if bare_image && regular_sprite { return None; }
        Some(result)
    }
}

#[test]
fn screen_match_preview_uses_the_same_area_as_runtime() {
    use me_scene::CanvasScaleMode;
    for (scale_mode, extent) in [(CanvasScaleMode::Expand, [800.0, 2400.0]), (CanvasScaleMode::Shrink, [200.0, 600.0])] {
        let spec = SerializedUiCanvas { reference_resolution: [800.0, 600.0], scale_mode, ..Default::default() };
        let preview = Canvas::root(spec, None, Mat4::IDENTITY, [400, 1200]).unwrap();
        assert_eq!(preview.rect.size().to_array(), extent);
        assert_eq!(preview.from_local.transform_point3(Vec3::new(extent[0], extent[1], 0.0)), Vec3::new(400.0, 1200.0, 0.0));
    }
}

impl Canvas {
    fn root(canvas: SerializedUiCanvas, rect: Option<RectTransform>, pose: Mat4, viewport: [u32; 2]) -> Option<Self> {
        let [width, height] = viewport;
        let screen = canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay;
        let (rect, from_local) = match canvas.render_mode {
            CanvasRenderMode::ScreenSpaceOverlay => {
                let layout = me_ui_bridge::canvas_layout_for_scaler(canvas.scaler(), CanvasViewport::from_target(width, height, 1.0));
                let [sx, sy] = layout.target_scale();
                (layout.root(), Mat4::from_scale(Vec3::new(sx, sy, 1.0)))
            }
            CanvasRenderMode::WorldSpace => {
                let rect = rect.unwrap_or_default();
                let min = -Vec2::from_array(rect.pivot) * Vec2::from_array(rect.size_delta);
                let max = min + Vec2::from_array(rect.size_delta);
                let unit = canvas.world_pixels_per_unit.recip();
                if !unit.is_finite() || unit <= 0.0 { return None; }
                (CanvasRect { min: min.to_array(), max: max.to_array() }, pose * Mat4::from_scale(Vec3::new(unit, unit, 1.0)))
            }
            CanvasRenderMode::ScreenSpaceCamera => return None,
        };
        if !from_local.is_finite() || !rect.size().is_finite() || rect.size().min_element() <= 0.0 { return None; }
        Some(Canvas { rect, from_local, order: canvas.sorting_order, screen, loose: false, collapsed: false })
    }

    fn child(self, rect: RectTransform, scale: Vec2) -> Option<Self> {
        let placed = me_ui_bridge::rect_spec(&rect).solve(self.rect);
        let size = placed.size();
        let pivot = Vec2::from_array(rect.pivot) * size;
        let origin = Vec2::from_array(placed.min) + pivot;
        let local = rect_local_transform(origin, rect.rotation_degrees, scale);
        let from_local = self.from_local * Mat4::from_cols(
            local.x_axis.extend(0.0),
            local.y_axis.extend(0.0),
            Vec4::Z,
            local.z_axis.truncate().extend(0.0).extend(1.0),
        );
        if !size.is_finite() || !from_local.is_finite() { return None; }
        // A descendant of a zero-scale axis has no area even when floating-point
        // matrix products introduce a small nonzero determinant.
        let collapsed = self.collapsed || scale.x == 0.0 || scale.y == 0.0;
        Some(Canvas {
            rect: CanvasRect { min: (-pivot).to_array(), max: (size - pivot).to_array() },
            from_local,
            collapsed,
            ..self
        })
    }
}

fn sprite_draw(assets: &mut Assets<'_>, sprite: &SpriteRenderer, pose: Mat4, order: usize) -> Option<Draw> {
    if sprite.draw_mode != SpriteDrawMode::Simple || sprite.mask_interaction != me_render::SpriteMaskInteraction::None { return None; }
    let texture = assets.texture(&sprite.sprite_path, sprite.sprite_guid, sprite.sprite_slice_id)?;
    let (size, pivot) = texture.as_ref().map_or((Vec2::ONE, Vec2::splat(0.5)), |texture| {
        let [_, _, w, h] = texture.region.rect_px;
        (Vec2::new(w as f32, h as f32) / texture.region.pixels_per_unit, Vec2::from_array(texture.region.pivot))
    });
    let min = -size * pivot;
    let rect = CanvasRect { min: min.to_array(), max: (min + size).to_array() };
    let depth = (pose.w_axis.z * 10_000.0).round() as i32;
    Draw::new(rect, pose, texture, sprite.color, [sprite.flip_x, sprite.flip_y],
        (0, me_render::sorting_layer_rank(&sprite.sorting_layer), sprite.order_in_layer, depth, order))
}

fn image_draw(assets: &mut Assets<'_>, image: &UiImage, canvas: Canvas, order: usize) -> Option<Draw> {
    let texture = assets.texture(&image.sprite_path, image.sprite_guid, image.sprite_slice_id)?;
    let mut rect = canvas.rect;
    if image.preserve_aspect && let Some(texture) = &texture {
        let [_, _, w, h] = texture.region.rect_px;
        let natural = Vec2::new(w as f32, h as f32);
        let half_margin = (rect.size() - natural * (rect.size() / natural).min_element()) * 0.5;
        rect.min = (Vec2::from_array(rect.min) + half_margin).to_array();
        rect.max = (Vec2::from_array(rect.max) - half_margin).to_array();
    }
    let band = if canvas.screen { 2 } else { 1 };
    Draw::new(rect, canvas.from_local, texture, image.color, [false; 2], (band, canvas.order, 0, 0, order))
}
