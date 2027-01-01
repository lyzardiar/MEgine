//! Reversible component edits and compound creation for authored scene objects.
//!
//! Extension points for new component edits:
//! - Add a variant to `CanvasComponentEdit` below and handle `exchange` / `rebind`.
//! - Add validation/no-op checks in `canvas_transaction/apply.rs`.
//! - Register `SceneOp` / `InverseOp` entity handle rebinding in `canvas_transaction/rebind.rs`.

#[path = "canvas_transaction/apply.rs"]
mod apply;
#[path = "canvas_transaction/rebind.rs"]
mod rebind;
#[path = "canvas_transaction/spawn.rs"]
mod spawn;
pub(super) use apply::{AddedDependency, apply_canvas_edit, restore_canvas_edit};
use apply::validate_render_texture_path;
pub use spawn::{CanvasEntityTarget, CanvasSpawn, CanvasSpawnParent};
pub(super) use spawn::{
    apply_control_binding, apply_physics_settings_2d, spawn_records, validate_canvas_spawn,
    validate_physics_settings_2d,
};

use super::{CommittedTransaction, InverseOp, SceneOp, TransactionLog, TxError, mesh_textures, rebind_entity};
use super::removed_entity::rebind_control_binding;
use crate::prefab_diff::authoring_2d;
use crate::{CanvasRendererSettings, UiMask, UiOutline, UiShadow, UiTextLinks, UiTextOverflow, format::font, joint_bindings};
use std::borrow::Cow;
use std::collections::HashMap;
use crate::{AnimationPlayer2D, AspectRatioFitter, CanvasBindingError, CanvasBindingSlot, CanvasGroup, CanvasScaler, ContentSizeFitter, MeshTextureRef, MeshTextureRefs, RectMask2D, RectTransform, RuntimeCanvasEntityBinding,
    SceneLayer, SceneName, ScrollRect, SiblingIndex, UiButton, UiCanvas, UiDropdown, UiImage, UiInputField, UiLayoutElement, UiLayoutGroup, UiNavigation, UiScrollbar, UiSlider, UiText, UiToggle, UiToggleGroup, UiDragSource, UiDropZone};
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_physics::{AreaDirectionalForce2D, BuoyancyEffector2D, OneWayPlatform2D, Collider2D, ConstantForce2D, DistanceJoint2D, FixedJoint2D, HingeJoint2D, PhysicsSettings2D, PrismaticJoint2D, RigidBody2D, RuntimeBodyBinding, SpringJoint2D, SurfaceEffector2D, TilemapCollider2D, set_physics_settings_2d};
use me_render::{Camera3D, Light2D, LightMode2D, ShadowCaster2D, SpriteMask2D, SpriteRenderer};

/// A single authored property. History must not replay unrelated texture slots,
/// GPU mesh IDs, renderer flags or a change to the other UV axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeshMaterialField {
    Shader(u32), BaseMap(u32), NormalMap(u32),
    BaseColor([f32; 4]), Transparent(bool), Emission([f32; 3]),
    Metallic(f32), Roughness(f32), NormalScale(f32),
    TilingX(f32), TilingY(f32), OffsetX(f32), OffsetY(f32),
}

impl MeshMaterialField {
    fn texture(normal: bool, layer: u32) -> Self {
        if normal { Self::NormalMap(layer) } else { Self::BaseMap(layer) }
    }

    fn texture_slot(self) -> Option<(bool, u32)> {
        match self {
            Self::BaseMap(layer) => Some((false, layer)),
            Self::NormalMap(layer) => Some((true, layer)),
            _ => None,
        }
    }

    pub fn exchange(self, mesh: &mut me_render::MeshRenderer) -> Self {
        use std::mem::replace;
        match self {
            Self::Shader(v) => Self::Shader(replace(&mut mesh.shading_model, v)),
            Self::BaseMap(v) => Self::BaseMap(replace(&mut mesh.albedo_tex, v)),
            Self::NormalMap(v) => Self::NormalMap(replace(&mut mesh.normal_tex, v)),
            Self::BaseColor(v) => Self::BaseColor(replace(&mut mesh.base_color, v)),
            Self::Transparent(v) => Self::Transparent(replace(&mut mesh.transparent, v)),
            Self::Emission(v) => Self::Emission(replace(&mut mesh.emissive, v)),
            Self::Metallic(v) => Self::Metallic(replace(&mut mesh.metallic, v)),
            Self::Roughness(v) => Self::Roughness(replace(&mut mesh.roughness, v)),
            Self::NormalScale(v) => Self::NormalScale(replace(&mut mesh.normal_scale, v)),
            Self::TilingX(v) => Self::TilingX(replace(&mut mesh.uv_tiling[0], v)),
            Self::TilingY(v) => Self::TilingY(replace(&mut mesh.uv_tiling[1], v)),
            Self::OffsetX(v) => Self::OffsetX(replace(&mut mesh.uv_offset[0], v)),
            Self::OffsetY(v) => Self::OffsetY(replace(&mut mesh.uv_offset[1], v)),
        }
    }

    pub fn current(self, mesh: &me_render::MeshRenderer) -> Self {
        let mut copy = *mesh;
        self.exchange(&mut copy)
    }

    pub fn checked_previous(self, mut mesh: me_render::MeshRenderer) -> Result<Self, TxError> {
        let before = self.exchange(&mut mesh);
        super::validate_mesh_material(&mesh)?;
        Ok(before)
    }
}

#[derive(Clone, Debug)]
pub enum CanvasComponentEdit {
    Sibling(Option<u32>),
    Camera(Option<Camera3D>),
    MeshRenderer(Option<me_render::MeshRenderer>, Option<crate::skinning_3d::StaticMesh3D>, Option<MeshTextureRefs>),
    /// Retain the renderer and material when changing the authored mesh source.
    MeshFilter { mesh_id: u32, binding: Option<crate::skinning_3d::StaticMesh3D> },
    MeshMaterial(MeshMaterialField),
    MeshSurfaceShader(Option<crate::MeshSurfaceShaderRef>),
    /// The layer is the resolved GPU value. The source is the authored slot identity.
    MeshTexture { normal: bool, layer: u32, source: Option<MeshTextureRef> },
    /// Four-slot material texture edit (Base, Normal, ORM, Emission).
    MeshMap { map: crate::MaterialMap, layer: u32, source: Option<MeshTextureRef> },
    Mesh(Option<me_render::MeshRenderer>, Option<Box<crate::MaterialMaps>>),
    /// Only renderer settings belong in this history item. A resolved GPU slot may
    /// change between undo and redo, especially on a skinned model.
    MeshRendererFlags { enabled: bool, cast: me_render::ShadowCastingMode, receive: bool, dynamic: bool },
    DirectionalLight(Option<me_render::DirectionalLight>),
    PointLight(Option<me_render::PointLight>),
    SpotLight(Option<me_render::SpotLight>),
    RenderTargetLayers3D(Option<me_render::RenderTargetLayers3D>),
    Timeline(Option<Box<me_anim::TimelinePlayer>>),
    Animator(Option<Box<me_anim::AnimatorController>>),
    CameraTargetTexture(Option<crate::CameraTargetTexture>),
    ImageRenderTexture(me_asset::RenderTextureRef),
    /// Set or remove the entire renderer. For skinning repair, submit a default renderer
    /// when absent, or the current renderer cloned with its draw mode set to Simple.
    Sprite(Option<SpriteRenderer>),
    SpriteMask2D(Option<SpriteMask2D>),
    Light2D(Option<Light2D>),
    LightMode2D(Option<LightMode2D>),
    ShadowCaster2D(Option<ShadowCaster2D>),
    Rect(Option<RectTransform>),
    Canvas(Option<UiCanvas>),
    Scaler(Option<CanvasScaler>),
    CanvasRenderer(Option<CanvasRendererSettings>),
    Image(Option<UiImage>),
    RawImage(Option<crate::UiRawImage>),
    Text(Option<UiText>),
    LocalizedText(Option<crate::LocalizedTextBinding>),
    TextOverflow(Option<UiTextOverflow>),
    TextLinks(Option<UiTextLinks>),
    Shadow(Option<UiShadow>),
    Outline(Option<UiOutline>),
    Button(Option<UiButton>),
    Layer(Option<u8>),
    Active(Option<crate::SceneActive>),
    Static(Option<crate::SceneStatic>),
    StaticFlags(Option<crate::SceneStaticFlags>),
    Tag(Option<crate::SceneTag>),
    NavSurface3D(Option<crate::NavMeshSurface3D>),
    RigidBody2D(Option<RigidBody2D>),
    FixedJoint2D(Option<FixedJoint2D>),
    RelativeJoint2D(Option<me_physics::RelativeJoint2D>),
    HingeJoint2D(Option<HingeJoint2D>),
    DistanceJoint2D(Option<DistanceJoint2D>),
    SpringJoint2D(Option<SpringJoint2D>),
    PrismaticJoint2D(Option<PrismaticJoint2D>),
    Collider2D(Option<Collider2D>),
    OneWayPlatform2D(Option<OneWayPlatform2D>),
    AreaDirectionalForce2D(Option<AreaDirectionalForce2D>),
    SurfaceEffector2D(Option<SurfaceEffector2D>),
    ConstantForce2D(Option<ConstantForce2D>),
    BuoyancyEffector2D(Option<BuoyancyEffector2D>),
    TilemapCollider2D(Option<TilemapCollider2D>),
    AnimationPlayer2D(Option<AnimationPlayer2D>),
    LayoutGroup(Option<UiLayoutGroup>),
    LayoutElement(Option<UiLayoutElement>),
    ContentSizeFitter(Option<ContentSizeFitter>),
    AspectRatioFitter(Option<AspectRatioFitter>),
    RectMask2D(Option<RectMask2D>),
    UiMask(Option<UiMask>),
    ScrollRect(Option<ScrollRect>),
    VirtualList(Option<crate::UiVirtualList>),
    InputField(Option<UiInputField>),
    Slider(Option<UiSlider>),
    Scrollbar(Option<UiScrollbar>),
    ProgressBar(Option<crate::UiProgressBar>),
    Toggle(Option<UiToggle>),
    ToggleGroup(Option<UiToggleGroup>),
    SafeArea(Option<crate::UiSafeArea>),
    Tooltip(Option<crate::UiTooltipTrigger>),
    DragSource(Option<UiDragSource>),
    DropZone(Option<UiDropZone>),
    EventTrigger(Option<crate::UiEventTrigger>),
    Dropdown(Option<UiDropdown>),
    Navigation(Option<UiNavigation>),
    CanvasGroup(Option<CanvasGroup>),
}

impl CanvasComponentEdit {
    pub fn mesh_renderer_flags(mesh: &me_render::MeshRenderer) -> Self {
        Self::MeshRendererFlags { enabled: mesh.enabled, cast: mesh.cast_shadows, receive: mesh.receive_shadows, dynamic: mesh.dynamic_occlusion }
    }

    pub(super) fn canonical_author_value(&self) -> Cow<'_, Self> {
        match self {
            Self::DirectionalLight(Some(value)) => {
                let canonical = value.normalized_shadows();
                if canonical == *value { Cow::Borrowed(self) } else { Cow::Owned(Self::DirectionalLight(Some(canonical))) }
            }
            Self::CameraTargetTexture(Some(value)) => {
                let mut canonical = value.clone();
                canonical.set_target(value.target());
                if canonical == *value { Cow::Borrowed(self) } else { Cow::Owned(Self::CameraTargetTexture(Some(canonical))) }
            }
            Self::ImageRenderTexture(value) if value.guid.is_some_and(|guid| guid.is_zero()) || value.path != value.path.trim() => {
                Cow::Owned(Self::ImageRenderTexture(me_asset::RenderTextureRef {
                    guid: value.guid.filter(|guid| !guid.is_zero()), path: value.path.trim().into(),
                }))
            }
            Self::Text(Some(value)) => {
                let gradient = value.linear_gradient;
                let canonical = gradient.and_then(crate::UiImageLinearGradient::normalized_for_authoring).or(gradient);
                let gradient_changed = gradient.zip(canonical).is_some_and(|(current, next)| {
                    current.start_color.map(f32::to_bits) != next.start_color.map(f32::to_bits)
                        || current.end_color.map(f32::to_bits) != next.end_color.map(f32::to_bits)
                });
                if !gradient_changed && !font::needs_normalization(value) && !value.sdf_needs_normalization() { return Cow::Borrowed(self); }
                let mut text = font::normalize_ui_text_fonts(value.clone()).normalized_sdf();
                text.linear_gradient = canonical;
                Cow::Owned(Self::Text(Some(text)))
            }
            Self::TextOverflow(Some(UiTextOverflow::Legacy)) => Cow::Owned(Self::TextOverflow(None)),
            Self::Shadow(Some(value)) if *value != value.normalized() => Cow::Owned(Self::Shadow(Some(value.normalized()))),
            Self::Outline(Some(value)) if *value != value.normalized() => Cow::Owned(Self::Outline(Some(value.normalized()))),
            Self::AreaDirectionalForce2D(Some(value)) if !value.is_normalized() => Cow::Owned(Self::AreaDirectionalForce2D(Some(value.normalized()))),
            Self::ConstantForce2D(Some(value)) if !value.is_normalized() => Cow::Owned(Self::ConstantForce2D(Some(value.normalized()))),
            Self::BuoyancyEffector2D(Some(value)) if !value.is_normalized() => Cow::Owned(Self::BuoyancyEffector2D(Some(value.normalized()))),
            Self::SurfaceEffector2D(Some(value)) if *value != value.normalized() => Cow::Owned(Self::SurfaceEffector2D(Some(value.normalized()))),
            Self::Scrollbar(Some(value)) if (value.value, value.size) != value.effective_values() => {
                let mut value = *value;
                value.normalize_values();
                Cow::Owned(Self::Scrollbar(Some(value)))
            }
            Self::VirtualList(Some(value)) => {
                let mut value = value.clone();
                value.normalize_values();
                Cow::Owned(Self::VirtualList(Some(value)))
            }
            Self::Tooltip(Some(value)) => {
                let mut normalized = value.clone();
                normalized.normalize();
                Cow::Owned(Self::Tooltip(Some(normalized)))
            }
            Self::DragSource(Some(value)) => {
                let mut normalized = value.clone();
                normalized.normalize_values();
                Cow::Owned(Self::DragSource(Some(normalized)))
            }
            Self::DropZone(Some(value)) => {
                let mut normalized = value.clone();
                normalized.normalize_values();
                Cow::Owned(Self::DropZone(Some(normalized)))
            }
            _ => Cow::Borrowed(self),
        }
    }

    pub(super) fn validate_author_value(&self, image: Option<&UiImage>, text: Option<&UiText>) -> Result<(), TxError> {
        match self {
            Self::Animator(Some(graph)) => crate::format::SerializedAnimatorController::validate_live_motion_3d(graph).map_err(TxError::InvalidCanvasAnimatorMotion),
            Self::CameraTargetTexture(Some(value)) => validate_render_texture_path(&value.target_path),
            Self::ImageRenderTexture(value) => validate_render_texture_path(&value.path),
            Self::ConstantForce2D(Some(value)) if !value.world_force.into_iter().chain(value.local_force).chain([value.torque]).all(f32::is_finite) => Err(TxError::InvalidConstantForce2D),
            Self::AspectRatioFitter(Some(value)) if value.validated_ratio().is_none() => Err(TxError::InvalidAspectRatio),
            Self::Shadow(Some(value)) if !value.is_valid() => Err(TxError::InvalidCanvasGraphicEffect("Shadow")),
            Self::Outline(Some(value)) if !value.is_valid() => Err(TxError::InvalidCanvasGraphicEffect("Outline")),
            Self::RawImage(Some(value)) if !crate::UiRawImage::valid_uv(value.uv_rect) => Err(TxError::InvalidRawImage("UV Rect")),
            Self::RawImage(Some(value)) if !crate::UiRawImage::valid_tint(value.tint) => Err(TxError::InvalidRawImage("Tint")),
            Self::Image(Some(value)) if !UiImage::PIXELS_PER_UNIT_MULTIPLIER_RANGE.contains(&value.pixels_per_unit_multiplier)
                && !image.is_some_and(|old| old.pixels_per_unit_multiplier.to_bits() == value.pixels_per_unit_multiplier.to_bits()) => {
                Err(TxError::InvalidImagePixelsPerUnitMultiplier)
            }
            Self::Text(Some(value)) => {
                if value.linear_gradient.is_some_and(|gradient| !gradient.is_valid())
                    && !text.is_some_and(|old| old.linear_gradient == value.linear_gradient) {
                    return Err(TxError::InvalidTextLinearGradient);
                }
                value.validate_inline_sprite_bindings().map_err(Into::into)
            }
            _ => Ok(()),
        }
    }

    fn exchange_mesh_map(entity: &mut EntityWorldMut<'_>, map: crate::MaterialMap, layer: u32, source: Option<&MeshTextureRef>) -> (u32, Option<MeshTextureRef>) {
        let Some(mut mesh) = entity.get_mut::<me_render::MeshRenderer>() else {
            return (layer, source.cloned());
        };
        let previous = map.layer(&mesh);
        map.set(&mut mesh, layer);
        let mut textures = entity.get::<MeshTextureRefs>().cloned().unwrap_or_default();
        let previous_source = textures.get_map(map).cloned();
        textures.set_map(map, source.cloned());
        mesh_textures::write(entity, Some(&textures));
        (previous, previous_source)
    }

    fn exchange_mesh_texture(entity: &mut EntityWorldMut<'_>, normal: bool, layer: u32, source: Option<&MeshTextureRef>) -> Self {
        let map = if normal { crate::MaterialMap::Normal } else { crate::MaterialMap::Base };
        let (layer, source) = Self::exchange_mesh_map(entity, map, layer, source);
        Self::MeshTexture { normal, layer, source }
    }

    pub(crate) fn exchange(&self, mut entity: EntityWorldMut<'_>) -> Self {
        fn swap<T: Component + Clone>(entity: &mut EntityWorldMut<'_>, value: &Option<T>) -> Option<T> {
            swap_ref(entity, value.as_ref())
        }
        fn swap_ref<T: Component + Clone>(entity: &mut EntityWorldMut<'_>, value: Option<&T>) -> Option<T> {
            let before = entity.get::<T>().cloned();
            if let Some(value) = value {
                entity.insert(value.clone());
            } else {
                entity.remove::<T>();
            }
            before
        }
        match self {
            Self::Sibling(index) => Self::Sibling(swap(&mut entity, &index.map(SiblingIndex)).map(|i| i.0)),
            Self::Camera(value) => Self::Camera(swap(&mut entity, value)),
            Self::MeshSurfaceShader(value) => Self::MeshSurfaceShader(swap(&mut entity, value)),
            Self::MeshMaterial(field) => {
                if let Some((normal, layer)) = field.texture_slot() {
                    return Self::exchange_mesh_texture(&mut entity, normal, layer, None);
                }
                let Some(mut mesh) = entity.get_mut::<me_render::MeshRenderer>() else { return self.clone(); };
                Self::MeshMaterial(field.exchange(&mut mesh))
            }
            Self::MeshTexture { normal, layer, source } => Self::exchange_mesh_texture(&mut entity, *normal, *layer, source.as_ref()),
            Self::MeshMap { map, layer, source } => {
                let (layer, source) = Self::exchange_mesh_map(&mut entity, *map, *layer, source.as_ref());
                Self::MeshMap { map: *map, layer, source }
            }
            Self::Mesh(value, maps) => {
                let mut next = *value;
                let previous_textures = mesh_textures::nonempty(entity.get::<MeshTextureRefs>()).cloned();
                let textures = next.as_ref().and(mesh_textures::nonempty(maps.as_deref()));
                if let (Some(mesh), Some(previous)) = (&mut next, entity.get::<me_render::MeshRenderer>()) {
                    mesh_textures::keep_unchanged_bindings(mesh, previous, textures, previous_textures.as_ref());
                }
                let old = swap(&mut entity, &next);
                mesh_textures::write(&mut entity, textures);
                Self::Mesh(old, previous_textures.map(Box::new))
            }
            Self::MeshRendererFlags { enabled, cast, receive, dynamic } => {
                let Some(mut mesh) = entity.get_mut::<me_render::MeshRenderer>() else { return self.clone(); };
                let before = Self::mesh_renderer_flags(&mesh);
                mesh.enabled = *enabled;
                mesh.cast_shadows = *cast;
                mesh.receive_shadows = *receive;
                mesh.dynamic_occlusion = *dynamic;
                before
            }
            Self::MeshFilter { mesh_id, binding } => {
                let Some(previous) = entity.get::<me_render::MeshRenderer>().map(|mesh| mesh.mesh_id) else { return self.clone(); };
                let old = swap(&mut entity, binding);
                if old != *binding { crate::skinning_3d::invalidate_static_mesh(&mut entity); }
                let unresolved = crate::skinning_3d::UNRESOLVED_MESH;
                entity.get_mut::<me_render::MeshRenderer>().unwrap().mesh_id = if binding.is_some() { unresolved } else { *mesh_id };
                Self::MeshFilter { mesh_id: if old.is_some() { unresolved } else { previous }, binding: old }
            }
            Self::MeshRenderer(value, binding, textures) => {
                let old_binding = swap(&mut entity, binding);
                if old_binding != *binding { crate::skinning_3d::invalidate_static_mesh(&mut entity); }
                let mut next = *value;
                let previous_textures = mesh_textures::nonempty(entity.get::<MeshTextureRefs>()).cloned();
                let textures = next.as_ref().and(mesh_textures::nonempty(textures.as_ref()));
                if let (Some(mesh), Some(previous)) = (&mut next, entity.get::<me_render::MeshRenderer>()) {
                    mesh_textures::keep_unchanged_bindings(mesh, previous, textures, previous_textures.as_ref());
                }
                if let Some(mesh) = &mut next && (binding.is_some() || entity.contains::<me_render::SkinnedMesh3D>()) {
                    mesh.mesh_id = entity.get::<me_render::MeshRenderer>().filter(|_| old_binding == *binding)
                        .map_or(crate::skinning_3d::UNRESOLVED_MESH, |previous| previous.mesh_id);
                }
                let mut old = swap(&mut entity, &next);
                if let Some(mesh) = &mut old && (old_binding.is_some() || entity.contains::<me_render::SkinnedMesh3D>()) {
                    mesh.mesh_id = crate::skinning_3d::UNRESOLVED_MESH;
                }
                mesh_textures::write(&mut entity, textures);
                Self::MeshRenderer(old, old_binding, previous_textures)
            }
            Self::DirectionalLight(value) => Self::DirectionalLight(swap(&mut entity, value)),
            Self::PointLight(value) => Self::PointLight(swap(&mut entity, value)),
            Self::SpotLight(value) => Self::SpotLight(swap(&mut entity, &value.map(me_render::SpotLight::normalized))),
            Self::RenderTargetLayers3D(value) => Self::RenderTargetLayers3D(swap(&mut entity, value)),
            Self::Timeline(value) => Self::Timeline(swap_ref(&mut entity, value.as_deref()).map(Box::new)),
            Self::Animator(value) => {
                let before = swap_ref(&mut entity, value.as_deref());
                let id = entity.id();
                entity.world_scope(|world| crate::skinning_3d::invalidate_skinning_instance(world, id));
                Self::Animator(before.map(Box::new))
            }
            Self::CameraTargetTexture(value) => Self::CameraTargetTexture(swap(&mut entity, value)),
            Self::ImageRenderTexture(value) => {
                let Some(mut image) = entity.get_mut::<UiImage>() else { return self.clone(); };
                let before = image.render_texture();
                image.render_texture_guid = value.guid;
                image.render_texture_path.clone_from(&value.path);
                Self::ImageRenderTexture(before)
            }
            Self::Sprite(value) => Self::Sprite(swap(&mut entity, value)),
            Self::SpriteMask2D(value) => Self::SpriteMask2D(swap(&mut entity, value)),
            Self::LightMode2D(value) => Self::LightMode2D(swap(&mut entity, value)),
            Self::Light2D(value) => Self::Light2D(swap(&mut entity, value)),
            Self::ShadowCaster2D(value) => Self::ShadowCaster2D(swap(&mut entity, value)),
            Self::Rect(value) => Self::Rect(swap(&mut entity, &value.map(RectTransform::normalized))),
            Self::Canvas(value) => Self::Canvas(swap(&mut entity, value)),
            Self::Scaler(value) => Self::Scaler(swap(&mut entity, value)),
            Self::CanvasRenderer(value) => Self::CanvasRenderer(swap(&mut entity, value)),
            Self::RawImage(value) => Self::RawImage(swap(&mut entity, value)),
            Self::Image(value) => Self::Image(swap(&mut entity, &value.clone().map(UiImage::normalized))),
            Self::Text(value) => Self::Text(swap(&mut entity, value)),
            Self::LocalizedText(value) => Self::LocalizedText(swap(&mut entity, value)),
            Self::TextOverflow(value) => Self::TextOverflow(UiTextOverflow::canonical(swap(&mut entity, &UiTextOverflow::canonical(*value)))),
            Self::TextLinks(value) => Self::TextLinks(swap(&mut entity, value)),
            Self::Shadow(value) => Self::Shadow(swap(&mut entity, value)),
            Self::Outline(value) => Self::Outline(swap(&mut entity, value)),
            Self::Button(value) => Self::Button(swap(&mut entity, value)),
            Self::Layer(layer) => Self::Layer(swap(&mut entity, &layer.map(SceneLayer)).map(|layer| layer.0)),
            Self::Active(value) => Self::Active(swap(&mut entity, value)),
            Self::Static(value) => Self::Static(swap(&mut entity, value)),
            Self::StaticFlags(value) => Self::StaticFlags(swap(&mut entity, value)),
            Self::Tag(value) => Self::Tag(swap(&mut entity, value)),
            Self::NavSurface3D(value) => Self::NavSurface3D(swap(&mut entity, value)),
            Self::RigidBody2D(value) => Self::RigidBody2D(swap(&mut entity, value)),
            Self::FixedJoint2D(value) => Self::FixedJoint2D(swap(&mut entity, value)),
            Self::RelativeJoint2D(value) => Self::RelativeJoint2D(swap(&mut entity, value)),
            Self::HingeJoint2D(value) => Self::HingeJoint2D(swap(&mut entity, value)),
            Self::DistanceJoint2D(value) => Self::DistanceJoint2D(swap(&mut entity, value)),
            Self::SpringJoint2D(value) => Self::SpringJoint2D(swap(&mut entity, value)),
            Self::PrismaticJoint2D(value) => Self::PrismaticJoint2D(swap(&mut entity, value)),
            Self::Collider2D(value) => Self::Collider2D(swap(&mut entity, value)),
            Self::OneWayPlatform2D(value) => Self::OneWayPlatform2D(swap(&mut entity, value)),
            Self::AreaDirectionalForce2D(value) => Self::AreaDirectionalForce2D(swap(&mut entity, value)),
            Self::SurfaceEffector2D(value) => Self::SurfaceEffector2D(swap(&mut entity, value)),
            Self::ConstantForce2D(value) => Self::ConstantForce2D(swap(&mut entity, value)),
            Self::BuoyancyEffector2D(value) => Self::BuoyancyEffector2D(swap(&mut entity, value)),
            Self::TilemapCollider2D(value) => Self::TilemapCollider2D(swap(&mut entity, value)),
            Self::AnimationPlayer2D(value) => Self::AnimationPlayer2D(swap(&mut entity, value)),
            Self::LayoutGroup(value) => Self::LayoutGroup(swap(&mut entity, value)),
            Self::LayoutElement(value) => Self::LayoutElement(swap(&mut entity, value)),
            Self::ContentSizeFitter(value) => Self::ContentSizeFitter(swap(&mut entity, value)),
            Self::AspectRatioFitter(value) => Self::AspectRatioFitter(swap(&mut entity, value)),
            Self::RectMask2D(value) => Self::RectMask2D(swap(&mut entity, value)),
            Self::UiMask(value) => Self::UiMask(swap(&mut entity, value)),
            Self::ScrollRect(value) => Self::ScrollRect(swap(&mut entity, value)),
            Self::VirtualList(value) => Self::VirtualList(swap(&mut entity, value)),
            Self::InputField(value) => Self::InputField(swap(&mut entity, value)),
            Self::Slider(value) => Self::Slider(swap(&mut entity, value)),
            Self::Scrollbar(value) => Self::Scrollbar(swap(&mut entity, value)),
            Self::ProgressBar(value) => Self::ProgressBar(swap(&mut entity, value)),
            Self::Toggle(value) => Self::Toggle(swap(&mut entity, value)),
            Self::ToggleGroup(value) => Self::ToggleGroup(swap(&mut entity, value)),
            Self::SafeArea(value) => Self::SafeArea(swap(&mut entity, value)),
            Self::Tooltip(value) => Self::Tooltip(swap(&mut entity, value)),
            Self::DragSource(value) => Self::DragSource(swap(&mut entity, value)),
            Self::DropZone(value) => Self::DropZone(swap(&mut entity, value)),
            Self::EventTrigger(value) => Self::EventTrigger(swap(&mut entity, value)),
            Self::Dropdown(value) => Self::Dropdown(swap(&mut entity, value)),
            Self::Navigation(value) => Self::Navigation(swap(&mut entity, value)),
            Self::CanvasGroup(value) => Self::CanvasGroup(swap(&mut entity, &value.map(CanvasGroup::normalized))),
        }
    }

    fn attaches_control(&self) -> bool {
        matches!(self, Self::RawImage(Some(_)) | Self::ContentSizeFitter(Some(_)) | Self::AspectRatioFitter(Some(_)) | Self::RectMask2D(Some(_)) | Self::UiMask(Some(_)) | Self::ScrollRect(Some(_)) | Self::VirtualList(Some(_)) | Self::InputField(Some(_)) | Self::Navigation(Some(_))
            | Self::Slider(Some(_)) | Self::Scrollbar(Some(_)) | Self::ProgressBar(Some(_)) | Self::Toggle(Some(_)) | Self::Dropdown(Some(_)) | Self::CanvasGroup(Some(_))
            | Self::SafeArea(Some(_)) | Self::Tooltip(Some(_)) | Self::DragSource(Some(_)) | Self::DropZone(Some(_)) | Self::EventTrigger(Some(_)))
    }

    fn joint_binding(&mut self) -> Option<&mut RuntimeBodyBinding> {
        match self {
            Self::FixedJoint2D(Some(joint)) => Some(&mut joint.connected_body),
            Self::HingeJoint2D(Some(joint)) => Some(&mut joint.connected_body),
            Self::DistanceJoint2D(Some(joint)) => Some(&mut joint.connected_body),
            Self::SpringJoint2D(Some(joint)) => Some(&mut joint.connected_body),
            Self::PrismaticJoint2D(Some(joint)) => Some(&mut joint.connected_body),
            _ => None,
        }
    }

    pub(in crate::transaction) fn validate_joint(&self, world: &World, owner: Entity) -> Result<(), TxError> {
        let binding = match self {
            Self::FixedJoint2D(Some(joint)) => Some(joint.connected_body),
            Self::HingeJoint2D(Some(joint)) => Some(joint.connected_body),
            Self::DistanceJoint2D(Some(joint)) => Some(joint.connected_body),
            Self::SpringJoint2D(Some(joint)) => Some(joint.connected_body),
            Self::PrismaticJoint2D(Some(joint)) => Some(joint.connected_body),
            _ => None,
        };
        if let Some(RuntimeBodyBinding::Entity { entity, stable_id }) = binding
            && (entity == owner
                || world.get::<me_ecs::LocalTransform>(entity).is_none()
                    && crate::record_keys::scene_record_id(world, owner) == Some(stable_id))
        {
            return Err(TxError::InvalidJointSelfConnection);
        }
        Ok(())
    }

    fn attaches_joint(&self) -> bool {
        matches!(
            self,
            Self::FixedJoint2D(Some(_))
                | Self::HingeJoint2D(Some(_))
                | Self::DistanceJoint2D(Some(_))
                | Self::SpringJoint2D(Some(_))
                | Self::PrismaticJoint2D(Some(_))
        )
    }

    fn resolve_joint<'a>(&'a self, world: &mut World) -> Cow<'a, Self> {
        if !self.attaches_joint() { return Cow::Borrowed(self); }
        let mut component = self.clone();
        if let Some(binding) = component.joint_binding() { *binding = joint_bindings::resolve_live_binding(world, *binding); }
        Cow::Owned(component)
    }

    fn rebind(&mut self, entities: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        if let Some(binding) = self.joint_binding() { joint_bindings::rebind(binding, entities, stable_ids); }
        if let Self::RelativeJoint2D(Some(joint)) = self {
            let mut binding = joint_bindings::relative_as_body(joint.connected_body);
            joint_bindings::rebind(&mut binding, entities, stable_ids);
            joint.connected_body = joint_bindings::relative_from_body(binding);
        }
        let rebind = |mut binding| {
            rebind_control_binding(entities, &mut binding);
            binding
        };
        match self {
            Self::AnimationPlayer2D(Some(player)) => player.rebind_scene_entities(entities),
            Self::Canvas(Some(canvas)) => {
                rebind_control_binding(entities, &mut canvas.camera_binding);
                rebind_control_binding(entities, &mut canvas.first_selected);
            }
            Self::ScrollRect(Some(scroll)) => {
                rebind_control_binding(entities, &mut scroll.viewport);
                rebind_control_binding(entities, &mut scroll.content);
            }
            Self::VirtualList(list) => *list = list.take().map(|list| list.map_bindings(rebind)),
            Self::InputField(Some(input)) => {
                rebind_control_binding(entities, &mut input.text_entity);
                rebind_control_binding(entities, &mut input.placeholder_entity);
            }
            Self::Navigation(Some(navigation)) => *navigation = navigation.map_bindings(rebind),
            Self::Slider(slider) => *slider = slider.take().map(|slider| slider.map_bindings(rebind)),
            Self::Scrollbar(Some(scrollbar)) => *scrollbar = scrollbar.map_bindings(rebind),
            Self::ProgressBar(bar) => *bar = bar.take().map(|bar| bar.map_bindings(rebind)),
            Self::Toggle(toggle) => *toggle = toggle.take().map(|toggle| toggle.map_bindings(rebind)),
            Self::DragSource(source) => *source = source.take().map(|source| source.map_bindings(rebind)),
            Self::DropZone(zone) => *zone = zone.take().map(|zone| zone.map_bindings(rebind)),
            Self::EventTrigger(trigger) => *trigger = trigger.take().map(|trigger| trigger.map_targets(rebind)),
            Self::Dropdown(dropdown) => *dropdown = dropdown.take().map(|dropdown| dropdown.map_bindings(rebind)),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "canvas_transaction_tests.rs"]
mod tests;
