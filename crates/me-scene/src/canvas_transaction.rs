//! Reversible component edits and compound creation for authored scene objects.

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
use me_physics::{AreaDirectionalForce2D, BuoyancyEffector2D, OneWayPlatform2D, Collider2D, ConstantForce2D, FixedJoint2D, HingeJoint2D, PhysicsSettings2D, RigidBody2D, RuntimeBodyBinding, SurfaceEffector2D, TilemapCollider2D, set_physics_settings_2d};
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
    Tag(Option<crate::SceneTag>),
    NavSurface3D(Option<crate::NavMeshSurface3D>),
    RigidBody2D(Option<RigidBody2D>),
    FixedJoint2D(Option<FixedJoint2D>),
    RelativeJoint2D(Option<me_physics::RelativeJoint2D>),
    HingeJoint2D(Option<HingeJoint2D>),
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
    Toggle(Option<UiToggle>),
    ToggleGroup(Option<UiToggleGroup>),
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
                if !gradient_changed && !font::needs_normalization(value) { return Cow::Borrowed(self); }
                let mut text = font::normalize_ui_text_fonts(value.clone());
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
            Self::Tag(value) => Self::Tag(swap(&mut entity, value)),
            Self::NavSurface3D(value) => Self::NavSurface3D(swap(&mut entity, value)),
            Self::RigidBody2D(value) => Self::RigidBody2D(swap(&mut entity, value)),
            Self::FixedJoint2D(value) => Self::FixedJoint2D(swap(&mut entity, value)),
            Self::RelativeJoint2D(value) => Self::RelativeJoint2D(swap(&mut entity, value)),
            Self::HingeJoint2D(value) => Self::HingeJoint2D(swap(&mut entity, value)),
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
            Self::Toggle(value) => Self::Toggle(swap(&mut entity, value)),
            Self::ToggleGroup(value) => Self::ToggleGroup(swap(&mut entity, value)),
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
            | Self::Slider(Some(_)) | Self::Scrollbar(Some(_)) | Self::Toggle(Some(_)) | Self::Dropdown(Some(_)) | Self::CanvasGroup(Some(_))
            | Self::DragSource(Some(_)) | Self::DropZone(Some(_)) | Self::EventTrigger(Some(_)))
    }

    fn joint_binding(&mut self) -> Option<&mut RuntimeBodyBinding> {
        match self {
            Self::FixedJoint2D(Some(joint)) => Some(&mut joint.connected_body),
            Self::HingeJoint2D(Some(joint)) => Some(&mut joint.connected_body),
            _ => None,
        }
    }

    fn attaches_joint(&self) -> bool {
        matches!(self, Self::FixedJoint2D(Some(_)) | Self::HingeJoint2D(Some(_)))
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
            Self::Toggle(toggle) => *toggle = toggle.take().map(|toggle| toggle.map_bindings(rebind)),
            Self::DragSource(source) => *source = source.take().map(|source| source.map_bindings(rebind)),
            Self::DropZone(zone) => *zone = zone.take().map(|zone| zone.map_bindings(rebind)),
            Self::EventTrigger(trigger) => *trigger = trigger.take().map(|trigger| trigger.map_targets(rebind)),
            Self::Dropdown(dropdown) => *dropdown = dropdown.take().map(|dropdown| dropdown.map_bindings(rebind)),
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum AddedDependency {
    None,
    RectTransform,
    RigidBody2D,
    TextLinks { had_text: bool, had_rect: bool },
    PhysicsMaterial2DPath { tilemap: bool, previous_path: String },
}

fn validate_render_texture_path(path: &str) -> Result<(), TxError> {
    if !path.trim().is_empty() { me_asset::render_texture::normalized_path(path)?; }
    Ok(())
}

pub(super) fn apply_canvas_edit(world: &mut World, entity_bits: u64, component: &CanvasComponentEdit) -> Result<InverseOp, TxError> {
    let entity = Entity::from_bits(entity_bits);
    let component = component.resolve_joint(world);
    let live = world.get_entity_mut(entity).map_err(|_| TxError::UnknownEntity(entity_bits))?;
    if matches!(component.as_ref(), CanvasComponentEdit::RawImage(Some(_))) && live.contains::<UiImage>()
        || matches!(component.as_ref(), CanvasComponentEdit::Image(Some(_))) && live.contains::<crate::UiRawImage>() && !live.contains::<UiImage>() {
        return Err(TxError::InvalidRawImage("a graphic component already exists"));
    }
    // Keep an invalid archived field intact when the user edits another field.
    if let CanvasComponentEdit::RawImage(Some(value)) = component.as_ref() {
        let old = live.get::<crate::UiRawImage>();
        if !crate::UiRawImage::valid_uv(value.uv_rect)
            && !old.is_some_and(|old| old.uv_rect.map(f32::to_bits) == value.uv_rect.map(f32::to_bits)) {
            return Err(TxError::InvalidRawImage("UV Rect"));
        }
        if !crate::UiRawImage::valid_tint(value.tint)
            && !old.is_some_and(|old| old.tint.map(f32::to_bits) == value.tint.map(f32::to_bits)) {
            return Err(TxError::InvalidRawImage("Tint"));
        }
    } else if !matches!(component.as_ref(), CanvasComponentEdit::AspectRatioFitter(Some(value))
        if live.get::<AspectRatioFitter>().is_some_and(|old| old.aspect_ratio.to_bits() == value.aspect_ratio.to_bits())) {
        component.validate_author_value(live.get::<UiImage>(), live.get::<UiText>())?;
    }
    let component = component.canonical_author_value();
    let unchanged = match component.as_ref() {
        CanvasComponentEdit::OneWayPlatform2D(value) => {
            let previous = live.get::<OneWayPlatform2D>().copied();
            authoring_2d::validate_platform(previous, *value)?;
            authoring_2d::same_platform_value(previous, *value)
        }
        CanvasComponentEdit::Camera(value) => live.get::<Camera3D>() == value.as_ref(),
        CanvasComponentEdit::MeshSurfaceShader(value) => {
            if let Some(shader) = value {
                if !live.contains::<me_render::MeshRenderer>() { return Err(TxError::MissingMeshRenderer(entity_bits)); }
                me_asset::surface_shader::validate_reference(shader.guid, &shader.path)
                    .map_err(|_| TxError::InvalidMeshMaterial("expected a project WGSL shader reference"))?;
            }
            live.get::<crate::MeshSurfaceShaderRef>() == value.as_ref()
        }
        CanvasComponentEdit::MeshMaterial(field) => {
            let mesh = live.get::<me_render::MeshRenderer>().ok_or(TxError::MissingMeshRenderer(entity_bits))?;
            field.checked_previous(*mesh)? == *field
                && field.texture_slot().is_none_or(|(normal, _)| live.get::<MeshTextureRefs>().and_then(|textures| textures.get(normal)).is_none())
        }
        CanvasComponentEdit::MeshTexture { normal, layer, source } => {
            let mesh = live.get::<me_render::MeshRenderer>().ok_or(TxError::MissingMeshRenderer(entity_bits))?;
            let field = MeshMaterialField::texture(*normal, *layer);
            let previous = field.checked_previous(*mesh)?;
            let current = live.get::<MeshTextureRefs>().and_then(|textures| textures.get(*normal));
            current == source.as_ref() && (source.is_some() || previous == field)
        }
        CanvasComponentEdit::MeshMap { map, layer, source } => {
            let mesh = live.get::<me_render::MeshRenderer>().ok_or(TxError::MissingMeshRenderer(entity_bits))?;
            let mut copy = *mesh;
            map.set(&mut copy, *layer);
            super::validate_mesh_material(&copy)?;
            let current = live.get::<MeshTextureRefs>().and_then(|textures| textures.get_map(*map));
            current == source.as_ref() && (source.is_some() || map.layer(mesh) == *layer)
        }
        CanvasComponentEdit::Mesh(value, maps) => {
            let current = live.get::<me_render::MeshRenderer>();
            let textures = mesh_textures::nonempty(maps.as_deref());
            if value.is_none() && textures.is_some() {
                return Err(TxError::InvalidMeshMaterial("texture references require a MeshRenderer"));
            }
            let previous_textures = mesh_textures::nonempty(live.get::<MeshTextureRefs>());
            let mut next = *value;
            if let (Some(previous), Some(next)) = (current, &mut next) {
                mesh_textures::keep_unchanged_bindings(next, previous, textures, previous_textures);
            }
            current == next.as_ref() && previous_textures == textures
        }
        CanvasComponentEdit::MeshRendererFlags { enabled, cast, receive, dynamic } => {
            let mesh = live.get::<me_render::MeshRenderer>().ok_or(TxError::MissingMeshRenderer(entity_bits))?;
            (mesh.enabled, mesh.cast_shadows, mesh.receive_shadows, mesh.dynamic_occlusion) == (*enabled, *cast, *receive, *dynamic)
        }
        CanvasComponentEdit::MeshFilter { mesh_id, binding } => {
            let mesh = live.get::<me_render::MeshRenderer>().ok_or(TxError::MissingMeshRenderer(entity_bits))?;
            if live.contains::<me_render::SkinnedMesh3D>()
                || binding.is_none() && *mesh_id >= 6
                || binding.is_some() && *mesh_id != crate::skinning_3d::UNRESOLVED_MESH {
                return Err(TxError::InvalidMeshFilter);
            }
            live.get::<crate::skinning_3d::StaticMesh3D>() == binding.as_ref() && (binding.is_some() || mesh.mesh_id == *mesh_id)
        }
        CanvasComponentEdit::MeshRenderer(value, binding, textures) => {
            let current = live.get::<me_render::MeshRenderer>();
            if live.contains::<me_render::SkinnedMesh3D>() && (binding.is_some() || value.is_none()
                || current.map(|mesh| mesh.mesh_id) != value.map(|mesh| mesh.mesh_id)) {
                return Err(TxError::InvalidMeshFilter);
            }
            if value.is_none() && binding.is_some() { return Err(TxError::InvalidMeshFilter); }
            let textures = mesh_textures::nonempty(textures.as_ref());
            if value.is_none() && textures.is_some() {
                return Err(TxError::InvalidMeshMaterial("texture references require a MeshRenderer"));
            }
            let previous_textures = mesh_textures::nonempty(live.get::<MeshTextureRefs>());
            let mut next = *value;
            if let (Some(previous), Some(next)) = (current, &mut next) {
                if binding.is_some() { next.mesh_id = previous.mesh_id; }
                mesh_textures::keep_unchanged_bindings(next, previous, textures, previous_textures);
            }
            live.get::<crate::skinning_3d::StaticMesh3D>() == binding.as_ref() && current == next.as_ref() && previous_textures == textures
        }
        CanvasComponentEdit::DirectionalLight(value) => live.get::<me_render::DirectionalLight>() == value.as_ref(),
        CanvasComponentEdit::SpotLight(value) => live.get::<me_render::SpotLight>() == value.as_ref(),
        CanvasComponentEdit::PointLight(value) => {
            let fields = |light: &me_render::PointLight| (light.color, light.intensity, light.range);
            live.get::<me_render::PointLight>().map(fields) == value.as_ref().map(fields)
        }
        CanvasComponentEdit::CameraTargetTexture(value) => live.get::<crate::CameraTargetTexture>() == value.as_ref(),
        CanvasComponentEdit::ImageRenderTexture(value) => live.get::<UiImage>().ok_or(TxError::MissingRenderTextureImage(entity_bits))?.render_texture() == *value,
        CanvasComponentEdit::RawImage(value) => match (live.get::<crate::UiRawImage>(), value) {
            (Some(old), Some(new)) => old.texture == new.texture && old.raycast_target == new.raycast_target
                && old.uv_rect.map(f32::to_bits) == new.uv_rect.map(f32::to_bits)
                && old.tint.map(f32::to_bits) == new.tint.map(f32::to_bits),
            (None, None) => true,
            _ => false,
        },
        CanvasComponentEdit::Tag(value) => live.get::<crate::SceneTag>() == value.as_ref(),
        CanvasComponentEdit::CanvasRenderer(value) => live.get::<CanvasRendererSettings>() == value.as_ref(),
        CanvasComponentEdit::Text(value) => live.get::<UiText>() == value.as_ref(),
        CanvasComponentEdit::LocalizedText(value) => live.get::<crate::LocalizedTextBinding>() == value.as_ref(),
        CanvasComponentEdit::Dropdown(value) => live.get::<UiDropdown>() == value.as_ref(),
        CanvasComponentEdit::TextOverflow(value) => UiTextOverflow::canonical(live.get::<UiTextOverflow>().copied()) == *value,
        CanvasComponentEdit::TextLinks(value) => live.get::<UiTextLinks>() == value.as_ref(),
        CanvasComponentEdit::Shadow(value) => live.get::<UiShadow>() == value.as_ref(),
        CanvasComponentEdit::Outline(value) => live.get::<UiOutline>() == value.as_ref(),
        CanvasComponentEdit::Scrollbar(value) => live.get::<UiScrollbar>() == value.as_ref(),
        CanvasComponentEdit::VirtualList(value) => live.get::<crate::UiVirtualList>() == value.as_ref(),
        CanvasComponentEdit::EventTrigger(value) => live.get::<crate::UiEventTrigger>() == value.as_ref(),
        CanvasComponentEdit::AspectRatioFitter(value) => live.get::<AspectRatioFitter>() == value.as_ref(),
        CanvasComponentEdit::SurfaceEffector2D(value) => live.get::<SurfaceEffector2D>() == value.as_ref(),
        CanvasComponentEdit::ConstantForce2D(value) => live.get::<ConstantForce2D>().is_none_or(|old| old.is_normalized()) && live.get::<ConstantForce2D>() == value.as_ref(),
        CanvasComponentEdit::BuoyancyEffector2D(value) => live.get::<BuoyancyEffector2D>().is_none_or(|old| old.is_normalized()) && live.get::<BuoyancyEffector2D>() == value.as_ref(),
        CanvasComponentEdit::RelativeJoint2D(value) => live.get::<me_physics::RelativeJoint2D>() == value.as_ref(),
        CanvasComponentEdit::AreaDirectionalForce2D(value) => live.get::<AreaDirectionalForce2D>().is_none_or(|old| old.is_normalized()) && live.get::<AreaDirectionalForce2D>() == value.as_ref(),
        _ => false,
    };
    if unchanged { return Ok(InverseOp::Noop); }
    let added_rect = component.attaches_control() && !live.contains::<RectTransform>();
    let missing_body = component.attaches_joint() && !live.contains::<RigidBody2D>();
    let text_links_dependencies = matches!(component.as_ref(), CanvasComponentEdit::TextLinks(_)).then(|| AddedDependency::TextLinks {
        had_text: live.contains::<UiText>(), had_rect: live.contains::<RectTransform>(),
    });
    let material_path = super::physics_material_2d::canvas_material(component.as_ref()).and_then(|(tilemap, next)| {
        use super::physics_material_2d::path_hint;
        let previous = if tilemap {
            live.get::<TilemapCollider2D>().map(|collider| collider.material)
        } else {
            live.get::<Collider2D>().map(|collider| collider.material)
        };
        (next.is_none() || next != previous).then(|| AddedDependency::PhysicsMaterial2DPath {
            tilemap,
            previous_path: previous.map_or("", |_| path_hint(live.get::<crate::PhysicsMaterial2DPaths>(), tilemap)).to_owned(),
        })
    });
    let before = component.exchange(live);
    let added = if let Some(dependencies) = text_links_dependencies {
        dependencies
    } else if let Some(dependencies @ AddedDependency::PhysicsMaterial2DPath { tilemap, .. }) = material_path {
        super::physics_material_2d::write_path(&mut world.entity_mut(entity), tilemap, String::new());
        dependencies
    } else if added_rect {
        AddedDependency::RectTransform
    } else if missing_body && !before.attaches_joint() {
        AddedDependency::RigidBody2D
    } else {
        if missing_body { world.entity_mut(entity).remove::<RigidBody2D>(); }
        AddedDependency::None
    };
    Ok(InverseOp::RestoreCanvasComponent(entity, Box::new(before), added))
}

pub(super) fn restore_canvas_edit(world: &mut World, entity: Entity, component: &CanvasComponentEdit, added: AddedDependency) {
    let component = component.resolve_joint(world);
    if let Ok(live) = world.get_entity_mut(entity) {
        let missing_body = component.attaches_joint() && !live.contains::<RigidBody2D>();
        component.exchange(live);
        match added {
            AddedDependency::RectTransform => { world.entity_mut(entity).remove::<RectTransform>(); }
            AddedDependency::RigidBody2D => { world.entity_mut(entity).remove::<RigidBody2D>(); }
            AddedDependency::TextLinks { had_text, had_rect } => {
                let mut entity = world.entity_mut(entity);
                if !had_text { entity.remove::<UiText>(); }
                if !had_rect { entity.remove::<RectTransform>(); }
            }
            AddedDependency::PhysicsMaterial2DPath { tilemap, previous_path } => {
                super::physics_material_2d::write_path(&mut world.entity_mut(entity), tilemap, previous_path);
            }
            AddedDependency::None if missing_body => { world.entity_mut(entity).remove::<RigidBody2D>(); }
            AddedDependency::None => {}
        }
    }
}

/// An existing handle or a zero-based index into entities created earlier in this transaction.
#[derive(Clone, Copy, Debug)]
pub enum CanvasEntityTarget {
    Existing(Entity),
    Spawned(usize),
}

impl CanvasEntityTarget {
    pub(super) fn validate(self, world: &World, spawned_count: usize) -> Result<(), TxError> {
        match self {
            Self::Existing(entity) if world.get_entity(entity).is_err() => Err(TxError::UnknownEntity(entity.to_bits())),
            Self::Spawned(index) if index >= spawned_count => Err(TxError::UnknownSpawnIndex(index)),
            _ => Ok(()),
        }
    }

    pub(super) fn resolve(self, world: &World, spawned: &[Entity]) -> Result<Entity, TxError> {
        self.validate(world, spawned.len())?;
        let entity = match self { Self::Existing(entity) => entity, Self::Spawned(index) => spawned[index] };
        world.get_entity(entity).map(|_| entity).map_err(|_| TxError::UnknownEntity(entity.to_bits()))
    }

    fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        if let Self::Existing(entity) = self { rebind_entity(entities, entity); }
    }
}

pub(super) fn apply_control_binding(world: &mut World, owner: CanvasEntityTarget, slot: CanvasBindingSlot, target: Option<CanvasEntityTarget>, spawned: &[Entity]) -> Result<InverseOp, TxError> {
    let owner = owner.resolve(world, spawned)?;
    let previous = slot.binding(world, owner).ok_or(TxError::InvalidCanvasBinding(slot, CanvasBindingError::ComponentMissing))?;
    let binding = if let Some(target) = target {
        let target = target.resolve(world, spawned)?;
        slot.validate_target(world, owner, target).map_err(|err| TxError::InvalidCanvasBinding(slot, err))?;
        RuntimeCanvasEntityBinding::bind_in_world(world, target)
    } else {
        RuntimeCanvasEntityBinding::Unassigned
    };
    if matches!(slot, CanvasBindingSlot::VirtualListScrollRect | CanvasBindingSlot::VirtualListRowTemplate) && previous == binding {
        return Ok(InverseOp::Noop);
    }
    slot.set(world, owner, binding);
    Ok(InverseOp::RestoreControlBinding(owner, slot, previous))
}

#[derive(Clone, Copy, Debug)]
pub enum CanvasSpawnParent {
    Existing(Entity),
    Earlier(usize),
}

#[derive(Clone, Debug, Default)]
pub struct CanvasSpawn {
    pub name: String,
    pub parent: Option<CanvasSpawnParent>,
    pub local: LocalTransform,
    pub layer: u8,
    pub sibling_index: u32,
    pub components: Vec<CanvasComponentEdit>,
}

pub(super) fn validate_canvas_spawn(world: &World, records: &[CanvasSpawn]) -> Result<(), TxError> {
    for (index, record) in records.iter().enumerate() {
        for component in &record.components { component.validate_author_value(None, None)?; }
        if record.components.iter().any(|edit| matches!(edit, CanvasComponentEdit::RawImage(Some(_))))
            && record.components.iter().any(|edit| matches!(edit, CanvasComponentEdit::Image(Some(_)))) {
            return Err(TxError::InvalidRawImage("a graphic component already exists"));
        }
        match record.parent {
            Some(CanvasSpawnParent::Earlier(parent)) if parent >= index => return Err(TxError::InvalidSpawnParent),
            Some(CanvasSpawnParent::Existing(parent)) if world.get_entity(parent).is_err() => return Err(TxError::UnknownEntity(parent.to_bits())),
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn spawn_records(world: &mut World, records: &[CanvasSpawn], spawned: &mut Vec<Entity>) -> Result<InverseOp, TxError> {
    validate_canvas_spawn(world, records)?;
    let created: Vec<_> = records.iter().map(|record| record.allocate(world)).collect();
    for (record, &entity) in records.iter().zip(&created) { record.populate(world, entity, &created); }
    spawned.extend(&created);
    Ok(InverseOp::DespawnCanvas(created))
}

impl CanvasSpawn {
    pub(crate) fn spawn(&self, world: &mut World, earlier: &[Entity]) -> Entity {
        let entity = self.allocate(world);
        self.populate(world, entity, earlier);
        entity
    }

    pub(super) fn allocate(&self, world: &mut World) -> Entity {
        world.spawn((SceneName(self.name.clone()), self.local, WorldTransform::IDENTITY, SceneLayer(self.layer), SiblingIndex(self.sibling_index))).id()
    }

    pub(super) fn populate(&self, world: &mut World, entity: Entity, created: &[Entity]) {
        if let Some(parent) = self.parent {
            let parent = match parent { CanvasSpawnParent::Existing(entity) => entity, CanvasSpawnParent::Earlier(index) => created[index] };
            world.entity_mut(entity).insert(ParentEntity(parent));
        }
        for component in &self.components {
            component.resolve_joint(world).canonical_author_value().exchange(world.entity_mut(entity));
        }
    }
}

pub(super) fn validate_physics_settings_2d(settings: PhysicsSettings2D) -> Result<(), TxError> {
    if settings.gravity.into_iter().all(f32::is_finite) { Ok(()) } else { Err(TxError::InvalidPhysicsGravity) }
}

pub(super) fn apply_physics_settings_2d(world: &mut World, settings: PhysicsSettings2D) -> Result<InverseOp, TxError> {
    validate_physics_settings_2d(settings)?;
    let previous = world.get_resource::<PhysicsSettings2D>().copied().unwrap_or_default();
    set_physics_settings_2d(world, settings);
    Ok(InverseOp::RestorePhysicsSettings2D(previous))
}

impl TransactionLog {
    /// Rebind undo/redo history after a snapshot restore or replayed creation allocates new ECS handles.
    pub fn rebind_scene_entities(&mut self, entities: &HashMap<u64, Entity>) {
        self.rebind_history(entities, &HashMap::new());
    }

    pub(super) fn rebind_history(&mut self, entities: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        if entities.is_empty() { return; }
        for tx in self.undo_stack.iter_mut().chain(&mut self.redo_stack) {
            tx.rebind(entities, stable_ids);
        }
    }
}

impl CommittedTransaction {
    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        if entities.is_empty() { return; }
        let rebind_bits = |bits: &mut u64| {
            if let Some(new) = entities.get(bits) { *bits = new.to_bits(); }
        };
        self.spawned_entities.iter_mut().for_each(|entity| rebind_entity(entities, entity));
        for op in &mut self.forward_ops {
            match op {
                SceneOp::CreateSpriteIkTarget2D { host_bits, .. } => rebind_bits(host_bits),
                SceneOp::SetTimelinePlayer { entity_bits, .. } | SceneOp::SetAnimatorController { entity_bits, .. } => rebind_bits(entity_bits),
                SceneOp::Spawn { .. } | SceneOp::SpawnSpotLight { .. } | SceneOp::SpawnParticle2D { .. } | SceneOp::SpawnPhysics3D { .. } | SceneOp::SpawnSpriteShape2D { .. }
                | SceneOp::ReorderSpawned { .. } | SceneOp::SetPhysicsSettings2D(_) | SceneOp::SetPhysicsSettings3D(_) => {}
                SceneOp::SpawnGltfModel { parent, .. } | SceneOp::SpawnStaticGltfModel { parent, .. } | SceneOp::SpawnCameraFollow2D { parent, .. } | SceneOp::SpawnTimelineDirector { parent, .. } => {
                    if let Some(parent) = parent { rebind_entity(entities, parent); }
                }
                SceneOp::AddCameraFollow2D { entity_bits, follow } | SceneOp::UpdateCameraFollow2D { entity_bits, follow } => {
                    rebind_bits(entity_bits);
                    crate::format::camera_follow::rebind(follow, entities);
                }
                SceneOp::SetVirtualCamera2D { entity_bits, rig, .. } => {
                    rebind_bits(entity_bits);
                    if let Some(rig) = rig { crate::format::virtual_camera::rebind(rig, entities); }
                }
                SceneOp::SetCameraStack2D { entity_bits, stack } => {
                    rebind_bits(entity_bits);
                    if let Some(stack) = stack { crate::format::camera_stack::rebind(stack, entities); }
                }
                SceneOp::RemoveLodGroup { entity_bits } => rebind_bits(entity_bits),
                SceneOp::SetLodGroup { entity_bits, group } => {
                    rebind_bits(entity_bits);
                    crate::format::lod_group::rebind(group, entities);
                }
                SceneOp::SpawnTilemap { grid, .. } => {
                    if let Some(grid) = grid { rebind_entity(entities, grid); }
                }
                SceneOp::SpawnCanvas(records) => {
                    for record in records {
                        if let Some(CanvasSpawnParent::Existing(entity)) = &mut record.parent { rebind_entity(entities, entity); }
                        for component in &mut record.components { component.rebind(entities, stable_ids); }
                    }
                }
                SceneOp::PasteSubtree { subtree, parent, .. } => {
                    if let Some(parent) = parent { rebind_entity(entities, parent); }
                    subtree.rebind_scene_entities(entities);
                }
                SceneOp::InstantiatePrefab { canvas_parent, .. } => {
                    if let Some(parent) = canvas_parent { rebind_entity(entities, parent); }
                }
                SceneOp::SetCollisionMasks3D { updates } => updates.iter_mut().for_each(|(bits, _)| rebind_bits(bits)),
                SceneOp::SetCompositeCollider2D { entity_bits, .. } | SceneOp::SetPhysicsMaterial2D { entity_bits, .. } => rebind_bits(entity_bits),
                SceneOp::SetCompositeMembers2D { group_bits, members } => {
                    if let Some(bits) = group_bits { rebind_bits(bits); }
                    members.iter_mut().for_each(rebind_bits);
                }
                SceneOp::EditJoint3D { entity_bits, edit } => { rebind_bits(entity_bits); edit.rebind(entities, stable_ids); }
                SceneOp::SetPrefabLinks(links) => {
                    for (owner, node) in links { rebind_entity(entities, owner); rebind_entity(entities, &mut node.instance_root); }
                }
                SceneOp::RevertPrefabInstance { instance_root_bits } | SceneOp::RevertPrefabInstanceWithOrigin { instance_root_bits }
                | SceneOp::UnpackPrefabInstance { instance_root_bits } => rebind_bits(instance_root_bits),
                SceneOp::RevertPrefabField { entity_bits, .. } | SceneOp::RevertPrefabComponent { entity_bits, .. } | SceneOp::SetPrefabField { entity_bits, .. }
                | SceneOp::Despawn { entity_bits } | SceneOp::SetName { entity_bits, .. } | SceneOp::SetTransform { entity_bits, .. }
                | SceneOp::SetRigidBody3D { entity_bits, .. } | SceneOp::SetCollider3D { entity_bits, .. } | SceneOp::SetColliderMaterial3D { entity_bits, .. } | SceneOp::SetSceneLayer { entity_bits, .. }
                | SceneOp::SetColliderGeometry3D { entity_bits, .. } | SceneOp::SetCharacterController3D { entity_bits, .. }
                | SceneOp::SetMeshMaterial { entity_bits, .. } | SceneOp::SetMeshColor { entity_bits, .. } | SceneOp::SetSkinnedMesh3D { entity_bits, .. } | SceneOp::SetRig3D { entity_bits, .. } | SceneOp::SetAnimatorMotion3D { entity_bits, .. } | SceneOp::PatchTileCells { entity_bits, .. }
                | SceneOp::EditParticle2D { entity_bits, .. } | SceneOp::SetParticle3D { entity_bits, .. } | SceneOp::SetParticleModules3D { entity_bits, .. } | SceneOp::EditTrail2D { entity_bits, .. } | SceneOp::SetGridLayout { entity_bits, .. } | SceneOp::SetGridCellSize { entity_bits, .. } | SceneOp::SetTilemapStyle { entity_bits, .. }
                | SceneOp::SetNavMeshSurface3D { entity_bits, .. } | SceneOp::SetNavMeshLink3D { entity_bits, .. } | SceneOp::SetNavMeshObstacle3D { entity_bits, .. } | SceneOp::SetNavAgent3D { entity_bits, .. }
                | SceneOp::SetLineRenderer2D { entity_bits, .. }
                | SceneOp::AddSpriteShape2D { entity_bits } | SceneOp::UpdateSpriteShape2D { entity_bits, .. } | SceneOp::RemoveSpriteShape2D { entity_bits }
                | SceneOp::RemoveCameraFollow2D { entity_bits } | SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits } | SceneOp::RemoveCamera3D { entity_bits } | SceneOp::SetSpotLight { entity_bits, .. } | SceneOp::SetLight3D { entity_bits, .. } | SceneOp::SetCameraActive { entity_bits, .. }
                | SceneOp::AddLight2D { entity_bits, .. } | SceneOp::UpdateLight2D { entity_bits, .. }
                | SceneOp::RemoveLight2D { entity_bits } | SceneOp::AddShadowCaster2D { entity_bits, .. } | SceneOp::UpdateShadowCaster2D { entity_bits, .. }
                | SceneOp::AddSortingGroup { entity_bits, .. } | SceneOp::UpdateSortingGroup { entity_bits, .. }
                | SceneOp::RemoveSortingGroup { entity_bits } | SceneOp::WrapWithSpawnedParent { entity_bits, .. } | SceneOp::ReorderSibling { entity_bits, .. } | SceneOp::ReparentToSpawned { entity_bits, .. }
                | SceneOp::RemoveShadowCaster2D { entity_bits } | SceneOp::SetSpriteLightMode { entity_bits, .. }
                | SceneOp::SetAudioSource { entity_bits, .. } | SceneOp::SetAudioListener { entity_bits, .. } | SceneOp::SetAudioListenerState { entity_bits, .. }
                | SceneOp::SetSharedSpriteSkeleton2D { entity_bits, .. }
                | SceneOp::SetSpriteIk2D { entity_bits, .. }
                | SceneOp::SetSpriteSkin2D { entity_bits, .. } => rebind_bits(entity_bits),
                SceneOp::SetCanvasComponent { entity_bits, component } => {
                    rebind_bits(entity_bits);
                    component.rebind(entities, stable_ids);
                }
                SceneOp::BindCanvasControl { owner, target, .. } => {
                    owner.rebind(entities);
                    if let Some(target) = target { target.rebind(entities); }
                }
                SceneOp::SetScripts { entity_bits, before, after } => {
                    rebind_bits(entity_bits);
                    super::script_transaction::rebind_scripts(before, entities);
                    super::script_transaction::rebind_scripts(after, entities);
                }
                SceneOp::SetParent { entity_bits, parent_bits } | SceneOp::ReparentEntity { entity_bits, new_parent_bits: parent_bits, .. } => {
                    rebind_bits(entity_bits);
                    if let Some(parent) = parent_bits { rebind_bits(parent); }
                }
            }
        }
        for replay in self.prefab_replay.iter_mut().flatten() { replay.rebind(entities); }
        for op in &mut self.inverse_ops { op.rebind(entities, stable_ids); }
    }
}

impl InverseOp {
    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        let rebind = |entity: &mut Entity| rebind_entity(entities, entity);
        match self {
            Self::RestorePrefabNode(snapshot) => rebind(&mut snapshot.entity),
            Self::RemoveCreatedSpriteIkTarget(created) => created.rebind(entities, stable_ids),
            Self::RestorePrefabOverrides(entity, _) => rebind(entity),
            Self::RestorePrefabInstance(instance) => instance.operations.iter_mut().for_each(|op| op.rebind(entities, stable_ids)),
            Self::RestorePrefabLinks(links) => {
                for (owner, node) in links {
                    rebind(owner);
                    if let Some(node) = node { rebind(&mut node.instance_root); }
                }
            }
            Self::DespawnSpawned(entity) | Self::RestoreName(entity, _) | Self::RestoreTransform(entity, _)
            | Self::RestoreMesh(entity, _) | Self::RestoreMeshMaterial(entity, ..) | Self::RestoreSkinBinding(entity, _) | Self::RestoreRig3D(entity, _) | Self::RestoreAnimatorMotion3D(entity, ..) | Self::RestoreTimelinePlayer(entity, _)
            | Self::RestoreAnimatorController(entity, _) | Self::RestoreGrid2D(entity, _) | Self::RestoreTilemapStyle(entity, _)
            | Self::PatchTileCells(entity, _) | Self::RestoreParticle(entity, _) | Self::RestoreParticle3D(entity, ..) | Self::RestoreParticleModules3D(entity, _) | Self::RestoreTrail(entity, _)
            | Self::RestoreNavMeshSurface3D(entity, _) | Self::RestoreNavMeshLink3D(entity, _) | Self::RestoreNavMeshObstacle3D(entity, _) | Self::RestoreNavAgent3D(entity, _)
            | Self::RestoreLineRenderer2D(entity, _)
            | Self::RestoreSpriteShape2D(entity, _)
            | Self::RestoreSortingGroup(entity, _) | Self::RemoveSortingGroupWithTransforms(entity, ..)
            | Self::RestoreLightingComponent(entity, _) | Self::RestoreSpriteLightMode(entity, _)
            | Self::RestoreAudioSource(entity, _) | Self::RestoreAudioListener(entity, _)
            | Self::RestorePhysicsMaterial2D(entity, ..)
            | Self::RestoreSharedSpriteSkeleton2D(entity, _)
            | Self::RestoreSpriteIk2D(entity, _) | Self::RestoreSpriteSkin2D(entity, _) | Self::RestoreSpotLight(entity, _) | Self::RestoreLight3D(entity, _) | Self::RestoreCamera3D(entity, _) => rebind(entity),
            Self::RestoreCameraFollow(entity, before) => {
                rebind(entity);
                if let Some(follow) = &mut before.follow { crate::format::camera_follow::rebind(follow, entities); }
            }
            Self::RestoreVirtualCamera(entity, _, rig) => {
                rebind(entity);
                if let Some(rig) = rig { crate::format::virtual_camera::rebind(rig, entities); }
            }
            Self::RestoreCameraStack(entity, stack) => {
                rebind(entity);
                if let Some(stack) = stack { crate::format::camera_stack::rebind(stack, entities); }
            }
            Self::RestoreLodGroup(entity, group) => {
                rebind(entity);
                if let Some(group) = group { crate::format::lod_group::rebind(group, entities); }
            }
            Self::RestoreCanvasComponent(entity, component, _) => {
                rebind(entity);
                component.rebind(entities, stable_ids);
            }
            Self::RestoreControlBinding(entity, _, binding) => {
                rebind(entity);
                rebind_control_binding(entities, binding);
            }
            Self::RestoreScripts(entity, scripts) => {
                rebind(entity);
                super::script_transaction::rebind_scripts(scripts, entities);
            }
            Self::DespawnCanvas(entities) => entities.iter_mut().for_each(rebind),
            Self::RestoreHierarchyPlacement { entity, old_parent, peer_siblings, .. } => super::sorting_group_transaction::rebind_placement(entities, entity, old_parent, peer_siblings),
            Self::RestoreParent(entity, parent) => {
                rebind(entity);
                if let Some(parent) = parent { rebind(parent); }
            }
            Self::RespawnRemoved(removed) => removed.rebind(entities, stable_ids),
            Self::RestorePhysics3D(before) => before.rebind(entities),
            Self::RestoreJoint3D(before) => before.rebind(entities, stable_ids),
            Self::RestoreComposite2D(before) => before.rebind(entities),
            Self::RestorePhysicsSettings2D(_) | Self::Noop => {}
        }
    }
}

#[cfg(test)]
#[path = "canvas_transaction_tests.rs"]
mod tests;
