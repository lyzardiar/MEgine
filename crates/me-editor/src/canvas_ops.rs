//! Canvas and Sprite authoring actions shared by menu, viewport and Hierarchy.

use crate::state::EditorState;
use me_app::App;
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, World};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, SpriteRenderer};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawn, CanvasSpawnParent as Parent};
use me_scene::{RectTransform, SceneOp, SiblingIndex, SiblingOrdinal, TransactionBatch, UiButton, UiCanvas, UiImage, UiText, UiTextAlignH, sibling_sort_key};
use std::path::Path;

pub(crate) mod scrollbar;
pub(crate) mod standard_controls;

#[test]
fn portrait_canvas_frames_the_design_without_overwriting_an_explicit_game_size() {
    use crate::state::GameAspect;
    let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let mut state = EditorState::for_project(temp.path().into(), temp.path().join("assets"));
    let mut app = crate::build_editor_app(true);
    app.world.spawn((UiCanvas::default(), LocalTransform::default(), me_scene::CanvasScaler {
        scale_mode: me_scene::CanvasScaleMode::Expand,
        reference_resolution: [750., 1334.], ..Default::default()
    }));
    state.frame_canvas_document(&mut app);
    assert!(state.scene_is_2d && state.rect_tool);
    assert_eq!(state.game_aspect, GameAspect::Fixed([750, 1334]));
    assert!(state.cam_distance > 16. && state.cam_distance < 23.);
    state.game_aspect = GameAspect::Fixed([800, 600]);
    state.frame_canvas_document(&mut app);
    assert_eq!(state.game_aspect, GameAspect::Fixed([800, 600]));
}

pub(crate) const SORTING_LAYERS: [&str; 5] = ["Background", "Default", "Gameplay", "Foreground", "Overlay2D"];

pub(crate) fn orthographic_camera() -> Camera3D {
    Camera3D {
        projection: CameraProjection::Orthographic, orthographic_size: 5.0,
        clear_flags: CameraClearFlags::SolidColor, clear_color: [0.08, 0.10, 0.15, 1.0], far: 100.0, ..Default::default()
    }
}

pub(crate) fn stretch_rect() -> RectTransform {
    RectTransform { anchor_min: [0.0; 2], anchor_max: [1.0; 2], size_delta: [0.0; 2], ..Default::default() }
}

pub(crate) fn order_key(world: &World, entity: Entity) -> (u32, usize, u32) {
    sibling_sort_key(entity, world.get::<SiblingIndex>(entity), world.get::<SiblingOrdinal>(entity))
}

pub(crate) fn canvas_ancestor(world: &World, entity: Entity) -> Option<Entity> {
    let mut current = Some(entity);
    for _ in 0..world.entities().len() {
        let e = current?;
        if world.get::<UiCanvas>(e).is_some() { return Some(e); }
        current = parent_of(world, e);
    }
    None
}

fn parent_of(world: &World, entity: Entity) -> Option<Entity> {
    world.get::<ParentEntity>(entity).map(|parent| parent.0)
}

pub(crate) fn siblings(world: &World, parent: Option<Entity>) -> Vec<Entity> {
    let mut siblings: Vec<_> = world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id())
        .filter(|&e| world.get::<me_scene::TransientSceneEntity>(e).is_none() && (world.get::<LocalTransform>(e).is_some() || world.get::<me_ecs::tilemap::Tilemap>(e).is_some()) && parent_of(world, e) == parent).collect();
    siblings.sort_unstable_by_key(|&e| order_key(world, e));
    siblings
}

pub(crate) fn next_sibling(world: &World, parent: Option<Entity>) -> u32 {
    siblings(world, parent).last().map_or(0, |&e| order_key(world, e).0.saturating_add(1))
}

pub(crate) fn root_canvas(world: &World) -> CanvasSpawn {
    CanvasSpawn {
        name: "Canvas".into(), layer: 5, sibling_index: next_sibling(world, None),
        components: vec![Edit::Rect(Some(stretch_rect())), Edit::Canvas(Some(UiCanvas::default()))],
        ..Default::default()
    }
}

pub(crate) fn active_canvas(app: &App) -> Option<Entity> {
    first_active_canvas(app, |_| true)
}

fn first_active_canvas(app: &App, matches: impl Fn(&UiCanvas) -> bool) -> Option<Entity> {
    app.world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id())
        .filter(|&e| app.world.get::<UiCanvas>(e).is_some_and(&matches) && EditorState::is_entity_active(app, e))
        .min_by_key(|&e| order_key(&app.world, e))
}

pub(crate) fn image_asset(path: &Path) -> bool {
    mesh_texture_asset(path) || path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("tga"))
}

// Keep this list in sync with me_asset::mesh_texture's supported source formats.
pub(crate) fn mesh_texture_asset(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ["png", "jpg", "jpeg", "webp"].iter().any(|value| ext.eq_ignore_ascii_case(value)))
}

pub(crate) fn project_drag_asset(state: &EditorState, node: &str) -> Option<crate::state::DiskAssetEntry> {
    if let Some(index) = node.strip_prefix("ProjItem_") {
        return state.project_item(index.parse::<usize>().ok()?);
    }
    let index = node.strip_prefix("AssetRow_").or_else(|| node.strip_prefix("ProjDir_"))?.parse::<usize>().ok()?;
    state.asset_index.get(index).cloned()
}

impl EditorState {
    pub(crate) fn set_rect_tool(&mut self, on: bool) {
        self.rect_tool = on;
        if on { self.skin2d.brush.exit(); crate::tile_palette::deactivate_tool(self, "Rect Tool selected"); self.scene_is_2d = true; }
    }

    pub(crate) fn select_scene_rect_tool(&mut self) {
        if !self.scene_is_2d {
            self.status_message = "Switch Scene to 2D to use the Rect Tool.".into();
        } else if !crate::gizmo_drag::block_multi_transform_tool(self) {
            self.set_rect_tool(true);
        }
    }

    pub(crate) fn frame_2d_scene(&mut self) {
        self.set_rect_tool(true);
        self.scene_is_iso = false;
        self.cam_target = Vec3::ZERO;
        self.cam_distance = 16.0;
    }

    // Canvas-only documents do not need a synthetic scene camera. Frame the
    // overlay plane using the same units as me_ui_bridge::overlay_plane.
    pub(crate) fn frame_canvas_document(&mut self, app: &mut App) {
        use crate::state::GameAspect;
        let Some(root) = me_ui_bridge::first_active_overlay(&mut app.world) else { return; };
        self.frame_2d_scene();
        let Some(scaler) = app.world.get::<me_scene::CanvasScaler>(root) else { return; };
        if scaler.scale_mode == me_scene::CanvasScaleMode::ConstantPixelSize { return; }
        let design = scaler.reference_resolution.map(|side| side.round() as u32);
        if crate::game_input::resolution::validate(design, crate::game_input::game_viewport_metrics(&app.world).texture_limit).is_err() { return; }
        if self.game_aspect == GameAspect::Free && self.last_valid_game_slot.is_none() && design[1] > design[0] {
            self.game_aspect = GameAspect::Fixed(design);
            crate::game_input::resolution::sync(&mut app.world, self.game_aspect);
        }
        let viewport = self.canvas_reference(&mut app.world).window_slot;
        let half = Vec3::new(viewport.width * 0.005, viewport.height * 0.005, 0.);
        self.frame_world_points(&[-half, half], 1.25, 1.6);
    }

    pub(crate) fn new_2d_scene(&mut self, app: &mut App) {
        if let Err(message) = crate::scene_leave::check_replacement(self, app) { self.log("WARN", message); return; }
        if self.is_playing { self.exit_play_mode(app); }
        if crate::state::audio::importer::guard(self, crate::state::audio::importer::Deferred::Command("New2DSceneBtn".into())) { return; }
        self.close_scene_audio(app);
        self.warn_scene_replacement(app);
        crate::scene_ops::reset_physics_worlds(app);
        let scene = new_2d_template();
        me_scene::restore_scene_snapshot(&mut app.world, &scene);
        self.reset_scene_editor_state(app);
        self.active_scene_name = "NewScene2D.mscene.ron".into();
        self.active_scene_path = None;
        self.frame_2d_scene();
        self.cam_distance = 12.0;
        self.select_by_name(app, "Main Camera 2D");
        app.tick_edit_only();
        self.log("INFO", "Created 2D scene");
    }

    pub(crate) fn place_sprite(&mut self, app: &mut App, path: &Path, position: Option<Vec3>, parent: Option<Entity>) {
        self.place_sprite_slice(app, path, position, parent, self.project_sprite_slice);
    }

    pub(crate) fn place_sprite_slice(&mut self, app: &mut App, path: &Path, position: Option<Vec3>, parent: Option<Entity>, slice_id: u32) {
        if !image_asset(path) { return; }
        if let Some(reference) = crate::inspector_2d_actions::load_sprite_reference(self, path, slice_id)
            && let Some(guid) = reference.guid {
            self.create_canvas_object(app, "Sprite", Some((guid, reference.path, slice_id)), position, parent);
        }
    }

    pub(crate) fn create_canvas_object(&mut self, app: &mut App, kind: &str, sprite: Option<(AssetGuid, String, u32)>, position: Option<Vec3>, dropped_parent: Option<Entity>) {
        let ui_drop = kind == "Sprite" && dropped_parent.and_then(|e| canvas_ancestor(&app.world, e)).is_some();
        let kind = if ui_drop { "Image" } else { kind };
        let mut records = Vec::new();
        let selected_index = match kind {
            "Canvas" => { records.push(root_canvas(&app.world)); 0 }
            "Sprite" | "Sprite Mask" | "Camera2D" | "MainCamera2D" => {
                if kind == "Sprite Mask" && self.is_playing { return; }
                let mut record = CanvasSpawn { sibling_index: next_sibling(&app.world, dropped_parent), parent: dropped_parent.map(Parent::Existing), ..Default::default() };
                let at = if matches!(kind, "Camera2D" | "MainCamera2D") { Vec3::new(0.0, 0.0, 10.0) } else {
                    let point = position.unwrap_or(self.cam_target);
                    if dropped_parent.is_some() { Vec3::ZERO } else { Vec3::new(self.snap_val(point.x, false), self.snap_val(point.y, false), 0.0) }
                };
                record.local.translation = at.to_array();
                if kind == "Sprite" {
                    let (guid, path, slice_id) = sprite.map_or((None, String::new(), 0), |(guid, path, slice_id)| (Some(guid), path, slice_id));
                    record.name = if path.is_empty() { format!("Sprite_{}", app.world.entities().len()) } else {
                        Path::new(&path).file_stem().unwrap_or_default().to_string_lossy().into_owned()
                    };
                    record.components.push(Edit::Sprite(Some(SpriteRenderer { sprite_guid: guid, sprite_path: path, sprite_slice_id: slice_id, ..Default::default() })));
                } else if kind == "Sprite Mask" {
                    record.name = kind.into();
                    record.components.push(Edit::SpriteMask2D(Some(me_render::SpriteMask2D::default())));
                } else {
                    record.name = if kind == "MainCamera2D" { "Main Camera 2D" } else { "Camera 2D" }.into();
                    record.components.push(Edit::Camera(Some(orthographic_camera())));
                }
                records.push(record);
                0
            }
            "Panel" | "Image" | "RawImage" | "Text" | "Button" | "HBox" | "VBox" | "Grid" => {
                let layout_kind = crate::canvas_layout_actions::kind_named(kind);
                let parent = dropped_parent.or(self.selected)
                    .filter(|&e| canvas_ancestor(&app.world, e).is_some())
                    .or_else(|| active_canvas(app));
                let hierarchy_parent = parent.map_or_else(|| {
                    records.push(root_canvas(&app.world));
                    Parent::Earlier(0)
                }, Parent::Existing);
                let selected = records.len();
                let mut rect = RectTransform::default();
                let mut components = Vec::new();
                match kind {
                    "RawImage" => components.push(Edit::RawImage(Some(me_scene::UiRawImage::default()))),
                    "Text" => {
                        rect.size_delta = [200.0, 40.0];
                        components.push(Edit::Text(Some(UiText::default())));
                    }
                    _ => {
                        let mut image = UiImage::default();
                        if let Some(kind) = layout_kind {
                            let under_layout = parent.and_then(|entity| app.world.get::<me_scene::UiLayoutGroup>(entity)).is_some_and(|group| group.enabled);
                            rect = if under_layout { RectTransform { size_delta: [200.0, 120.0], ..Default::default() } } else { stretch_rect() };
                            image.color = [0.12, 0.15, 0.22, 0.5];
                            image.raycast_target = false;
                            components.push(Edit::LayoutGroup(Some(me_scene::UiLayoutGroup { kind, ..Default::default() })));
                        } else if kind == "Panel" {
                            rect = stretch_rect();
                            image.color = [0.12, 0.15, 0.22, 0.85];
                            image.corner_radius = 8.0;
                        } else if kind == "Button" {
                            rect.size_delta = [200.0, 52.0];
                            image.color = [0.15, 0.39, 0.92, 1.0];
                            image.corner_radius = 8.0;
                            components.push(Edit::Button(Some(UiButton::default())));
                        }
                        if let Some((guid, path, slice_id)) = sprite {
                            let full = self.project_root.join(&path);
                            if let Ok((w, h)) = image::image_dimensions(&full) {
                                let size = crate::canvas_preview::asset_meta(&full).and_then(|meta| meta.sprite.region([w, h], slice_id).ok())
                                    .map_or([w, h], |part| [part.rect_px[2], part.rect_px[3]]);
                                rect.size_delta = size.map(|value| value as f32);
                            }
                            image.sprite_guid = Some(guid);
                            image.sprite_path = path;
                            image.sprite_slice_id = slice_id;
                        }
                        components.push(Edit::Image(Some(image)));
                    }
                }
                components.insert(0, Edit::Rect(Some(rect)));
                records.push(CanvasSpawn {
                    name: layout_kind.map_or_else(|| if kind == "RawImage" { "Raw Image".into() } else { kind.into() }, |layout| format!("{} Group", crate::canvas_layout_actions::KINDS[crate::canvas_layout_actions::kind_index(layout)])),
                    parent: Some(hierarchy_parent), layer: 5,
                    sibling_index: parent.map_or(0, |e| next_sibling(&app.world, Some(e))), components, ..Default::default()
                });
                if kind == "Button" {
                    let label = UiText { text: "Button".into(), h_align: UiTextAlignH::Center, ..Default::default() };
                    records.push(CanvasSpawn { name: "Label".into(), parent: Some(Parent::Earlier(selected)), layer: 5,
                        components: vec![Edit::Rect(Some(stretch_rect())), Edit::Text(Some(label))], ..Default::default() });
                }
                selected
            }
            _ => return,
        };
        if let Some(entities) = self.commit_tx(app, TransactionBatch { label: format!("Create {kind}"), ops: vec![SceneOp::SpawnCanvas(records)] }) {
            let entity = entities[selected_index];
            if let Some(parent) = parent_of(&app.world, entity) { self.collapsed_nodes.remove(&parent.to_bits()); }
            self.select_entity(Some(entity), app);
            if kind != "MainCamera2D" { self.set_rect_tool(true); }
        }
    }

    fn create_ui_mask(&mut self, app: &mut App) {
        if self.is_playing { return; }
        let world = &app.world;
        let parent = self.selected.filter(|&e| canvas_ancestor(world, e).is_some() && Self::is_entity_active(app, e)).or_else(|| active_canvas(app));
        let mut records = Vec::new();
        let target = parent.map_or_else(|| { records.push(root_canvas(world)); Parent::Earlier(0) }, Parent::Existing);
        if parent.is_none() { append_event_system(world, &mut records, true); }
        let index = records.len();
        records.push(control_node("Mask", target, RectTransform { size_delta: [160.0; 2], ..Default::default() },
            vec![Edit::Image(Some(UiImage::default())), Edit::UiMask(Some(me_scene::UiMask::default()))]));
        records[index].sibling_index = parent.map_or(0, |entity| next_sibling(world, Some(entity)));
        if let Some(entities) = self.commit_tx(app, TransactionBatch { label: "Create Mask".into(), ops: vec![SceneOp::SpawnCanvas(records)] }) {
            let owner = entities[index];
            if let Some(parent) = parent_of(&app.world, owner) { self.collapsed_nodes.remove(&parent.to_bits()); }
            self.select_entity(Some(owner), app);
            self.set_rect_tool(true);
        }
    }

    pub(crate) fn canvas_control_menu(&mut self, app: &mut App, command: &str) -> bool {
        if self.inspected_entity().is_some_and(|entity| scrollbar::mount_blocker(self, &app.world, entity, command).is_some()) { return true; }
        match command {
            crate::inspector_virtual_list_actions::CREATE => crate::inspector_virtual_list_actions::create(self, app),
            "Menu_CreateUiMask" => { self.scene_ctx_point_2d.take(); self.create_ui_mask(app); }
            "Menu_CreateUiScrollView" | "Menu_CreateUiInputField" | crate::canvas_layout_actions::content_fit::CREATE => {
                let auto_fit = command == crate::canvas_layout_actions::content_fit::CREATE;
                if auto_fit && self.is_playing { return true; }
                self.scene_ctx_point_2d.take();
                self.create_canvas_control(app, command != "Menu_CreateUiInputField", auto_fit);
            }
            "Btn_SceneToggleMaskClip" => self.scene_mask_clip = !self.scene_mask_clip,
            crate::viewport_tabs::canvas_image_mask_gizmos::TOGGLE => return crate::viewport_tabs::canvas_image_mask_gizmos::toggle(self),
            _ => return standard_controls::handle_command(command, self, app),
        }
        true
    }

    fn create_canvas_control(&mut self, app: &mut App, scroll: bool, auto_fit: bool) {
        use me_scene::{CanvasBindingSlot as Slot, RectMask2D, ScrollRect};
        use me_scene::transaction::CanvasEntityTarget::Spawned;
        let world = &app.world;
        let mut records = Vec::new();
        let existing_parent = self.selected.filter(|&e| canvas_ancestor(world, e).is_some()).or_else(|| active_canvas(app));
        let parent = existing_parent.map_or_else(|| {
            records.push(root_canvas(world));
            Parent::Earlier(0)
        }, Parent::Existing);
        // The editor host routes Canvas events globally. The authored root keeps the template hierarchy explicit.
        append_event_system(world, &mut records, existing_parent.is_none());
        let owner = records.len();
        let title = if auto_fit { "Auto-Fit Scroll View" } else if scroll { "Scroll View" } else { "InputField" };
        let (size, color, control) = if scroll {
            ([240.0, 180.0], rgba(0x1B1F27D9), Edit::ScrollRect(Some(ScrollRect::default())))
        } else {
            // A neutral Image keeps the authored state swatches true to the background.
            ([220.0, 36.0], [1.0; 4], Edit::InputField(Some(input_field_defaults())))
        };
        let background = UiImage { color, corner_radius: if scroll { 0.0 } else { 4.0 }, ..Default::default() };
        records.push(control_node(title, parent, RectTransform { size_delta: size, ..Default::default() }, vec![Edit::Image(Some(background)), control]));
        records[owner].sibling_index = existing_parent.map_or(0, |e| next_sibling(world, Some(e)));
        let mut bindings = Vec::new();
        if scroll {
            records.push(control_node("Viewport", Parent::Earlier(owner), stretch_rect(), vec![Edit::RectMask2D(Some(RectMask2D::default()))]));
            let mut content = scroll_content(Parent::Earlier(owner + 1));
            if auto_fit {
                use crate::canvas_layout_actions::content_fit as fit;
                content.components.extend([Edit::LayoutGroup(Some(fit::auto_content_group())), Edit::ContentSizeFitter(Some(fit::AUTO_CONTENT_FITTER))]);
            }
            records.push(content);
            bindings.extend([(Slot::ScrollViewport, owner + 1), (Slot::ScrollContent, owner + 2)]);
        } else {
            records.push(input_text_area(Parent::Earlier(owner)));
            records.push(input_text_node(Parent::Earlier(owner + 1), true, ""));
            records.push(input_text_node(Parent::Earlier(owner + 1), false, ""));
            bindings.extend([(Slot::InputPlaceholder, owner + 2), (Slot::InputText, owner + 3)]);
        }
        let mut ops = vec![SceneOp::SpawnCanvas(records)];
        ops.extend(bindings.into_iter().map(|(slot, target)| SceneOp::BindCanvasControl { owner: Spawned(owner), slot, target: Some(Spawned(target)) }));
        if let Some(entities) = self.commit_tx(app, TransactionBatch { label: format!("Create {title}"), ops }) {
            let entity = entities[owner];
            let mut ancestor = Some(entity);
            while let Some(e) = ancestor {
                self.collapsed_nodes.remove(&e.to_bits());
                ancestor = parent_of(&app.world, e);
            }
            self.collapsed_nodes.remove(&entities[owner + 1].to_bits());
            self.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
            self.select_entity(Some(entity), app);
            self.set_rect_tool(true);
        }
    }

    pub(crate) fn attach_orphan_to_canvas(&mut self, app: &mut App, entity: Entity) {
        let parent = active_canvas(app).or_else(|| {
            self.create_canvas_object(app, "Canvas", None, None, None);
            self.selected
        }).filter(|&parent| parent != entity && app.world.get::<UiCanvas>(parent).is_some());
        if let Some(parent) = parent {
            self.reparent_entity(entity, Some(parent), app);
            self.select_entity(Some(entity), app);
        }
    }

    pub(crate) fn move_sibling(&mut self, app: &mut App, delta: isize) {
        if self.block_single_entity_action() { return; }
        let Some(entity) = self.selected else { return };
        let parent = parent_of(&app.world, entity);
        let siblings = siblings(&app.world, parent);
        let Some(index) = siblings.iter().position(|&e| e == entity) else { return };
        let Some(next) = index.checked_add_signed(delta).filter(|&i| i < siblings.len()) else { return };
        crate::hierarchy_reparent::place(self, app, entity, parent, next);
    }

    pub(crate) fn drop_sibling(&mut self, app: &mut App, entity: Entity, target: Entity, after: bool) {
        let parent = parent_of(&app.world, target);
        let siblings = siblings(&app.world, parent);
        let Some(index) = siblings.into_iter().filter(|&e| e != entity).position(|e| e == target) else { return };
        crate::hierarchy_reparent::place(self, app, entity, parent, index + usize::from(after));
    }
}

pub(crate) fn append_event_system(world: &World, records: &mut Vec<CanvasSpawn>, created_canvas: bool) {
    if !world.archetypes().iter().flat_map(|a| a.entities()).any(|entry| {
        let entity = entry.id();
        parent_of(world, entity).is_none() && world.get::<me_scene::SceneName>(entity).is_some_and(|name| name.0 == "EventSystem")
    }) {
        records.push(CanvasSpawn { name: "EventSystem".into(), sibling_index: next_sibling(world, None).saturating_add(u32::from(created_canvas)), ..Default::default() });
    }
}

pub(crate) const fn rgba(hex: u32) -> [f32; 4] {
    [((hex >> 24) & 255) as f32 / 255.0, ((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0]
}

pub(crate) fn control_node(name: &str, parent: Parent, rect: RectTransform, mut components: Vec<Edit>) -> CanvasSpawn {
    components.insert(0, Edit::Rect(Some(rect)));
    CanvasSpawn { name: name.into(), parent: Some(parent), layer: 5, components, ..Default::default() }
}

pub(crate) fn scroll_content(parent: Parent) -> CanvasSpawn {
    let rect = RectTransform { anchor_min: [0.0, 1.0], anchor_max: [1.0, 1.0], pivot: [0.5, 1.0], size_delta: [0.0, 300.0], ..Default::default() };
    control_node("Content", parent, rect, vec![])
}

pub(crate) fn input_text_area(parent: Parent) -> CanvasSpawn {
    let rect = RectTransform { size_delta: [-20.0, -12.0], ..stretch_rect() };
    control_node("Text Area", parent, rect, vec![Edit::RectMask2D(Some(me_scene::RectMask2D::default()))])
}

pub(crate) fn input_field_defaults() -> me_scene::UiInputField {
    me_scene::UiInputField {
        normal_color: rgba(0x111720FF),
        focused_color: rgba(0x1F3148FF),
        disabled_color: rgba(0x14171CD9),
        ..Default::default()
    }
}

pub(crate) fn input_text_node(parent: Parent, placeholder: bool, value: &str) -> CanvasSpawn {
    let (name, text, color) = if placeholder { ("Placeholder", "Enter text...", rgba(0xCBD5E1FF)) } else { ("Text", value, rgba(0xF4F7FBFF)) };
    let text = UiText { text: text.into(), color, font_size: 18.0, wrap: false, raycast_target: false, ..Default::default() };
    let mut node = control_node(name, parent, stretch_rect(), vec![Edit::Text(Some(text))]);
    node.sibling_index = u32::from(!placeholder);
    node
}

pub(crate) fn edit_op(entity: Entity, component: Edit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

pub(crate) fn edit_components(state: &mut EditorState, app: &mut App, entity: Entity, label: &str, edits: impl IntoIterator<Item = Edit>) {
    let ops = edits.into_iter().map(|edit| edit_op(entity, edit)).collect();
    state.commit_tx(app, TransactionBatch { label: label.into(), ops });
}

pub(crate) fn new_2d_template() -> me_scene::SceneAsset {
    let mut world = World::new();
    let mut local = LocalTransform::default();
    local.translation[2] = 10.0;
    world.spawn((me_scene::SceneName("Main Camera 2D".into()), local, orthographic_camera(), me_audio::AudioListener::default(), SiblingIndex(0)));
    me_scene::capture_scene_snapshot(&mut world, "NewScene2D")
}
