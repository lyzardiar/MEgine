//! Validation, application, and undo restoration for `CanvasComponentEdit`.

use super::{
    AreaDirectionalForce2D, AspectRatioFitter, BuoyancyEffector2D, Camera3D, CanvasComponentEdit,
    CanvasRendererSettings, Collider2D, ConstantForce2D, InverseOp, MeshMaterialField,
    MeshTextureRefs, OneWayPlatform2D, RectTransform, RigidBody2D, SurfaceEffector2D,
    TilemapCollider2D, TxError, UiDropdown, UiImage, UiOutline, UiScrollbar, UiShadow, UiText,
    UiTextLinks, UiTextOverflow, authoring_2d, mesh_textures,
};
use bevy_ecs::prelude::*;

#[derive(Clone, Debug)]
pub(in crate::transaction) enum AddedDependency {
    None,
    RectTransform,
    RigidBody2D,
    TextLinks { had_text: bool, had_rect: bool },
    PhysicsMaterial2DPath { tilemap: bool, previous_path: String },
    StaticFlagsSync { previous_static: Option<crate::SceneStatic> },
    StaticSync { previous_flags: Option<crate::SceneStaticFlags> },
}

pub(super) fn validate_render_texture_path(path: &str) -> Result<(), TxError> {
    if !path.trim().is_empty() { me_asset::render_texture::normalized_path(path)?; }
    Ok(())
}

pub(in crate::transaction) fn apply_canvas_edit(world: &mut World, entity_bits: u64, component: &CanvasComponentEdit) -> Result<InverseOp, TxError> {
    let entity = Entity::from_bits(entity_bits);
    let component = component.resolve_joint(world);
    if world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(entity_bits)); }
    component.validate_joint(world, entity)?;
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
            crate::transaction::validate_mesh_material(&copy)?;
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
                && old.preserve_aspect == new.preserve_aspect
                && old.raycast_padding.map(f32::to_bits) == new.raycast_padding.map(f32::to_bits)
                && old.uv_rect.map(f32::to_bits) == new.uv_rect.map(f32::to_bits)
                && old.tint.map(f32::to_bits) == new.tint.map(f32::to_bits),
            (None, None) => true,
            _ => false,
        },
        CanvasComponentEdit::Tag(value) => live.get::<crate::SceneTag>() == value.as_ref(),
        CanvasComponentEdit::StaticFlags(value) => {
            let expected_static = value.map(|flags| crate::SceneStatic(!flags.is_empty()));
            live.get::<crate::SceneStaticFlags>() == value.as_ref()
                && live.get::<crate::SceneStatic>() == expected_static.as_ref()
        }
        CanvasComponentEdit::CanvasRenderer(value) => live.get::<CanvasRendererSettings>() == value.as_ref(),
        CanvasComponentEdit::Text(value) => live.get::<UiText>() == value.as_ref(),
        CanvasComponentEdit::LocalizedText(value) => live.get::<crate::LocalizedTextBinding>() == value.as_ref(),
        CanvasComponentEdit::Dropdown(value) => live.get::<UiDropdown>() == value.as_ref(),
        CanvasComponentEdit::TextOverflow(value) => UiTextOverflow::canonical(live.get::<UiTextOverflow>().copied()) == *value,
        CanvasComponentEdit::TextLinks(value) => live.get::<UiTextLinks>() == value.as_ref(),
        CanvasComponentEdit::Shadow(value) => live.get::<UiShadow>() == value.as_ref(),
        CanvasComponentEdit::Outline(value) => live.get::<UiOutline>() == value.as_ref(),
        CanvasComponentEdit::Scrollbar(value) => live.get::<UiScrollbar>() == value.as_ref(),
        CanvasComponentEdit::ProgressBar(value) => live.get::<crate::UiProgressBar>() == value.as_ref(),
        CanvasComponentEdit::VirtualList(value) => live.get::<crate::UiVirtualList>() == value.as_ref(),
        CanvasComponentEdit::EventTrigger(value) => live.get::<crate::UiEventTrigger>() == value.as_ref(),
        CanvasComponentEdit::AspectRatioFitter(value) => live.get::<AspectRatioFitter>() == value.as_ref(),
        CanvasComponentEdit::SurfaceEffector2D(value) => live.get::<SurfaceEffector2D>() == value.as_ref(),
        CanvasComponentEdit::ConstantForce2D(value) => live.get::<ConstantForce2D>().is_none_or(|old| old.is_normalized()) && live.get::<ConstantForce2D>() == value.as_ref(),
        CanvasComponentEdit::BuoyancyEffector2D(value) => live.get::<BuoyancyEffector2D>().is_none_or(|old| old.is_normalized()) && live.get::<BuoyancyEffector2D>() == value.as_ref(),
        CanvasComponentEdit::RelativeJoint2D(value) => live.get::<me_physics::RelativeJoint2D>() == value.as_ref(),
        CanvasComponentEdit::FixedJoint2D(value) => live.get::<me_physics::FixedJoint2D>() == value.as_ref() && (value.is_none() || live.contains::<RigidBody2D>()),
        CanvasComponentEdit::HingeJoint2D(value) => live.get::<me_physics::HingeJoint2D>() == value.as_ref() && (value.is_none() || live.contains::<RigidBody2D>()),
        CanvasComponentEdit::DistanceJoint2D(value) => live.get::<me_physics::DistanceJoint2D>() == value.as_ref() && (value.is_none() || live.contains::<RigidBody2D>()),
        CanvasComponentEdit::SpringJoint2D(value) => live.get::<me_physics::SpringJoint2D>() == value.as_ref() && (value.is_none() || live.contains::<RigidBody2D>()),
        CanvasComponentEdit::PrismaticJoint2D(value) => live.get::<me_physics::PrismaticJoint2D>() == value.as_ref() && (value.is_none() || live.contains::<RigidBody2D>()),
        CanvasComponentEdit::AreaDirectionalForce2D(value) => live.get::<AreaDirectionalForce2D>().is_none_or(|old| old.is_normalized()) && live.get::<AreaDirectionalForce2D>() == value.as_ref(),
        _ => false,
    };
    if unchanged { return Ok(InverseOp::Noop); }
    let added_rect = component.attaches_control() && !live.contains::<RectTransform>();
    let missing_body = component.attaches_joint() && !live.contains::<RigidBody2D>();
    let text_links_dependencies = matches!(component.as_ref(), CanvasComponentEdit::TextLinks(_)).then(|| AddedDependency::TextLinks {
        had_text: live.contains::<UiText>(), had_rect: live.contains::<RectTransform>(),
    });
    let material_path = crate::transaction::physics_material_2d::canvas_material(component.as_ref()).and_then(|(tilemap, next)| {
        use crate::transaction::physics_material_2d::path_hint;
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
    let static_flags_sync = matches!(component.as_ref(), CanvasComponentEdit::StaticFlags(_))
        .then(|| live.get::<crate::SceneStatic>().copied());
    let static_sync = matches!(component.as_ref(), CanvasComponentEdit::Static(_))
        .then(|| live.get::<crate::SceneStaticFlags>().copied());
    let before = component.exchange(live);
    let added = if let Some(previous_static) = static_flags_sync {
        if let CanvasComponentEdit::StaticFlags(next) = component.as_ref() {
            let mut entity_mut = world.entity_mut(entity);
            match next {
                Some(flags) => { entity_mut.insert(crate::SceneStatic(!flags.is_empty())); }
                None => { entity_mut.remove::<crate::SceneStatic>(); }
            }
        }
        AddedDependency::StaticFlagsSync { previous_static }
    } else if let Some(previous_flags) = static_sync {
        if let CanvasComponentEdit::Static(next) = component.as_ref() {
            let mut entity_mut = world.entity_mut(entity);
            match next {
                Some(s) => { entity_mut.insert(crate::SceneStaticFlags::from_bool(s.0)); }
                None => { entity_mut.remove::<crate::SceneStaticFlags>(); }
            }
        }
        AddedDependency::StaticSync { previous_flags }
    } else if let Some(dependencies) = text_links_dependencies {
        dependencies
    } else if let Some(dependencies @ AddedDependency::PhysicsMaterial2DPath { tilemap, .. }) = material_path {
        crate::transaction::physics_material_2d::write_path(&mut world.entity_mut(entity), tilemap, String::new());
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

pub(in crate::transaction) fn restore_canvas_edit(world: &mut World, entity: Entity, component: &CanvasComponentEdit, added: AddedDependency) {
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
                crate::transaction::physics_material_2d::write_path(&mut world.entity_mut(entity), tilemap, previous_path);
            }
            AddedDependency::StaticFlagsSync { previous_static } => {
                let mut entity = world.entity_mut(entity);
                match previous_static {
                    Some(value) => { entity.insert(value); }
                    None => { entity.remove::<crate::SceneStatic>(); }
                }
            }
            AddedDependency::StaticSync { previous_flags } => {
                let mut entity = world.entity_mut(entity);
                match previous_flags {
                    Some(value) => { entity.insert(value); }
                    None => { entity.remove::<crate::SceneStaticFlags>(); }
                }
            }
            AddedDependency::None if missing_body => { world.entity_mut(entity).remove::<RigidBody2D>(); }
            AddedDependency::None => {}
        }
    }
}
