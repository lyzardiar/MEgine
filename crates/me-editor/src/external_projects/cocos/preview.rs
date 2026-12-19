mod labels;
mod spine;
pub(super) mod native_spine;
mod raster;
mod drag;
mod mapping;
pub(super) mod textures;
#[cfg(test)]
mod tests;

use std::{collections::{BTreeSet, HashSet}, fmt, sync::{Arc, Mutex}};

use glam::{Mat4, Vec2, Vec3, Vec4};
use image::RgbaImage;
use serde::Serialize;
use serde_json::{Value, json};

use super::super::{Issue, Source};
use super::scene::Node;
use super::{AssetIndex, Scene};
use raster::Sprite;
pub(super) use textures::TextureCache;

const MAX_FRAME_EDGE: f64 = 2048.0;
// Creator excludes Gizmos, Editor, Scene Gizmo, UI 2D and Profiler from the default camera.
const DEFAULT_CAMERA_VISIBILITY: u32 = !((1 << 21) | (1 << 22) | (1 << 24) | (1 << 25) | (1 << 28));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum PreviewStatus { Ready, Partial, Unavailable }

impl PreviewStatus {
    pub(crate) fn label(self) -> &'static str {
        match self { Self::Ready => "READY", Self::Partial => "PARTIAL", Self::Unavailable => "UNAVAILABLE" }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PreviewCamera {
    pub(crate) object_id: String,
    pub(crate) position: [f32; 3],
    pub(crate) half_height: f32,
    pub(crate) design_resolution: [f32; 2],
    pub(crate) visibility: u32,
    pub(crate) clear: [u8; 4],
    pub(crate) viewport: [f32; 4],
    pub(crate) near: f32,
    pub(crate) far: f32,
    #[serde(skip)]
    view: Mat4,
}

#[derive(Debug)]
pub(crate) struct Preview {
    /// Submitted sprites, before camera clipping or the raster sample budget.
    pub(crate) sprite_count: usize,
    pub(crate) label_count: usize,
    pub(crate) spine_layers: usize,
    pub(crate) pixels: Option<RgbaImage>,
    pub(crate) status: PreviewStatus,
    pub(crate) camera: Option<PreviewCamera>,
    pub(crate) issues: Vec<Issue>,
    pub(crate) diagnostic_count: usize,
}

#[derive(Debug)]
pub(crate) struct PreviewSizeError;

impl fmt::Display for PreviewSizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("Preview dimensions must produce 1–2048 device pixels per axis") }
}

impl std::error::Error for PreviewSizeError {}

#[derive(Clone, Debug)]
pub(crate) struct Prepared {
    pub(crate) sprite_count: usize,
    pub(crate) label_count: usize,
    pub(crate) spine_layers: usize,
    pub(crate) status: PreviewStatus,
    pub(crate) issues: Vec<Issue>,
    path: String,
    camera: Option<PreviewCamera>,
    branch: Option<PreviewBranch>,
    sprites: Arc<[Sprite]>,
    /// One node owner per submitted layer, including glyph and skeleton quads.
    owners: Arc<[usize]>,
    /// Lazy per-layer coverage for one pixel size, shared by immutable preview clones.
    coverage: Arc<Mutex<raster::Coverage>>,
    scene_diagnostic_count: usize,
}

impl Prepared {
    /// Hit-test a physical preview pixel, measured from the top left. The clear
    /// color is never selectable. The last visible layer wins in draw order.
    pub(crate) fn pick(&self, dimensions: [u32; 2], point: [f32; 2], hidden: &BTreeSet<usize>) -> Option<usize> {
        frame_size(dimensions[0], dimensions[1], 1.0).ok()?;
        raster::pick(self.camera.as_ref()?, self.visible_layers(hidden), dimensions, point)
    }

    /// Union of this node's nontransparent pixels as [left, top, width, height].
    /// Includes portions behind other owners, so overlapped nodes can be outlined.
    pub(crate) fn owner_bounds(&self, dimensions: [u32; 2], owner: usize, hidden: &BTreeSet<usize>) -> Option<[f32; 4]> {
        if hidden.contains(&owner) { return None; }
        frame_size(dimensions[0], dimensions[1], 1.0).ok()?;
        let camera = self.camera.as_ref()?;
        let mut coverage = self.coverage.lock().unwrap_or_else(|e| e.into_inner());
        coverage.bounds(camera, self.visible_layers(hidden), dimensions, owner)
    }

    fn visible_layers<'a>(&'a self, hidden: &'a BTreeSet<usize>) -> impl Iterator<Item = (usize, usize, &'a Sprite)> {
        self.sprites.iter().zip(self.owners.iter()).enumerate()
            .filter_map(|(index, (sprite, &owner))| (!hidden.contains(&owner)).then_some((index, owner, sprite)))
    }

    pub(crate) fn preview_dimensions(&self) -> [u32; 2] {
        let Some(camera) = &self.camera else { return [320, 240]; };
        let design = Vec2::from_array(camera.design_resolution);
        let scale = (1024.0 / design.max_element()).min(1.0);
        (design * scale).to_array().map(|value| value.round().clamp(1.0, 1024.0) as u32)
    }

    pub(crate) fn render(&self, width: u32, height: u32, dpr: f32) -> Result<Preview, PreviewSizeError> {
        self.render_visible(width, height, dpr, &std::collections::BTreeSet::new())
    }

    pub(crate) fn render_visible(&self, width: u32, height: u32, dpr: f32, hidden: &std::collections::BTreeSet<usize>) -> Result<Preview, PreviewSizeError> {
        let [width, height] = frame_size(width, height, dpr)?;
        let mut frame = Preview {
            sprite_count: self.sprite_count, label_count: self.label_count, spine_layers: self.spine_layers,
            pixels: None, status: self.status, camera: self.camera.clone(), issues: self.issues.clone(),
            diagnostic_count: self.scene_diagnostic_count + self.issues.len(),
        };
        if let Some(camera) = &self.camera {
            let layers = self.visible_layers(hidden).map(|(_, _, sprite)| sprite);
            let (pixels, incomplete) = raster::render(camera, layers, width, height);
            frame.pixels = Some(pixels);
            if incomplete {
                frame.status = PreviewStatus::Partial;
                let mut issue = Issue::new("warning", "LIMIT_EXCEEDED", &self.path);
                issue.property_path = Some("preview.samples".into());
                issue.raw_token = Some(json!({ "max": raster::MAX_SAMPLES }));
                issue.message = Some("Preview sample budget exceeded. Remaining sprites were skipped".into());
                frame.issues.push(issue);
                frame.diagnostic_count += 1;
            }
        }
        Ok(frame)
    }
}

fn frame_size(width: u32, height: u32, dpr: f32) -> Result<[u32; 2], PreviewSizeError> {
    let resolution = [width, height].map(|edge| (f64::from(edge) * f64::from(dpr)).round());
    if !dpr.is_finite() || dpr <= 0.0 || resolution.iter().any(|edge| !(1.0..=MAX_FRAME_EDGE).contains(edge)) { return Err(PreviewSizeError); }
    Ok(resolution.map(|edge| edge as u32))
}

pub(super) fn prepare(scene: &Scene, assets: &AssetIndex, source: &Source, textures: &mut TextureCache) -> Prepared {
    let mut prepared = Prepared {
        status: PreviewStatus::Unavailable, issues: Vec::new(), path: scene.path.clone(), camera: None, branch: None,
        sprite_count: 0, label_count: 0, spine_layers: 0, sprites: Arc::default(), owners: Arc::default(),
        coverage: Arc::default(), scene_diagnostic_count: scene.issues.len(),
    };
    if scene.components.iter().any(|component| component.raw_type == "cc.Sprite")
        && enabled_components(scene, "cc.Sprite").next().is_none() {
        prepared.issues.push(issue(scene, "SPRITES_INACTIVE", None, "cc.Sprite", "All Sprite components are disabled or on inactive nodes", None));
    }
    let Some((camera, branch, canvas_delta, canvas_size)) = prepare_camera(scene, &mut prepared.issues) else { return prepared; };
    let canvas_index = branch.root;
    prepared.branch = Some(branch);
    let mut canvas_branch = HashSet::new();
    let mut labels = labels::Labels::default();
    let mut spines = spine::Spines::default();
    let mut sprites = Vec::new();
    let mut owners = Vec::new();
    for node in &scene.nodes {
        if source.check_cancelled().is_err() { break; }
        if node.object_index != canvas_index && !node.parent.is_some_and(|parent| canvas_branch.contains(&parent)) { continue; }
        canvas_branch.insert(node.object_index);
        if !node.active_in_hierarchy { continue; }
        if node.layer & camera.visibility == 0 { continue; }
        let world = Mat4::from_translation(canvas_delta) * node.world;
        let transform = node.components.iter().copied().find_map(|index| {
            let component = scene.component(index)?;
            (component.raw_type == "cc.UITransform" && component.enabled).then(|| &scene.objects[index])
        });
        for index in &node.components {
            let Some(component) = scene.component(*index) else { continue; };
            if !component.enabled { continue; }
            let raw = &scene.objects[*index];
            if component.raw_type == "sp.Skeleton" {
                let before = sprites.len();
                let report = spines.prepare(raw, world, assets, source, textures, &mut sprites);
                prepared.spine_layers += sprites.len() - before;
                prepared.issues.push(issue(scene, report.code, Some(&component.id), "_skeletonData", &report.message, raw["_skeletonData"].get("__uuid__")));
                continue;
            }
            if component.raw_type == "cc.Label" {
                let result = transform.ok_or("Label requires an enabled UITransform").and_then(|transform| {
                    let size = if node.object_index == canvas_index { canvas_size } else { ui_size(transform) };
                    labels.prepare(raw, size, anchor(transform), world)
                });
                match result {
                    Ok(Some(label)) => {
                        if prepared.label_count == 0 {
                            prepared.issues.push(issue(scene, "LABEL_SYSTEM_FONT", Some(&component.id), "_fontFamily", "Static text uses the host's system fonts and saved layout rectangles", raw.get("_fontFamily")));
                        }
                        if label.missing || label.ignored_effects {
                            let reason = match (label.missing, label.ignored_effects) {
                                (true, true) => "Some glyphs and text effects could not be displayed",
                                (true, _) => "Some glyphs are missing from the available fonts",
                                _ => "Shadow, underline or character spacing was omitted",
                            };
                            prepared.issues.push(issue(scene, "LABEL_PARTIAL", Some(&component.id), "_string", reason, None));
                        }
                        prepared.label_count += 1;
                        sprites.push(label.quad);
                    }
                    Ok(None) => {}
                    Err(message) => prepared.issues.push(issue(scene, "LABEL_UNSUPPORTED", Some(&component.id), "_string", message, None)),
                }
                continue;
            }
            if component.raw_type != "cc.Sprite" { continue; }
            if let Some((property, reason)) = unsupported_sprite(raw) {
                prepared.issues.push(issue(scene, "SPRITE_UNSUPPORTED", Some(&component.id), property, reason, raw.get(property)));
                continue;
            }
            let Some(token) = raw["_spriteFrame"]["__uuid__"].as_str() else {
                prepared.issues.push(issue(scene, "SPRITE_UNSUPPORTED", Some(&component.id), "_spriteFrame", "Sprite has no serialized SpriteFrame UUID", None));
                continue;
            };
            let Some(candidate) = assets.resolve(token) else { continue; };
            let Some(transform) = transform else {
                prepared.issues.push(issue(scene, "SPRITE_UNSUPPORTED", Some(&component.id), "node", "Sprite requires an enabled UITransform", raw.get("node")));
                continue;
            };
            let frame = match textures.frame(assets, source, candidate) {
                Ok(frame) => frame,
                Err(error) => {
                    prepared.issues.push(issue(scene, error.code(), Some(&component.id), "_spriteFrame", error.message(), raw["_spriteFrame"].get("__uuid__")));
                    continue;
                }
            };
            let canvas_override = (node.object_index == canvas_index).then_some(canvas_size);
            let size = canvas_override.unwrap_or_else(|| ui_size(transform));
            if !positive(size) { continue; }
            let mapping = match mapping::Mapping::new(raw, &candidate.meta["userData"], size, frame.size()) {
                Ok(Some(mapping)) => mapping,
                Ok(None) => continue,
                Err((property, reason)) => {
                    prepared.issues.push(issue(scene, "SPRITE_UNSUPPORTED", Some(&component.id), property, reason, raw.get(property)));
                    continue;
                }
            };
            let trimmed = unsigned(raw, "_type", 0) != 0 || flag(raw, "_isTrimmedMode", true);
            let (min, max) = frame.bounds(size, anchor(transform), trimmed);
            if !min.is_finite() || !max.is_finite() || !world.is_finite() { continue; }
            sprites.push(Sprite { frame, world, min, max, mapping, color: color(raw, "_color", [255; 4]) });
            prepared.sprite_count += 1;
        }
        owners.resize(sprites.len(), node.object_index);
    }
    if sprites.is_empty() {
        prepared.issues.push(issue(scene, "PREVIEW_BACKGROUND_ONLY", None, "cc.Sprite", "No supported visual component was submitted. Only the preview background is available", None));
    }
    prepared.status = if scene.issues.iter().all(|issue| issue.severity == "info") && prepared.issues.is_empty() { PreviewStatus::Ready } else { PreviewStatus::Partial };
    prepared.camera = Some(camera);
    prepared.sprites = sprites.into();
    prepared.owners = owners.into();
    prepared
}

#[derive(Clone, Copy, Debug)]
struct PreviewBranch {
    root: usize,
    camera_owner: Option<usize>,
}

type CameraSetup = (PreviewCamera, PreviewBranch, Vec3, Vec2);

fn prefab_camera(scene: &Scene, root: &Node, issues: &mut Vec<Issue>) -> Option<CameraSetup> {
    let transform = root.components.iter().copied().find_map(|index| {
        let component = scene.component(index)?;
        (component.raw_type == "cc.UITransform" && component.enabled).then(|| &scene.objects[index])
    });
    let size = transform.map(ui_size).unwrap_or(Vec2::ZERO);
    if !positive(size) || !root.world.is_finite() || root.world.determinant() == 0.0 {
        issues.push(issue(scene, "PREVIEW_UNAVAILABLE", Some(&root.id), "cc.UITransform", "Prefab preview requires a valid root UI rectangle and invertible transform", None));
        return None;
    }
    // Frame the serialized UI rectangle in prefab-local coordinates, independent of placement.
    let center = (Vec2::splat(0.5) - transform.map(anchor).unwrap_or_default()) * size;
    let position = center.extend(1000.0);
    let view = Mat4::from_translation(-position) * root.world.inverse();
    if !view.is_finite() {
        issues.push(issue(scene, "PREVIEW_UNAVAILABLE", Some(&root.id), "node", "Prefab transform exceeds preview precision", None));
        return None;
    }
    issues.push(issue(scene, "PREFAB_STATIC_PREVIEW", Some(&root.id), "cc.Prefab", "Editor camera frames the prefab root. Uses saved Sprite transforms without runtime layout, scripts or nested prefab expansion", None));
    let camera = PreviewCamera {
        object_id: "preview:prefab".into(), position: position.to_array(), half_height: size.y / 2.0,
        design_resolution: size.to_array(), visibility: u32::MAX, clear: [0; 4],
        viewport: [0.0, 0.0, 1.0, 1.0], near: 0.0, far: 2000.0, view,
    };
    Some((camera, PreviewBranch { root: root.object_index, camera_owner: None }, Vec3::ZERO, size))
}

fn prepare_camera(scene: &Scene, issues: &mut Vec<Issue>) -> Option<CameraSetup> {
    if scene.objects.get(scene.root).is_some_and(|root| root["__type__"] == "cc.Node") {
        return prefab_camera(scene, scene.node(scene.root)?, issues);
    }
    let mut canvases = enabled_components(scene, "cc.Canvas");
    let Some((canvas_node, canvas_index, canvas_id)) = canvases.next() else {
        issues.push(issue(scene, "PREVIEW_UNAVAILABLE", None, "cc.Canvas", "Scene has no active Canvas", None));
        return None;
    };
    if canvases.next().is_some() {
        issues.push(issue(scene, "PREVIEW_UNAVAILABLE", Some(canvas_id), "cc.Canvas", "Multiple canvases are unsupported", None));
        return None;
    }
    let raw_canvas = &scene.objects[canvas_index];
    let canvas_transform = canvas_node.components.iter().copied().find_map(|index| {
        let component = scene.component(index)?;
        (component.raw_type == "cc.UITransform" && component.enabled).then(|| &scene.objects[index])
    });
    let transform_size = canvas_transform.map(ui_size).unwrap_or(Vec2::ZERO);
    let design = scene.design_resolution.map(Vec2::from_array).filter(|value| positive(*value)).or_else(|| positive(transform_size).then_some(transform_size));
    let Some(design) = design else {
        issues.push(issue(scene, "PREVIEW_UNAVAILABLE", Some(canvas_id), "designResolution", "Scene has no valid design resolution or Canvas size", None));
        return None;
    };
    let mut cameras = enabled_components(scene, "cc.Camera");
    let selected = if let Some(index) = object_index(&raw_canvas["_cameraComponent"]) {
        cameras.find(|(_, camera_index, _)| *camera_index == index)
    } else if raw_canvas["_cameraComponent"].is_null() {
        let first = cameras.next();
        if cameras.next().is_none() { first } else { None }
    } else {
        None
    };
    let Some((camera_node, camera_index, camera_id)) = selected else {
        issues.push(issue(scene, "PREVIEW_UNAVAILABLE", Some(canvas_id), "_cameraComponent", "Canvas has no unique active camera", raw_canvas.get("_cameraComponent")));
        return None;
    };
    let camera_value = &scene.objects[camera_index];
    if let Some((property, reason)) = unsupported_camera(camera_value) {
        issues.push(issue(scene, "CAMERA_UNSUPPORTED", Some(camera_id), property, reason, camera_value.get(property)));
        return None;
    }
    if enabled_components(scene, "cc.Camera").any(|(_, index, _)| index != camera_index) {
        issues.push(issue(scene, "CAMERA_UNSUPPORTED", Some(camera_id), "_cameraComponent", "Additional camera passes were skipped", raw_canvas.get("_cameraComponent")));
    }
    let half_height = if flag(raw_canvas, "_alignCanvasWithScreen", true) { design.y / 2.0 } else { number(camera_value, "_orthoHeight", 10.0) };
    let near = number(camera_value, "_near", 1.0);
    let far = number(camera_value, "_far", 1000.0);
    let rect = &camera_value["_rect"];
    let viewport = [number(rect, "x", 0.0), number(rect, "y", 0.0), number(rect, "width", 1.0), number(rect, "height", 1.0)];
    if !half_height.is_finite() || half_height <= 0.0 || !near.is_finite() || !far.is_finite() || near < 0.0 || far <= near || !valid_viewport(viewport) {
        issues.push(issue(scene, "CAMERA_UNSUPPORTED", Some(camera_id), "_rect", "Camera extent, clipping planes or viewport is invalid", camera_value.get("_rect")));
        return None;
    }

    let mut canvas_size = transform_size;
    let mut canvas_delta = Vec3::ZERO;
    for (node, index, id) in enabled_components(scene, "cc.Widget") {
        let widget = &scene.objects[index];
        let flags = unsigned(widget, "_alignFlags", 0);
        if flags == 0 { continue; }
        let parent_is_scene = node.parent.is_some_and(|parent| scene.objects[parent]["__type__"] == "cc.Scene");
        if node.object_index == canvas_node.object_index && parent_is_scene && flags == 45 && widget["_target"].is_null() {
            if let Some((size, delta)) = canvas_transform.and_then(|transform| align_canvas(scene, node.parent?, node.object_index, transform, widget, design)) {
                canvas_size = size;
                canvas_delta = delta;
                continue;
            }
        }
        issues.push(issue(scene, "WIDGET_UNSUPPORTED", Some(id), "_alignFlags", "Only root Canvas edge stretch is applied in the static preview", widget.get("_alignFlags")));
    }

    let mut camera_world = camera_node.world;
    if flag(raw_canvas, "_alignCanvasWithScreen", true) {
        let position = canvas_node.world.w_axis.truncate() + canvas_delta;
        camera_world.w_axis = Vec4::new(position.x, position.y, 1000.0, 1.0);
    } else if within_canvas(scene, camera_node.object_index, canvas_node.object_index) {
        camera_world.w_axis += canvas_delta.extend(0.0);
    }
    let determinant = camera_world.determinant();
    if !determinant.is_finite() || determinant == 0.0 {
        issues.push(issue(scene, "CAMERA_UNSUPPORTED", Some(camera_id), "node", "Camera transform is singular", camera_value.get("node")));
        return None;
    }
    let scale = Vec3::new(camera_world.x_axis.truncate().length(), camera_world.y_axis.truncate().length(), camera_world.z_axis.truncate().length());
    let view = Mat4::from_scale(scale) * camera_world.inverse();
    if !view.is_finite() {
        issues.push(issue(scene, "CAMERA_UNSUPPORTED", Some(camera_id), "node", "Camera transform exceeds preview precision", camera_value.get("node")));
        return None;
    }
    let visibility = camera_value["_visibility"].as_i64().and_then(|value| i32::try_from(value).ok()).map_or_else(|| unsigned(camera_value, "_visibility", DEFAULT_CAMERA_VISIBILITY), |value| value as u32);
    if unsigned(camera_value, "_clearFlags", 7) & 1 == 0 {
        issues.push(issue(scene, "CAMERA_UNSUPPORTED", Some(camera_id), "_clearFlags", "Camera uses a previous-frame background. Preview uses its clear color", camera_value.get("_clearFlags")));
    }
    let camera = PreviewCamera {
        object_id: camera_id.to_owned(), position: camera_world.w_axis.truncate().to_array(), half_height, design_resolution: design.to_array(),
        visibility, clear: color(camera_value, "_color", [0, 0, 0, 255]), viewport, near, far, view,
    };
    Some((camera, PreviewBranch { root: canvas_node.object_index, camera_owner: Some(camera_node.object_index) }, canvas_delta, canvas_size))
}

fn align_canvas(scene: &Scene, parent: usize, node: usize, transform: &Value, widget: &Value, design: Vec2) -> Option<(Vec2, Vec3)> {
    let inset = |side, absolute, extent| number(widget, side, 0.0) * if flag(widget, absolute, true) { 1.0 } else { extent };
    let low = Vec2::new(inset("_left", "_isAbsLeft", design.x), inset("_bottom", "_isAbsBottom", design.y));
    let high = design - Vec2::new(inset("_right", "_isAbsRight", design.x), inset("_top", "_isAbsTop", design.y));
    let raw = &scene.objects[node];
    let scale = Vec2::new(number(&raw["_lscale"], "x", 1.0), number(&raw["_lscale"], "y", 1.0));
    let canvas_size = (high - low) / scale.abs();
    if !positive(canvas_size) { return None; }
    let mut pivot = anchor(transform);
    if scale.x < 0.0 { pivot.x = 1.0 - pivot.x; }
    if scale.y < 0.0 { pivot.y = 1.0 - pivot.y; }
    let origin = Vec2::new(number(&raw["_lpos"], "x", 0.0), number(&raw["_lpos"], "y", 0.0));
    let parent_world = scene.node(parent)?.world;
    let delta = parent_world.transform_vector3((low + pivot * (high - low) - origin).extend(0.0));
    delta.is_finite().then_some((canvas_size, delta))
}

fn within_canvas(scene: &Scene, mut node: usize, canvas: usize) -> bool {
    while node != canvas {
        let Some(parent) = scene.node(node).and_then(|node| node.parent) else { return false; };
        node = parent;
    }
    true
}

fn valid_viewport([x, y, width, height]: [f32; 4]) -> bool {
    x >= 0.0 && y >= 0.0 && width > 0.0 && height > 0.0 && x + width <= 1.000_001 && y + height <= 1.000_001
}

fn enabled_components<'a>(scene: &'a Scene, kind: &'a str) -> impl Iterator<Item = (&'a Node, usize, &'a str)> {
    scene.nodes.iter().filter(|node| node.active_in_hierarchy).flat_map(move |node| node.components.iter().copied().filter_map(move |index| {
        let component = scene.component(index)?;
        (component.enabled && component.raw_type == kind).then_some((node, index, component.id.as_str()))
    }))
}

fn unsupported_sprite(raw: &Value) -> Option<(&'static str, &'static str)> {
    match unsigned(raw, "_type", 0) {
        0 | 1 => {}
        3 if unsigned(raw, "_fillType", 0) <= 1 => {}
        3 => return Some(("_fillType", "Only horizontal and vertical fills are supported")),
        _ => return Some(("_type", "Only simple, sliced and bar-filled Sprites are supported")),
    }
    if !raw["_customMaterial"].is_null() { return Some(("_customMaterial", "Custom materials are skipped")); }
    if !raw["_atlas"].is_null() { return Some(("_atlas", "Sprite atlases are skipped")); }
    if flag(raw, "_useGrayscale", false) { return Some(("_useGrayscale", "Grayscale material mode is skipped")); }
    if unsigned(raw, "_srcBlendFactor", 2) != 2 || unsigned(raw, "_dstBlendFactor", 4) != 4 { return Some(("_srcBlendFactor", "Only standard alpha blending is supported")); }
    None
}

fn unsupported_camera(raw: &Value) -> Option<(&'static str, &'static str)> {
    if unsigned(raw, "_projection", 1) != 0 { return Some(("_projection", "Preview requires an orthographic camera")); }
    if !raw["_targetTexture"].is_null() { return Some(("_targetTexture", "Camera target textures are unsupported")); }
    if flag(raw, "_usePostProcess", false) { return Some(("_usePostProcess", "Camera post process is unsupported")); }
    None
}

fn issue(scene: &Scene, code: &'static str, id: Option<&str>, property: &str, message: &str, token: Option<&Value>) -> Issue {
    let mut issue = Issue::new("warning", code, &scene.path);
    issue.object_id = id.map(str::to_owned);
    issue.property_path = Some(property.to_owned());
    issue.raw_token = token.cloned();
    issue.message = Some(message.into());
    issue
}

#[cfg(test)]
#[test]
fn external_preview_validates_physical_dimensions() {
    assert_eq!(frame_size(320, 240, 2.0).unwrap(), [640, 480]);
    assert_eq!(frame_size(1024, 1024, 2.0).unwrap(), [2048, 2048]);
    for (width, height, dpr) in [(0, 240, 1.0), (320, 0, 1.0), (1025, 1024, 2.0), (320, 240, 0.0), (320, 240, f32::NAN), (320, 240, f32::INFINITY)] {
        assert!(frame_size(width, height, dpr).is_err());
    }
}

#[cfg(test)]
#[test]
fn external_preview_rejects_perspective_camera_without_publishing_pixels() {
    use std::{path::Path, sync::atomic::AtomicBool};

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/external-projects/Cocos385ReadOnlyDemo");
    let mut source = Source::new(&fixture, Arc::new(AtomicBool::new(false))).unwrap();
    source.capture(|_| true).unwrap();
    let assets = AssetIndex::build(&source, &mut Vec::new()).unwrap();
    let asset = assets.entries().iter().find(|asset| asset.kind == "scene").unwrap();
    let mut scene = Scene::read(&source, &assets, asset, Some([320.0, 240.0])).unwrap();
    let camera = scene.components.iter().find(|component| component.raw_type == "cc.Camera").unwrap();
    scene.objects[camera.object_index]["_projection"] = json!(1);

    let prepared = prepare(&scene, &assets, &source, &mut TextureCache::default());
    let frame = prepared.render(320, 240, 1.0).unwrap();
    assert_eq!(frame.status, PreviewStatus::Unavailable);
    assert!(frame.pixels.is_none());
    assert!(frame.camera.is_none());
    assert!(frame.issues.iter().any(|issue| issue.code == "CAMERA_UNSUPPORTED" && issue.raw_token == Some(json!(1))));
}

fn object_index(value: &Value) -> Option<usize> { usize::try_from(value["__id__"].as_u64()?).ok() }
fn number(value: &Value, field: &str, default: f32) -> f32 { value[field].as_f64().map_or(default, |number| number as f32) }
fn unsigned(value: &Value, field: &str, default: u32) -> u32 { value[field].as_u64().and_then(|number| u32::try_from(number).ok()).unwrap_or(default) }
fn flag(value: &Value, field: &str, default: bool) -> bool { value[field].as_bool().unwrap_or(default) }
fn ui_size(transform: &Value) -> Vec2 { let size = &transform["_contentSize"]; Vec2::new(number(size, "width", 0.0), number(size, "height", 0.0)) }
fn anchor(transform: &Value) -> Vec2 { let anchor = &transform["_anchorPoint"]; Vec2::new(number(anchor, "x", 0.5), number(anchor, "y", 0.5)) }
fn positive(vector: Vec2) -> bool { vector.is_finite() && vector.min_element() > 0.0 }

fn color(value: &Value, field: &str, default: [u8; 4]) -> [u8; 4] {
    let rgba = &value[field];
    std::array::from_fn(|index| rgba[["r", "g", "b", "a"][index]].as_u64().and_then(|channel| u8::try_from(channel).ok()).unwrap_or(default[index]))
}
