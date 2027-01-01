use crate::{
    canvas_layout_actions as layout,
    inspector_2d::adaptive::{DRAW, TILE},
    inspector_canvas_control_actions::{Control, menu as canvas_control_menu},
    inspector_graphic_effects::Kind,
    render_texture_actions::CAMERA_MENU_MAIN_DISPLAY,
    state::{CompKind, EditorState, OpenMenu},
};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};

const COPY: &str = "CompCtx_Copy";
const PASTE: &str = "CompCtx_Paste";
const RESET: &str = "CompCtx_Reset";
const REMOVE: &str = "CompCtx_Remove";
const PASTE_NEW: &str = "CompCtx_PasteNew";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Source {
    Component(CompKind),
    Named(OpenMenu, &'static str),
}

pub(crate) struct MenuOwner {
    entity: Entity,
    source: Source,
    targets: Option<Box<[Entity]>>,
}

impl MenuOwner {
    pub(crate) fn context_revision(state: &EditorState) -> u64 {
        state.inspector_order.menu_id()
    }

    pub(super) fn component(entity: Entity, kind: CompKind) -> Self {
        Self {
            entity,
            source: Source::Component(kind),
            targets: None,
        }
    }

    pub(crate) fn shared_component(state: &EditorState, kind: CompKind) -> Option<Self> {
        Self::shared(state, Source::Component(kind))
    }

    pub(crate) fn bind_shared_picker(state: &mut EditorState, menu: OpenMenu, anchor: &'static str) {
        let owner = Self::shared(state, Source::Named(menu, anchor));
        bind_menu(state, menu, anchor, owner);
    }

    fn shared(state: &EditorState, source: Source) -> Option<Self> {
        state.active_inspected_entity().map(|entity| Self { entity, source, targets: Some(state.inspected_entities().into()) })
    }

    fn target_current(&self, state: &EditorState) -> bool {
        match &self.targets {
            Some(targets) => targets.as_ref() == state.inspected_entities(),
            None => state.inspected_entities() == [self.entity] && state.inspected_entity() == Some(self.entity),
        }
    }

    fn matches_popup(&self, state: &EditorState) -> bool {
        match self.source {
            Source::Component(kind) => {
                state.open_menu == OpenMenu::CompContext && state.context_comp == Some(kind)
            }
            Source::Named(menu, anchor) => {
                state.open_menu == menu
                    && if menu == OpenMenu::CanvasPicker {
                        state.canvas_picker.as_deref() == Some(anchor)
                            && (anchor != crate::inspector_image_fill::gradient::MENU || state.context_comp == Some(CompKind::UiImage))
                    } else {
                        state.context_anchor_id == anchor
                    }
            }
        }
    }

    pub(super) fn has_component(&self, state: &EditorState, app: &App) -> bool {
        let targets = self.targets.as_deref().unwrap_or(std::slice::from_ref(&self.entity));
        targets.iter().all(|&entity| self.has_component_on(state, app, entity))
    }

    fn has_component_on(&self, state: &EditorState, app: &App, entity: Entity) -> bool {
        let world = &app.world;
        match self.source {
            Source::Component(kind) => match kind {
                CompKind::Transform => world.get::<LocalTransform>(entity).is_some(),
                CompKind::Sprite => world.get::<me_render::SpriteRenderer>(entity).is_some(),
                CompKind::UiImage => world.get::<me_scene::UiImage>(entity).is_some(),
                CompKind::UiRawImage => world.get::<me_scene::UiRawImage>(entity).is_some(),
                CompKind::UiText => world.get::<me_scene::UiText>(entity).is_some(),
                CompKind::UiButton => world.get::<me_scene::UiButton>(entity).is_some(),
                CompKind::UiCanvas => world.get::<me_scene::UiCanvas>(entity).is_some(),
                CompKind::CanvasScaler => world.get::<me_scene::CanvasScaler>(entity).is_some(),
                CompKind::CanvasGroup => world.get::<me_scene::CanvasGroup>(entity).is_some(),
                CompKind::UiMask => world.get::<me_scene::UiMask>(entity).is_some(),
                CompKind::LayoutElement => world.get::<me_scene::UiLayoutElement>(entity).is_some(),
                CompKind::LayoutGroup => world.get::<me_scene::UiLayoutGroup>(entity).is_some(),
                CompKind::ContentSizeFitter => world.get::<me_scene::ContentSizeFitter>(entity).is_some(),
                CompKind::AspectRatioFitter => world.get::<me_scene::AspectRatioFitter>(entity).is_some(),
                CompKind::Standard(control) => control.present(world, entity),
                CompKind::CanvasControl(control) => control.present(world, entity),
                CompKind::MeshFilter | CompKind::MeshRenderer | CompKind::Material => {
                    world.get::<me_render::MeshRenderer>(entity).is_some()
                }
                CompKind::DirectionalLight => {
                    world.get::<me_render::DirectionalLight>(entity).is_some()
                }
                CompKind::PointLight => world.get::<me_render::PointLight>(entity).is_some(),
                CompKind::SpotLight => world.get::<me_render::SpotLight>(entity).is_some(),
                CompKind::Light2D => world.get::<me_render::Light2D>(entity).is_some(),
                CompKind::ShadowCaster2D => {
                    world.get::<me_render::ShadowCaster2D>(entity).is_some()
                }
                CompKind::Camera => world.get::<me_render::Camera3D>(entity).is_some(),
                CompKind::RigidBody => world.get::<me_physics::RigidBody3D>(entity).is_some(),
                CompKind::Collider => world.get::<me_physics::Collider3D>(entity).is_some(),
                CompKind::CharacterController3D => world.get::<me_physics::CharacterController3D>(entity).is_some(),
                CompKind::RigidBody2D => world.get::<me_physics::RigidBody2D>(entity).is_some(),
                CompKind::Collider2D => world.get::<me_physics::Collider2D>(entity).is_some(),
                CompKind::AudioSource => {
                    crate::state::audio::actions::source(app, entity).is_some()
                }
                CompKind::AudioListener => world.get::<me_audio::AudioListener>(entity).is_some(),
                CompKind::Decal => world.get::<me_render::DecalProjector>(entity).is_some(),
                CompKind::Timeline => {
                    crate::legacy_animation::timeline(state, app, entity).is_some()
                }
                CompKind::Animator => world.get::<me_anim::AnimatorController>(entity).is_some(),
                CompKind::NavSurface3D => world.get::<me_scene::NavMeshSurface3D>(entity).is_some(),
                CompKind::NavAgent3D => world.get::<me_scene::NavAgent3D>(entity).is_some(),
                CompKind::NavLink3D => world.get::<me_scene::NavMeshLink3D>(entity).is_some(),
                CompKind::NavObstacle3D => world.get::<me_scene::NavMeshObstacle3D>(entity).is_some(),
                CompKind::GraphicEffect(Kind::Shadow) => {
                    world.get::<me_scene::UiShadow>(entity).is_some()
                }
                CompKind::GraphicEffect(Kind::Outline) => {
                    world.get::<me_scene::UiOutline>(entity).is_some()
                }
                CompKind::ScriptSlot(_) => false, // Script slots have their own owner and command path.
                other => crate::inspector_pro::extended_menu::has_component(world, entity, other),
            },
            Source::Named(_, anchor) => match anchor {
                crate::inspector_camera_follow_2d::MENU => world.get::<me_render::CameraFollow2D>(entity).is_some(),
                crate::lighting_2d_actions::LIGHT_LAYER_PICKER => world.get::<me_render::Light2D>(entity).is_some(),
                crate::lighting_2d_actions::SHADOW_LAYER_PICKER => world.get::<me_render::ShadowCaster2D>(entity).is_some(),
                "RbKindPickBtn" => world.get::<me_physics::RigidBody3D>(entity).is_some_and(|body| body.enabled),
                "ColShapePickBtn" => world.get::<me_physics::Collider3D>(entity).is_some_and(|collider| collider.enabled),
                crate::canvas_binding_ui::CAMERA_PICKER => world.get::<me_scene::UiCanvas>(entity).is_some(),
                "CamProjPickBtn" | "CamClearFlagsPickBtn" => super::super::camera::editable(state, app, entity),
                DRAW | TILE => world.get::<me_render::SpriteRenderer>(entity).is_some(),
                anchor if anchor == layout::GROUP_MENU || layout::GROUP_PICKERS.contains(&anchor) => world.get::<me_scene::UiLayoutGroup>(entity).is_some(),
                "CompMenu_SpriteIk2D" => world.get::<me_render::SpriteIk2D>(entity).is_some(),
                crate::inspector_panel::line_renderer_2d::MENU => world.get::<me_render::LineRenderer2D>(entity).is_some(),
                layout::ELEMENT_MENU => world.get::<me_scene::UiLayoutElement>(entity).is_some(),
                layout::aspect::MENU => world.get::<me_scene::AspectRatioFitter>(entity).is_some(),
                layout::content_fit::MENU => {
                    world.get::<me_scene::ContentSizeFitter>(entity).is_some()
                }
                crate::inspector_image_fill::gradient::text::DIRECTION => world.get::<me_scene::UiText>(entity).is_some(),
                crate::inspector_image_fill::gradient::MENU | crate::inspector_image_fill::gradient::DIRECTION => {
                    world.get::<me_scene::UiImage>(entity).is_some()
                }
                crate::inspector_sorting_group::MENU | crate::inspector_sorting_group::LAYER => {
                    world.get::<me_render::SortingGroup>(entity).is_some()
                }
                "P2BodyKind" if self.targets.is_some() => super::super::physics::enabled(app, entity, CompKind::RigidBody2D, anchor),
                "P2Shape" | "P2Direction" if self.targets.is_some() => super::super::physics::enabled(app, entity, CompKind::Collider2D, anchor),
                _ => Control::from_menu(anchor).is_some_and(|kind| kind.present(world, entity))
                    || crate::physics_2d::component_picker::present(anchor, world, entity)
                    || crate::inspector_components::physics_3d::joint_menu_present(anchor, world, entity),
            },
        }
    }
}

pub(crate) fn bind_named_menu(state: &mut EditorState, menu: OpenMenu, anchor: &'static str) {
    let owner = state.inspected_entity().map(|entity| MenuOwner { entity, source: Source::Named(menu, anchor), targets: None });
    bind_menu(state, menu, anchor, owner);
}

fn bind_menu(state: &mut EditorState, menu: OpenMenu, anchor: &'static str, owner: Option<MenuOwner>) {
    state.component_menu_owner = owner;
    state.context_comp = None;
    state.submenu_id = None;
    state.menu_navigation.reset();
    if menu == OpenMenu::CanvasPicker {
        state.canvas_picker = Some(anchor.into());
    } else {
        state.context_anchor_id = anchor.into();
    }
    state.open_menu = menu;
}

pub(crate) fn stale_component_menu(state: &EditorState) -> bool {
    state
        .component_menu_owner
        .as_ref().is_some_and(|owner| !owner.target_current(state))
}

pub(crate) fn selection_changed(state: &mut EditorState) {
    if crate::component_search::stale_targets(state) { state.close_menus(); }
    if stale_component_menu(state) {
        let owner = state.component_menu_owner.take().unwrap();
        if owner.matches_popup(state) { state.close_menus(); }
    }
}

fn bound_owner<'a>(state: &'a EditorState, app: &App) -> Option<&'a MenuOwner> {
    state.component_menu_owner.as_ref().filter(|owner| owner.matches_popup(state)
        && owner.target_current(state)
        && state.audio.deferred.is_none()
        && crate::inspector_panel::asset_lock::selected_preview(state).is_none()
        && owner.has_component(state, app))
}

pub(crate) fn current_owner(state: &EditorState, app: &App) -> Option<Entity> {
    bound_owner(state, app).map(|owner| owner.entity)
}

fn blocked_targets(owner: &MenuOwner, state: &EditorState, app: &App) -> &'static str {
    owner.targets.as_deref().unwrap_or(std::slice::from_ref(&owner.entity)).iter()
        .map(|&e| super::blocked(state, app, e)).find(|reason| !reason.is_empty()).unwrap_or("")
}

pub(crate) fn menu_blocked(state: &EditorState, app: &App) -> &'static str {
    bound_owner(state, app).map_or("Reopen the component menu", |owner| blocked_targets(owner, state, app))
}

fn popup_marker(state: &EditorState) -> Option<String> {
    let owner = state.component_menu_owner.as_ref()?;
    owner.matches_popup(state).then(|| {
        let marker = format!("ComponentMenuOwner::{}::{:?}::{:?}", owner.entity.to_bits(), owner.source, owner.targets);
        match owner.source {
            Source::Named(OpenMenu::CanvasPicker, anchor) if Control::from_menu(anchor).is_some() =>
                format!("{marker}::{}", state.canvas_control_menu_revision),
            Source::Component(_) => format!("{marker}::{}", state.inspector_order.menu_id()),
            _ => marker,
        }
    })
}

pub(crate) fn mark_popup(tree: &mut UiTree, root: UiNodeId, state: &EditorState) {
    if let Some(marker) = popup_marker(state) { mark(tree, root, marker); }
}

fn header_marker(kind: CompKind, targets: &[Entity]) -> String {
    format!("ComponentHeaderOwner::{kind:?}::{targets:?}")
}

pub(crate) fn mark_header(tree: &mut UiTree, parent: UiNodeId, kind: CompKind, targets: &[Entity]) {
    mark(tree, parent, header_marker(kind, targets));
}

pub(crate) fn pointer_header_current(tree: &UiTree, state: &EditorState, name: &str, include_fold: bool) -> bool {
    let Some(kind) = super::super::comp_from_trigger(name) else { return true; };
    let menu = match kind {
        CompKind::Standard(control) => control.header().3,
        CompKind::CanvasControl(control) => control.menu_id(),
        _ => return true,
    };
    if !include_fold && name != menu { return true; }
    let marker = header_marker(kind, state.inspected_entities());
    tree.iter().any(|(_, node)| node.name == marker)
}

fn mark(tree: &mut UiTree, root: UiNodeId, marker: String) {
    let node = tree.spawn(
        marker,
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([0.0; 2]),
            width: Some(0.0),
            height: Some(0.0),
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(root, node);
}

pub(crate) fn pointer_menu_current(tree: &UiTree, state: &EditorState) -> bool {
    popup_marker(state).is_some_and(|marker| tree.iter().any(|(_, node)| node.name == marker))
}

fn named_action(id: &str) -> Option<&'static str> {
    if let Some(anchor) = property_picker(id) { return Some(anchor); }
    if let Some(anchor) = crate::lighting_2d_actions::layer_picker_anchor(id) {
        return Some(anchor);
    }
    match id {
        "CamFollow2DCtx_Pin" | "CamFollow2DCtx_Reset" | "CamFollow2DCtx_AlignNow" | "CamFollow2DCtx_Remove" => {
            Some(crate::inspector_camera_follow_2d::MENU)
        }
        "RbKind_Dynamic" | "RbKind_Fixed" | "RbKind_Kinematic" => Some("RbKindPickBtn"),
        _ if crate::inspector_components::physics_3d::advanced::geometry::is_shape_action(id) => Some("ColShapePickBtn"),
        "LayoutMenu_Reset" | "LayoutMenu_Remove" | "LayoutMenu_BakeToRects" => {
            Some(layout::GROUP_MENU)
        }
        "LayoutElemMenu_Reset" | "LayoutElemMenu_Remove" => Some(layout::ELEMENT_MENU),
        "FitterMenu_Reset" | "FitterMenu_Remove" | layout::content_fit::BAKE => {
            Some(layout::content_fit::MENU)
        }
        "Line2DRemove" => Some(crate::inspector_panel::line_renderer_2d::MENU),
        "Reset_SpriteIk2D" | "Remove_SpriteIk2D" => Some("CompMenu_SpriteIk2D"),
        _ if id.starts_with("SortingGroupLayer_") => Some(crate::inspector_sorting_group::LAYER),
        "AspectFitterMenu_Remove" => Some(layout::aspect::MENU),
        _ => canvas_control_menu::anchor_for_action(id)
            .or_else(|| crate::physics_2d::component_picker::anchor_for_action(id))
            .or_else(|| crate::inspector_components::physics_3d::joint_menu_anchor_for_action(id)),
    }
}

fn property_picker(id: &str) -> Option<&'static str> {
    let (anchor, _) = id.strip_prefix("CanvasPick_")?.rsplit_once('_')?;
    ["CamProjPickBtn", "CamClearFlagsPickBtn", DRAW, TILE].into_iter().chain(layout::GROUP_PICKERS).find(|&name| name == anchor)
}

pub(super) fn transform_reset(id: &str) -> bool {
    matches!(id, "CompCtx_ResetPosition" | "CompCtx_ResetRotation" | "CompCtx_ResetScale")
}

pub(crate) fn command_is_item(id: &str) -> bool {
    component_action(id) || matches!(id, CAMERA_MENU_MAIN_DISPLAY | "P2RemoveBody" | "P2RemoveCollider") || transform_reset(id)
        || super::order::is_command(id)
        || named_action(id).is_some()
}

fn component_action(id: &str) -> bool {
    matches!(id, COPY | PASTE | RESET | REMOVE | PASTE_NEW) || super::paste_as_new::is_command(id)
}

fn accepts(source: Source, id: &str) -> bool {
    match source {
        Source::Component(kind) if id == CAMERA_MENU_MAIN_DISPLAY => kind == CompKind::Camera,
        Source::Component(kind) if id == "P2RemoveBody" => kind == CompKind::RigidBody2D,
        Source::Component(kind) if id == "P2RemoveCollider" => kind == CompKind::Collider2D,
        Source::Component(kind) if transform_reset(id) => kind == CompKind::Transform,
        Source::Component(CompKind::CanvasControl(kind)) if canvas_control_menu::anchor_for_action(id) == Some(kind.menu_id()) => true,
        Source::Component(kind) => component_action(id) || super::order::is_command(id)
            || named_action(id).filter(|anchor| layout::owns_component_menu(anchor)).and_then(super::super::comp_from_trigger) == Some(kind),
        Source::Named(OpenMenu::CanvasPicker, crate::inspector_image_fill::gradient::MENU) => component_action(id),
        Source::Named(OpenMenu::CanvasPicker, anchor) if Control::from_menu(anchor).is_some() => {
            matches!(id, COPY | PASTE) || named_action(id) == Some(anchor)
        }
        Source::Named(_, anchor) if anchor == crate::inspector_sorting_group::MENU => {
            matches!(id, RESET | REMOVE)
        }
        Source::Named(_, anchor) => named_action(id) == Some(anchor),
    }
}

/// Any route that can interpret shared component commands must see the same live menu.
pub(crate) fn reject_command(id: &str, state: &mut EditorState, app: &App) -> bool {
    if !command_is_item(id) {
        return false;
    }
    if id == PASTE_NEW && state.open_menu == OpenMenu::AddComponent {
        return !crate::component_search::add_component_current(state);
    }
    let Some(owner) = bound_owner(state, app).filter(|owner| accepts(owner.source, id)) else {
        state.status_message = "Inspector target changed. Reopen the component menu.".into();
        return true;
    };
    // Property pickers apply their own edit and Play-mode restrictions.
    if property_picker(id).is_some() { return false; }
    if !matches!(id, COPY | "CamFollow2DCtx_Pin") {
        // Layer changes during Play update the runtime group without editing the saved scene.
        if id.starts_with("SortingGroupLayer_") && state.is_playing && !state.locked_entities.contains(&owner.entity.to_bits()) {
            return false;
        }
        let reason = blocked_targets(owner, state, app);
        if !reason.is_empty() {
            state.status_message = reason.into();
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests;
