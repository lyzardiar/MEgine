//! Build ordinary scene records, without storing a renderer, external-project
//! document handle, source file path or editor installation in the runtime.
use super::super::{
    Node, Scene,
    preview::native_spine::{self, Attachment},
};
use super::{catalog::Catalog, components::*, sprites::Sprites};
use me_ecs::{LocalTransform, World};
use me_scene::{
    CanvasGroup, CanvasScaleMode, EntityRecord, RectTransform, SceneAsset, SerializedUiCanvas,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

pub(super) const fn entity_id(index: usize) -> u64 {
    index as u64 + 2
}
pub(super) const HOST_CANVAS: u64 = 1;

// Source nodes use low IDs derived from their serialized object index. Keep
// generated IDs deterministic per component and below JSON's exact integer limit.
pub(super) fn attachment_id(component: usize, slot: usize) -> Result<u64, String> {
    let component = u32::try_from(component).map_err(|_| "Spine component index exceeds u32")?;
    let slot = u16::try_from(slot).map_err(|_| "Spine attachment index exceeds u16")?;
    Ok((1u64 << 48) | (u64::from(component) << 16) | u64::from(slot))
}

pub(super) fn blank_record() -> EntityRecord {
    // Let the engine create all defaults, including the optional fields added
    // by newer versions of the scene format. Only one template per document.
    let mut world = World::new();
    world.spawn(LocalTransform::IDENTITY);
    me_scene::capture_scene_document(&mut world, "")
        .entities
        .pop()
        .expect("one local transform")
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Details {
    pub resolution: [f32; 2],
    pub converted: BTreeMap<&'static str, usize>,
    pub nodes: Vec<Value>,
    pub limitations: Vec<Value>,
}
const BUTTON_HANDLER_NOTE: &str = "Button callbacks require a native handler";

impl Details {
    pub(super) fn bind_button(&mut self, component: usize) {
        self.count("ButtonClickPort");
        self.limitations
            .retain(|item| item["component"] != component || item["reason"] != BUTTON_HANDLER_NOTE);
    }

    fn count(&mut self, name: &'static str) {
        *self.converted.entry(name).or_default() += 1;
    }
    fn note(&mut self, node: &Node, component: usize, reason: impl AsRef<str>) {
        self.limitations
            .push(json!({"node":node.object_index,"component":component,"reason":reason.as_ref()}));
    }
}

fn canvas(record: &mut EntityRecord, resolution: [f32; 2], order: i32) {
    record.rect_transform = Some(RectTransform {
        size_delta: resolution,
        ..Default::default()
    });
    record.ui_canvas = Some(SerializedUiCanvas {
        scale_mode: CanvasScaleMode::Expand,
        reference_resolution: resolution,
        sorting_order: order,
        pixel_perfect: false,
        ..Default::default()
    });
}

pub(super) struct Converter<'a> {
    pub project: &'a Path,
    pub catalog: &'a Catalog,
    pub sprites: Sprites,
    pub script_images: BTreeMap<String, me_script::ScriptImageSprite>,
}

impl Converter<'_> {
    pub(super) fn scene(
        &mut self,
        src: &Scene,
        name: &str,
        mut animated: HashMap<usize, super::skeletons::Display>,
    ) -> Result<(SceneAsset, Details), String> {
        let is_prefab = src.path.to_ascii_lowercase().ends_with(".prefab");
        let root = src.node(src.root).ok_or("Missing scene root")?;
        let mut design = src.design_resolution.unwrap_or_else(|| {
            let size = rect(src, root, [0.5; 2]).size_delta;
            if size.iter().all(|f| *f > 0.) {
                size
            } else {
                [1280., 720.]
            }
        });
        // Reject hostile resolutions before any renderer allocates a backing store.
        if !design
            .iter()
            .all(|n| n.is_finite() && (1.0..=16384.0).contains(n))
        {
            return Err(format!("Invalid design resolution for {}", src.path));
        }
        design = design.map(f32::round);
        let mut report = Details {
            resolution: design,
            ..Default::default()
        };
        let template = blank_record();
        let mut records = Vec::with_capacity(src.nodes.len() + 1);
        let mut parents = HashMap::new();
        let mut sibling: HashMap<usize, u32> = src
            .nodes
            .iter()
            .flat_map(|node| {
                node.children
                    .iter()
                    .enumerate()
                    .map(|(n, child)| (*child, n as u32))
            })
            .collect();
        let synthesize_canvas = is_prefab
            && !src
                .nodes
                .iter()
                .any(|node| component(src, node, "cc.Canvas").is_some());
        if synthesize_canvas {
            let mut host = template.clone();
            host.name = "Canvas".into();
            host.layer = 5;
            host.stable_id = HOST_CANVAS;
            canvas(&mut host, design, 0);
            records.push(host);
            report.count("UiCanvas");
        }
        let camera = super::camera::select(src);
        let mut canvas_order = 0;
        for node in &src.nodes {
            let mut record = template.clone();
            record.stable_id = entity_id(node.object_index);
            record.name = node.name.clone();
            record.parent_id = node
                .parent
                .map(entity_id)
                .or(synthesize_canvas.then_some(HOST_CANVAS));
            record.sibling_index = sibling.get(&node.object_index).copied().unwrap_or_default();
            record.active = node.active;
            record.scale = node.scale;
            record.translation = node.position;
            let q = glam::Quat::from_array(node.rotation);
            if q.is_finite() && q.length_squared() > 0.0 {
                record.rotation = q.normalize().to_array();
            }
            let parent_pivot = node.parent.and_then(|p| parents.get(&p).copied());
            let is_canvas = component(src, node, "cc.Canvas").is_some();
            // Creator commonly parents a camera directly under Canvas. A pure
            // camera leaf has no UI box. Keep its ordinary XYZ transform.
            let lens_only = matches!(camera, Ok((index, _)) if node.components == [index])
                && node.children.is_empty();
            if is_canvas
                || synthesize_canvas
                || (parent_pivot.is_some() && !lens_only)
                || component(src, node, "cc.UITransform").is_some()
            {
                record.layer = 5;
                if is_canvas {
                    canvas(&mut record, design, canvas_order);
                    canvas_order += 1;
                    report.count("UiCanvas");
                } else {
                    let transform = rect(src, node, parent_pivot.unwrap_or([0.5; 2]));
                    record.rect_transform = Some(transform);
                }
                parents.insert(node.object_index, record.rect_transform.unwrap().pivot);
                report.count("RectTransform");
            }
            let attachments =
                self.apply_components(src, node, &mut record, &mut report, &mut animated, &camera)?;
            report.nodes.push(json!({
                "sourceNode":node.object_index, "sourceId":node.id, "entity":record.stable_id,
                "name":node.name,"parent":record.parent_id,"components":node.components,
                "sprite":record.ui_image.as_ref().map(|image| &image.sprite_path)
            }));
            let pivot = record
                .rect_transform
                .map(|rect| rect.pivot)
                .unwrap_or([0.5; 2]);
            let owner = record.stable_id;
            let layer = record.layer;
            records.push(record);
            // A renderer on a Cocos node draws before its authored children.
            // Give the generated slot images the initial sibling indices.
            if !attachments.is_empty() {
                let count =
                    u32::try_from(attachments.len()).map_err(|_| "Too many Spine child images")?;
                for child in &node.children {
                    let index = sibling
                        .get_mut(child)
                        .ok_or("Missing authored child order")?;
                    *index = index.checked_add(count).ok_or("Too many child images")?;
                }
            }
            for (order, (component, slot, mut part)) in attachments.into_iter().enumerate() {
                let mut child = template.clone();
                child.stable_id = attachment_id(component, slot)?;
                child.parent_id = Some(owner);
                child.layer = layer;
                child.sibling_index = order as u32;
                child.name = part.name;
                part.rect.anchor_min = pivot;
                part.rect.anchor_max = pivot;
                let [x, y] = part.rect.anchored_position;
                child.translation = [x, y, 0.0];
                child.rotation =
                    glam::Quat::from_rotation_z(part.rect.rotation_degrees.to_radians()).to_array();
                child.scale = part.scale;
                child.rect_transform = Some(part.rect);
                report.nodes.push(json!({
                    "sourceNode":node.object_index, "sourceComponent":component,
                    "attachment":child.name, "entity":child.stable_id, "parent":owner,
                    "sprite":part.image.sprite_path, "sibling":child.sibling_index
                }));
                child.ui_image = Some(part.image);
                records.push(child);
                report.count("SpineAttachment");
                report.count("RectTransform");
                report.count("UiImage");
            }
        }
        if !animated.is_empty() {
            return Err("Animated skeleton is not in a reachable Canvas".into());
        }
        let scene = SceneAsset {
            schema_version: me_scene::SCENE_SCHEMA_VERSION,
            name: name.into(),
            physics_2d: Default::default(),
            physics_3d: Default::default(),
            audio_startup_snapshot: None,
            entities: records,
        };
        Ok((scene, report))
    }

    fn apply_components(
        &mut self,
        scene: &Scene,
        node: &Node,
        record: &mut EntityRecord,
        report: &mut Details,
        animated: &mut HashMap<usize, super::skeletons::Display>,
        camera: &super::camera::Selection,
    ) -> Result<Vec<(usize, usize, Attachment)>, String> {
        let mut images = Vec::new();
        let mut button_raw = None;
        let mut mask_raw = None;
        let mut widget_raw = None;
        for &i in &node.components {
            let component = scene
                .component(i)
                .ok_or_else(|| format!("Component {i} missing in {}", scene.path))?;
            let raw = &scene.objects[i];
            if !component.enabled {
                report.note(
                    node,
                    i,
                    "Disabled source component, kept in migration map only",
                );
                continue;
            }
            match component.raw_type.as_str() {
                "cc.UITransform"|"cc.Canvas"=>{},
                "sp.Skeleton"=>{
                    if record.rect_transform.is_none() {
                        report.note(node, i, "Skeleton has no native Canvas RectTransform; setup attachments were omitted");
                        continue;
                    }
                    if let Some(display)=animated.remove(&i) {
                        let super::skeletons::Display::Animation(clip) = display else {
                            report.note(node, i, "Setup attachments replaced by an explicitly selected script image");
                            continue;
                        };
                        if record.animation_player_2d.replace(clip.player).is_some(){
                            return Err(format!("Multiple native animations on {}", node.name));
                        }
                        report.count("AnimationPlayer2D");
                        report.note(node,i,"Selected Spine animation sampled as native per-slot ImageFrame tracks. Runtime bone editing and changing skins require a separate port.");
                        images.extend(clip.parts.into_iter().enumerate().map(|(slot,part)|(i,slot,part)));
                        continue;
                    }
                    let (parts, limitation) = native_spine::attachments(
                        self.project, &self.catalog.source, &self.catalog.assets, raw,
                    ).map_err(|error| format!("Failed to import Spine component {i} in {}: {error}", scene.path))?;
                    report.note(node, i, limitation);
                    images.extend(parts.into_iter().enumerate().map(|(slot, part)| (i, slot, part)));
                }
                "cc.Sprite" if record.ui_image.is_none()=>{
                    match self.sprites.import(self.project,&self.catalog.source,&self.catalog.assets,raw){
                        Ok(mut image)=>{
                            image.color=color(&raw["_color"]);
                            image.raycast_target=false;
                            record.ui_image=Some(image);
                            report.count("UiImage");
                        }
                        Err(reason)=>{
                            if let Some(error)=self.sprites.write_failure.take(){return Err(error);}
                            report.note(node,i,reason);
                        }
                    }
                }
                "cc.Label"|"cc.RichText" if record.ui_text.is_none()=>{
                    let rich=component.raw_type=="cc.RichText";
                    label(record,raw,rich);
                    report.count("UiText");
                    if record.content_size_fitter.is_some() { report.count("ContentSizeFitter"); }
                    if rich || !raw["_font"].is_null() || raw["_isBold"]==true || raw["_isItalic"]==true {
                        report.note(node,i,"Native text metrics, markup and font substitution may differ");
                    }
                }
                "cc.UIOpacity"=>{
                    record.ui_canvas_group=Some(CanvasGroup{alpha:number(&raw["_opacity"],255.).clamp(0.,255.)/255.,..Default::default()});
                    report.count("CanvasGroup");
                }
                "cc.Mask"=>mask_raw=Some((i,raw)),
                "cc.Button"=>button_raw=Some((i,raw)),
                "cc.Layout"=>report.note(node,i,"Preserved saved positions, dynamic layout rules need review"),
                "cc.Widget" if widget_raw.is_none()=>widget_raw=Some((i,raw)),
                "cc.Camera" => match *camera {
                    Ok((index, lens)) if index == i => {
                        record.camera = Some(lens);
                        report.count("Camera3D");
                    }
                    Ok(_) => report.note(node, i, "Camera is inactive in the source hierarchy"),
                    Err(reason) => report.note(node, i, reason),
                },
                _ if component.script_path.is_some()=>report.note(node,i,"Script requires a native port; source code was not executed"),
                _=>report.note(node,i,"No native component conversion"),
            }
        }
        if let Some((i, raw)) = widget_raw {
            match super::widgets::apply(scene, node, raw, record, report.resolution) {
                Ok(kind) => report.count(kind),
                Err(reason) => report.note(node, i, reason),
            }
        }
        // Some documents serialize the mask before its sprite. Resolve after
        // the full node so the order cannot silently change the clipping mode.
        if let Some((i, raw)) = mask_raw {
            match mask(record, raw) {
                Ok(()) => report.count(if record.ui_mask.is_some() {
                    "UiMask"
                } else {
                    "RectMask2D"
                }),
                Err(reason) => report.note(node, i, reason),
            }
        }
        if let Some((i, raw)) = button_raw {
            button(record, raw);
            report.count("UiButton");
            if raw["clickEvents"]
                .as_array()
                .is_some_and(|events| !events.is_empty())
                || raw["_clickEvents"]
                    .as_array()
                    .is_some_and(|events| !events.is_empty())
            {
                report.note(node, i, BUTTON_HANDLER_NOTE);
            }
        }
        Ok(images)
    }
}
