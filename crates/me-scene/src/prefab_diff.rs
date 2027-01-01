//! Authored Prefab fields and canonical per-field comparison.
use crate::{CanvasComponentEdit, CanvasEntityBinding, EntityRecord, prefab_instance::remap_prefab_record_references};
use crate::prefab_image_fill::{PrefabImageFillField, PrefabImageRevert, prefab_image_fill_overrides, revert_prefab_image};
use serde::{Serialize, de::DeserializeOwned};
use std::{collections::{BTreeSet, HashMap}, fmt, str::FromStr};

mod canonical;
mod fields;
mod aspect_ratio;
pub(crate) mod authoring_2d;
pub(crate) mod canvas_assets;
pub(crate) mod sprite_bindings;
mod graphic_effects;
pub(crate) mod nav_agent;
mod nav_link;
pub(crate) mod nav_obstacle;
pub(crate) use nav_link::bits as nav_link_bits;
mod image_alpha;
mod text_style;
pub(crate) mod merge;
mod mesh_textures;
pub(crate) use mesh_textures::identity as mesh_texture_identity;
mod placement;
pub use placement::reparent_canvas_rect;
mod reconcile;
pub use reconcile::{PrefabReconcileReport, reconcile_scene_prefabs};
pub use reconcile::{PrefabVariantMaterializationError, materialize_scene_prefabs, materialize_scene_variants};
pub(crate) use reconcile::reconcile_selected_prefabs;
pub use crate::prefab_instance::upgrade_prefab;
mod slots;

pub const ROOT_PLACEMENT_KEYS: &[&str] = &["parent_id", "sibling_index", "transform.translation", "rect_transform.anchored_position"];

/// Canvas serializes its scaler inline, but each component has its own Inspector commands.
pub(crate) const EMBEDDED_SCALER_FIELDS: &[&str] = &["ui_canvas.scale_mode", "ui_canvas.reference_resolution", "ui_canvas.match_width_or_height", "ui_canvas.scale_factor", "ui_canvas.fallback_screen_dpi", "ui_canvas.default_sprite_dpi", "ui_canvas.reference_pixels_per_unit"];

pub fn in_component_scope(key: &str, component: &str) -> bool {
    if EMBEDDED_SCALER_FIELDS.contains(&key) { return component == "canvas_scaler"; }
    if component == "collider_3d" && matches!(key, "collider_material_3d" | "collider_material_3d.path"
        | "physics_combine_3d" | "physics_combine_3d.friction" | "physics_combine_3d.restitution") { return true; }
    key == component || key.strip_prefix(component).is_some_and(|tail| tail.starts_with('.'))
}

#[derive(Debug, thiserror::Error)]
pub enum PrefabDiffError {
    #[error("unknown Prefab field {0}")]
    UnknownField(String),
    #[error("Prefab fields require finite numbers")]
    NonFinite,
    #[error("Prefab component or script slot is absent")]
    ComponentMissing,
    #[error("Prefab field requires a value")]
    RequiredValue,
    #[error("invalid Prefab field value: {0}")]
    InvalidValue(String),
    #[error("Prefab script slot ID space exhausted")]
    ScriptSlotExhausted,
    #[error("Prefab scene record ID space exhausted")]
    RecordIdExhausted,
}

impl serde::ser::Error for PrefabDiffError {
    fn custom<T: fmt::Display>(error: T) -> Self { Self::InvalidValue(error.to_string()) }
}

/// Inspector sections share one serialized MeshRenderer. Presence is always
/// a whole-component operation and is deliberately absent from these lists.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrefabMeshSection { Filter, Renderer, Material }

impl PrefabMeshSection {
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Filter => &["mesh.mesh_id"],
            Self::Renderer => &["mesh.enabled", "mesh.cast_shadows", "mesh.receive_shadows", "mesh.dynamic_occlusion"],
            Self::Material => &[
                "mesh.base_color", "mesh.metallic", "mesh.roughness", "mesh.emissive", "mesh.shading_model",
                "mesh.albedo_tex", "mesh.normal_tex", "mesh.orm_tex", "mesh.emissive_tex", "mesh.alpha_cutoff",
                "mesh.double_sided", "mesh.transparent", "mesh.normal_scale", "mesh.uv_tiling", "mesh.uv_offset", "mesh_surface_shader",
            ],
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PrefabFieldId(String);

/// Distinguishes serialized slot identity metadata from user-facing override keys.
pub fn is_script_slot_identity_marker(key: &str) -> bool {
    key.strip_suffix(".@inherited").is_some_and(|key| matches!(slots::script_path(key), Some((_, slots::ScriptField::Slot))))
}

/// Internal link state is saved with a missing source, but cannot be edited or applied.
pub fn is_override_metadata(key: &str) -> bool {
    is_script_slot_identity_marker(key) || key.starts_with('@')
}

impl PrefabFieldId {
    pub fn as_str(&self) -> &str { &self.0 }

    pub fn inspector_component(&self) -> Option<&str> {
        if EMBEDDED_SCALER_FIELDS.contains(&self.as_str()) { Some("canvas_scaler") } else { self.component_key() }
    }

    pub fn component_key(&self) -> Option<&str> {
        if let Some(script) = self.0.strip_prefix("scripts.") {
            return Some(&self.0[..8 + script.split('.').next()?.len()]);
        }
        if let Some((prefix, _)) = self.0.split_once('.') { return Some(prefix); }
        fields::components().any(|component| component.whole.key == self.0).then_some(&self.0)
    }

    pub fn is_root_placement(&self, is_instance_root: bool) -> bool {
        is_instance_root && ROOT_PLACEMENT_KEYS.contains(&self.as_str())
    }

    pub(crate) fn is_variant_presence(&self) -> bool {
        fields::components().any(|component| component.optional && component.whole.key == self.0)
            || matches!(slots::script_path(&self.0), Some((_, slots::ScriptField::Slot)))
    }

    pub(crate) fn supports_variant_remove(&self) -> bool {
        self.is_variant_presence() || animation_slot(&self.0).is_some()
            || matches!(slots::script_path(&self.0), Some((_, slots::ScriptField::Export(_))))
    }
}

impl fmt::Display for PrefabFieldId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) }
}

impl FromStr for PrefabFieldId {
    type Err = PrefabDiffError;

    fn from_str(key: &str) -> Result<Self, Self::Err> {
        if fields::field(key).is_some() || animation_slot(key).is_some() || slots::script_path(key).is_some() {
            Ok(Self(key.into()))
        } else {
            Err(PrefabDiffError::UnknownField(key.into()))
        }
    }
}

fn animation_slot(key: &str) -> Option<u32> { slots::slot_id(key.strip_prefix(slots::ANIMATION_BINDING)?) }

/// Owned field value for transactions and the Inspector, with a typed RON payload.
#[derive(Clone, Debug)]
pub struct PrefabFieldValue {
    ron: String,
    comparable: Vec<u8>,
    historical_bits: Option<String>,
}

impl PrefabFieldValue {
    pub fn new<T: Serialize + ?Sized>(value: &T) -> Result<Self, PrefabDiffError> { Self::project(value, value) }

    #[cfg(feature = "ron-format")]
    fn project<T: Serialize + ?Sized, U: Serialize + ?Sized>(value: &T, comparable: &U) -> Result<Self, PrefabDiffError> {
        let comparable = canonical::encode(comparable)?;
        let ron = ron::to_string(value).map_err(|error| PrefabDiffError::InvalidValue(error.to_string()))?;
        Ok(Self { ron, comparable, historical_bits: None })
    }

    #[cfg(not(feature = "ron-format"))]
    fn project<T: Serialize + ?Sized, U: Serialize + ?Sized>(_value: &T, _comparable: &U) -> Result<Self, PrefabDiffError> {
        Err(PrefabDiffError::InvalidValue("RON format disabled in this build".into()))
    }

    fn read(value: &impl Serialize) -> Result<Option<Self>, PrefabDiffError> { Self::new(value).map(Some) }

    /// Keep non-finite source values losslessly for comparison and undo, including NaN payloads.
    #[cfg(feature = "ron-format")]
    fn archived<T: Serialize, B: Serialize>(value: &T, bits: B) -> Result<Self, PrefabDiffError> {
        match Self::new(value) {
            Err(PrefabDiffError::NonFinite) => {
                let mut field = Self::project(value, &bits)?;
                field.historical_bits = Some(ron::to_string(&bits).map_err(|error| PrefabDiffError::InvalidValue(error.to_string()))?);
                Ok(field)
            }
            result => result,
        }
    }

    #[cfg(not(feature = "ron-format"))]
    fn archived<T: Serialize, B: Serialize>(_value: &T, _bits: B) -> Result<Self, PrefabDiffError> {
        Err(PrefabDiffError::InvalidValue("RON format disabled in this build".into()))
    }

    #[cfg(feature = "ron-format")]
    fn decode_archived<T: DeserializeOwned, B: DeserializeOwned>(&self, from_bits: impl FnOnce(B) -> T) -> Result<T, PrefabDiffError> {
        let invalid = |error: ron::error::SpannedError| PrefabDiffError::InvalidValue(error.to_string());
        if let Some(bits) = &self.historical_bits { return ron::from_str(bits).map(from_bits).map_err(invalid); }
        ron::from_str(self.as_ron()).map_err(invalid)
    }

    #[cfg(not(feature = "ron-format"))]
    fn decode_archived<T: DeserializeOwned, B: DeserializeOwned>(&self, _from_bits: impl FnOnce(B) -> T) -> Result<T, PrefabDiffError> {
        Err(PrefabDiffError::InvalidValue("RON format disabled in this build".into()))
    }

    pub fn as_ron(&self) -> &str { &self.ron }

    #[cfg(feature = "ron-format")]
    pub(crate) fn from_variant_ron(value: &ron::value::RawValue) -> Self {
        Self { ron: value.get_ron().to_owned(), comparable: Vec::new(), historical_bits: None }
    }

    #[cfg(not(feature = "ron-format"))]
    pub(crate) fn from_variant_ron(value: &str) -> Self {
        Self { ron: value.to_owned(), comparable: Vec::new(), historical_bits: None }
    }

    #[cfg(feature = "ron-format")]
    pub fn decode<T: DeserializeOwned + Serialize>(&self) -> Result<T, PrefabDiffError> {
        let value = ron::from_str(&self.ron).map_err(|error| PrefabDiffError::InvalidValue(error.to_string()))?;
        canonical::encode(&value)?;
        Ok(value)
    }

    #[cfg(not(feature = "ron-format"))]
    pub fn decode<T: DeserializeOwned + Serialize>(&self) -> Result<T, PrefabDiffError> {
        Err(PrefabDiffError::InvalidValue("RON format disabled in this build".into()))
    }
}

impl PartialEq for PrefabFieldValue {
    fn eq(&self, other: &Self) -> bool { self.comparable == other.comparable }
}

impl Eq for PrefabFieldValue {}

/// Compare the serialized value exactly, recursively rejecting non-finite floats.
pub fn canon_eq<T: Serialize + ?Sized>(left: &T, right: &T) -> Result<bool, PrefabDiffError> {
    Ok(canonical::encode(left)? == canonical::encode(right)?)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NormalizedEntityRef {
    Unassigned,
    Missing(u64),
    InternalPeer(u64),
    ExternalSceneEntity(u64),
}

impl NormalizedEntityRef {
    /// The lookup maps instance scene record IDs to their source entity IDs.
    pub fn from_binding(binding: CanvasEntityBinding, scene_to_source: &HashMap<u64, u64>) -> Self {
        match binding {
            CanvasEntityBinding::Unassigned => Self::Unassigned,
            CanvasEntityBinding::Missing(id) => Self::Missing(id),
            CanvasEntityBinding::Entity(id) => scene_to_source.get(&id).copied().map_or(Self::ExternalSceneEntity(id), Self::InternalPeer),
        }
    }
}

/// Enumerate registered keys from the authored record, including editable presence keys.
pub fn prefab_field_ids(record: &EntityRecord) -> Vec<PrefabFieldId> {
    let mut keys = fields::HEADER.iter().map(|field| PrefabFieldId(field.key.into())).collect::<Vec<_>>();
    for component in fields::components() {
        keys.push(PrefabFieldId(component.whole.key.into()));
        if (component.present)(record) {
            keys.extend(component.fields.iter().map(|field| PrefabFieldId(field.key.into())));
        }
    }
    for slot in slots::binding_slots(record, record) {
        keys.push(PrefabFieldId(format!("{}{slot}", slots::ANIMATION_BINDING)));
    }
    for id in slots::script_slots(record, record) {
        keys.push(PrefabFieldId(format!("scripts.{id}")));
        keys.extend(slots::script_fields(record, record, id).into_iter().map(PrefabFieldId));
    }
    keys.sort_unstable();
    keys
}

pub fn read_prefab_field(record: &EntityRecord, key: &PrefabFieldId) -> Result<Option<PrefabFieldValue>, PrefabDiffError> {
    let mut record = record.clone();
    normalize(&mut record);
    read_raw(&record, key.as_str())
}

pub fn write_prefab_field(record: &mut EntityRecord, key: &PrefabFieldId, value: Option<&PrefabFieldValue>) -> Result<(), PrefabDiffError> {
    let edited = staged_field(record, key, value, true)?;
    validate_physics(record, &edited)?;
    *record = edited;
    Ok(())
}

pub(crate) fn asset_paths_changed(before: &EntityRecord, after: &EntityRecord) -> bool {
    canvas_assets::paths_changed(before, after)
        || before.sprite_skin_2d.as_ref().zip(after.sprite_skin_2d.as_ref()).is_some_and(|(a, b)| a.rig_path != b.rig_path)
        || before.shared_sprite_skeleton_2d.as_ref().zip(after.shared_sprite_skeleton_2d.as_ref()).is_some_and(|(a, b)| a.library_path != b.library_path)
}

pub(crate) fn validate_physics(before: &EntityRecord, after: &EntityRecord) -> Result<(), PrefabDiffError> {
    crate::transaction::validate_prefab_physics(before, after).map_err(|error| PrefabDiffError::InvalidValue(error.to_string()))
}

pub(crate) fn validate_authored_changes(before: &EntityRecord, after: &EntityRecord) -> Result<(), PrefabDiffError> {
    authoring_2d::validate(before, after)?;
    sprite_bindings::validate_ik(before.sprite_ik_2d.as_ref(), after.sprite_ik_2d.as_ref())?;
    crate::rig_3d::validate_rig_value(before.rig_3d.as_ref(), after.rig_3d.as_ref(), after.skinned_mesh_3d.is_some())
        .map_err(|error| PrefabDiffError::InvalidValue(error.to_string()))?;
    if let Some(line) = &after.line_renderer_2d && before.line_renderer_2d.as_ref() != Some(line) {
        line.validate().map_err(PrefabDiffError::InvalidValue)?;
    }
    if let Some(particle) = &after.particle_system_2d && before.particle_system_2d.as_ref().is_none_or(|old| old.collision != particle.collision) {
        particle.validate().map_err(|error| PrefabDiffError::InvalidValue(error.to_string()))?;
    }
    Ok(())
}

pub(crate) fn staged_field(record: &EntityRecord, key: &PrefabFieldId, value: Option<&PrefabFieldValue>, authored: bool) -> Result<EntityRecord, PrefabDiffError> {
    let mut edited = record.clone();
    write_raw(&mut edited, key.as_str(), value)?;
    if key.component_key() == Some("animator_controller") { validate_animator(&edited)?; }
    if key.component_key() == Some("timeline_player") { validate_timeline(&edited)?; }
    if authored {
        validate_authored_changes(record, &edited)?;
        nav_agent::validate(record.nav_agent_3d, edited.nav_agent_3d)?;
        if matches!(key.as_str(), aspect_ratio::COMPONENT_KEY | aspect_ratio::RATIO_KEY)
            && edited.aspect_ratio_fitter.is_some_and(|fitter| fitter.validated_ratio().is_none()) {
            return Err(PrefabDiffError::InvalidValue(key.as_str().into()));
        }
        validate_authored_field(&mut edited, key)?;
        image_alpha::validate_edit(&mut edited, key.as_str())?;
    }
    normalize_component(&mut edited, key.component_key());
    if key.component_key() == Some("tilemap") && let Some(tilemap) = &edited.tilemap {
        tilemap.validate().map_err(PrefabDiffError::InvalidValue)?;
    }
    Ok(edited)
}

fn read_raw(record: &EntityRecord, key: &str) -> Result<Option<PrefabFieldValue>, PrefabDiffError> {
    if let Some(field) = fields::field(key) { return (field.read)(record); }
    if let Some(slot) = animation_slot(key) { return slots::read_binding(record, slot); }
    let (id, field) = slots::script_path(key).ok_or_else(|| PrefabDiffError::UnknownField(key.into()))?;
    slots::read_script(record, id, field)
}

pub(crate) fn write_raw(record: &mut EntityRecord, key: &str, value: Option<&PrefabFieldValue>) -> Result<(), PrefabDiffError> {
    if key == "collider_3d" && value.is_none() {
        record.collider_material_3d = None;
        record.physics_combine_3d = None;
    }
    if let Some(field) = fields::field(key) { return (field.write)(record, value); }
    if let Some(slot) = animation_slot(key) { return slots::write_binding(record, slot, value); }
    let (id, field) = slots::script_path(key).ok_or_else(|| PrefabDiffError::UnknownField(key.into()))?;
    slots::write_script(record, id, field, value)
}

fn normalize_component(record: &mut EntityRecord, component: Option<&str>) {
    match component {
        Some("dir_light") => record.dir_light = record.dir_light.map(crate::format::SerializedDirLight::normalized_shadows),
        Some("mesh") => mesh_textures::normalize(record),
        Some("rect_transform") => record.rect_transform = record.rect_transform.map(crate::RectTransform::normalized),
        Some("ui_image") => record.ui_image = record.ui_image.take().map(crate::UiImage::normalized),
        Some("ui_text") if record.ui_text.as_ref().is_some_and(crate::format::font::needs_normalization) => {
            record.ui_text = record.ui_text.take().map(crate::format::font::normalize_ui_text_fonts);
        }
        Some("ui_shadow") => record.ui_shadow = record.ui_shadow.map(crate::UiShadow::normalized),
        Some("ui_outline") => record.ui_outline = record.ui_outline.map(crate::UiOutline::normalized),
        Some("ui_virtual_list") => { if let Some(list) = &mut record.ui_virtual_list { list.normalize_values(); } }
        Some("ui_scrollbar") => { if let Some(bar) = &mut record.ui_scrollbar { bar.normalize_values(); } }
        Some("ui_slider") => { if let Some(slider) = &mut record.ui_slider { slider.normalize_values(); } }
        Some("ui_tooltip") => { if let Some(tooltip) = &mut record.ui_tooltip { tooltip.normalize(); } }
        Some("ui_drag_source") => { if let Some(source) = &mut record.ui_drag_source { source.normalize_values(); } }
        Some("ui_drop_zone") => { if let Some(zone) = &mut record.ui_drop_zone { zone.normalize_values(); } }
        Some("ui_dropdown") => { if let Some(dropdown) = &mut record.ui_dropdown { dropdown.normalize_values(); } }
        Some("light_2d") => { if let Some(light) = &mut record.light_2d { light.target_sorting_layers = light.target_sorting_layers.canonicalized(); } }
        Some("shadow_caster_2d") => { if let Some(caster) = &mut record.shadow_caster_2d { caster.target_sorting_layers = caster.target_sorting_layers.canonicalized(); } }
        Some("animation_player_2d") => { if let Some(player) = &mut record.animation_player_2d { player.speed = crate::animation_2d::valid_speed(player.speed); } }
        Some("buoyancy_effector_2d") => record.buoyancy_effector_2d = record.buoyancy_effector_2d.map(me_physics::BuoyancyEffector2D::normalized),
        Some("constant_force_2d") => record.constant_force_2d = record.constant_force_2d.map(me_physics::ConstantForce2D::normalized),
        Some("area_directional_force_2d") => record.area_directional_force_2d = record.area_directional_force_2d.map(me_physics::AreaDirectionalForce2D::normalized),
        Some("relative_joint_2d") => record.relative_joint_2d = record.relative_joint_2d.map(crate::SerializedRelativeJoint2D::normalized),
        _ => {}
    }
}

pub(crate) fn normalize(record: &mut EntityRecord) {
    for component in ["dir_light", "mesh", "rect_transform", "ui_image", "ui_text", "ui_shadow", "ui_outline", "ui_virtual_list", "ui_scrollbar", "ui_slider", "ui_dropdown", "ui_safe_area", "ui_tooltip", "ui_drag_source", "ui_drop_zone", "light_2d", "shadow_caster_2d", "animation_player_2d", "area_directional_force_2d", "constant_force_2d", "relative_joint_2d", "buoyancy_effector_2d"] {
        normalize_component(record, Some(component));
    }
}

pub(crate) fn validate_authored_field(record: &mut EntityRecord, key: &PrefabFieldId) -> Result<(), PrefabDiffError> {
    if key.component_key() == Some("navmesh_obstacle_3d") && record.navmesh_obstacle_3d.is_some_and(|obstacle| !obstacle.is_valid()) {
        return Err(PrefabDiffError::InvalidValue(key.as_str().into()));
    }
    if matches!(key.as_str(), "ui_text" | "ui_text.inline_sprite_bindings") && let Some(text) = &record.ui_text {
        text.validate_inline_sprite_bindings().map_err(|error| PrefabDiffError::InvalidValue(error.to_string()))?;
    }
    if let Some(raw) = &record.ui_raw_image {
        let field = key.as_str();
        let whole = field == "ui_raw_image";
        if whole && record.ui_image.is_some() || (whole || field == "ui_raw_image.uv_rect") && !crate::UiRawImage::valid_uv(raw.uv_rect)
            || (whole || field == "ui_raw_image.tint") && !crate::UiRawImage::valid_tint(raw.tint) {
            return Err(PrefabDiffError::InvalidValue(field.into()));
        }
    }
    if matches!(key.as_str(), "ui_image" | image_alpha::MULTIPLIER_KEY)
        && record.ui_image.as_ref().is_some_and(|image| !crate::UiImage::PIXELS_PER_UNIT_MULTIPLIER_RANGE.contains(&image.pixels_per_unit_multiplier)) {
        return Err(PrefabDiffError::InvalidValue(image_alpha::MULTIPLIER_KEY.into()));
    }
    if matches!(key.as_str(), "ui_text" | text_style::GRADIENT_KEY)
        && let Some(text) = &mut record.ui_text
        && let Some(gradient) = text.linear_gradient {
        text.linear_gradient = Some(gradient.normalized_for_authoring()
            .ok_or_else(|| PrefabDiffError::InvalidValue(text_style::GRADIENT_KEY.into()))?);
    }
    graphic_effects::validate_edit(record, key.as_str())
}

fn validate_animator(record: &EntityRecord) -> Result<(), PrefabDiffError> {
    if let Some(controller) = &record.animator_controller {
        controller.validate_motion_3d().map_err(PrefabDiffError::InvalidValue)?;
    }
    Ok(())
}

fn validate_timeline(record: &EntityRecord) -> Result<(), PrefabDiffError> {
    if let Some(timeline) = &record.timeline_player {
        timeline.validate_key_curves().map_err(PrefabDiffError::InvalidValue)?;
    }
    Ok(())
}

/// Validate the incoming author values before any normalization clamps them.
pub fn validate_prefab_fields(record: &EntityRecord) -> Result<(), PrefabDiffError> {
    validate_animator(record)?;
    validate_timeline(record)?;
    for field in fields::HEADER { (field.read)(record)?; }
    for component in fields::components() { (component.whole.read)(record)?; }
    canonical::encode(&record.scripts)?;
    slots::validate_slots(record)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrefabDifferenceKind { Field, AddedComponent, RemovedComponent, Stored }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrefabFieldDifference {
    pub field: PrefabFieldId,
    pub kind: PrefabDifferenceKind,
    pub is_root_placement: bool,
}

fn field_diff(key: &str, kind: PrefabDifferenceKind, root: bool) -> PrefabFieldDifference {
    let field = PrefabFieldId(key.into());
    let is_root_placement = field.is_root_placement(root);
    PrefabFieldDifference { field, kind, is_root_placement }
}

fn present_diff(left: bool, right: bool) -> Option<PrefabDifferenceKind> {
    match (left, right) {
        (false, true) => Some(PrefabDifferenceKind::AddedComponent),
        (true, false) => Some(PrefabDifferenceKind::RemovedComponent),
        _ => None,
    }
}

fn compare_fields(before: &EntityRecord, after: &EntityRecord, root: bool) -> Result<Vec<PrefabFieldDifference>, PrefabDiffError> {
    let mut result = Vec::new();
    let mut compare = |key: &str, before: Option<PrefabFieldValue>, after: Option<PrefabFieldValue>| {
        if before != after { result.push(field_diff(key, PrefabDifferenceKind::Field, root)); }
    };
    for field in fields::HEADER { compare(field.key, (field.read)(before)?, (field.read)(after)?); }
    for component in fields::components() {
        let (left, right) = ((component.present)(before), (component.present)(after));
        if let Some(kind) = present_diff(left, right) {
            result.push(field_diff(component.whole.key, kind, root));
        } else if left {
            for field in component.fields.iter().filter(|field| PrefabImageFillField::from_key(field.key).is_none()) {
                if (field.read)(before)? != (field.read)(after)? { result.push(field_diff(field.key, PrefabDifferenceKind::Field, root)); }
            }
            if let ("ui_image", Some(before), Some(after)) = (component.whole.key, &before.ui_image, &after.ui_image) {
                result.extend(prefab_image_fill_overrides(before.fill, after.fill).map(|field| field_diff(field.key(), PrefabDifferenceKind::Field, root)));
            }
            if component.whole.key == "animation_player_2d" {
                for slot in slots::binding_slots(before, after) {
                    if slots::read_binding(before, slot)? != slots::read_binding(after, slot)? {
                        result.push(field_diff(&format!("{}{slot}", slots::ANIMATION_BINDING), PrefabDifferenceKind::Field, root));
                    }
                }
            }
        }
    }
    for id in slots::script_slots(before, after) {
        let left = before.scripts.iter().find(|slot| slot.slot_id == id);
        let right = after.scripts.iter().find(|slot| slot.slot_id == id);
        if let Some(kind) = present_diff(left.is_some(), right.is_some()) {
            result.push(field_diff(&format!("scripts.{id}"), kind, root));
        } else if let (Some(left), Some(right)) = (left, right) {
            if left.execution_priority != right.execution_priority {
                result.push(field_diff(&format!("scripts.{id}"), PrefabDifferenceKind::Field, root));
            }
            for key in slots::script_fields(before, after, id) {
                if read_raw(before, &key)? != read_raw(after, &key)? { result.push(field_diff(&key, PrefabDifferenceKind::Field, root)); }
            }
        }
    }
    me_base::sort::sort_unstable_by(&mut result, |a, b| a.field.cmp(&b.field));
    Ok(result)
}

fn is_root(record: &EntityRecord) -> bool {
    record.prefab_link.as_ref().is_some_and(|link| record.stable_id == link.instance_root_id)
}

fn project_source(record: &EntityRecord, source_to_instance: &HashMap<u64, u64>) -> EntityRecord {
    let mut result = record.clone();
    remap_prefab_record_references(&mut result, source_to_instance);
    normalize(&mut result);
    result
}

/// Query source/instance differences or the stored keys of an unresolved instance.
pub fn diff_prefab_instance(instance: &EntityRecord, source: Option<&EntityRecord>, source_to_instance: &HashMap<u64, u64>) -> Result<Vec<PrefabFieldDifference>, PrefabDiffError> {
    let root = is_root(instance);
    let Some(source) = source else {
        return Ok(instance.prefab_link.iter().flat_map(|link| &link.overridden_fields).filter_map(|key| {
            let field = key.parse::<PrefabFieldId>().ok()?;
            Some(field_diff(field.as_str(), PrefabDifferenceKind::Stored, root))
        }).collect());
    };
    let source = project_source(source, source_to_instance);
    let mut instance = instance.clone();
    normalize(&mut instance);
    compare_fields(&source, &instance, root)
}

/// Result of comparing the before/after records of one authored edit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrefabEditResult {
    pub has_effective_change: bool,
    pub overridden_fields: BTreeSet<String>,
}

/// Compute the override set to commit together with authored values.
pub fn track_prefab_edits(before: &EntityRecord, after: &EntityRecord, source: Option<&EntityRecord>, source_to_instance: &HashMap<u64, u64>) -> Result<PrefabEditResult, PrefabDiffError> {
    validate_prefab_fields(after)?;
    let root = is_root(before);
    let mut keys = before.prefab_link.as_ref().map_or_else(BTreeSet::new, |link| link.overridden_fields.clone());
    let (mut before, mut after) = (before.clone(), after.clone());
    normalize(&mut before);
    normalize(&mut after);
    let changed = compare_fields(&before, &after, root)?;
    let remaining = diff_prefab_instance(&after, source, source_to_instance)?
        .into_iter().map(|difference| difference.field).collect::<BTreeSet<_>>();
    if before.prefab_link.is_some() {
        // A legacy edit must also claim any pre-existing, untracked local values.
        // Re-adding a removed component can replace its presence override with
        // field overrides, even though the ordinary before/after diff has no leaves.
        let mut claimed = BTreeSet::new();
        for difference in &changed {
            let key = difference.field.as_str();
            if let Some(component) = difference.field.component_key()
                && fields::components().any(|entry| entry.optional && entry.whole.key == component) {
                if claimed.contains(component) { continue; }
                let legacy_audio = !before.prefab_audio_tracked && matches!(component, "audio_source" | "audio_listener");
                if legacy_audio || key == component || keys.contains(component) {
                    claimed.insert(component);
                    keys.remove(component);
                    clear_component_fields(&mut keys, component);
                    if source.is_some() {
                        keys.extend(remaining.iter().filter(|key| key.component_key() == Some(component) && !key.is_root_placement(root)).map(|key| key.as_str().to_owned()));
                    } else {
                        // Without a template we cannot identify the inherited fields.
                        keys.insert(component.to_owned());
                    }
                    continue;
                }
            }
            if difference.is_root_placement { continue; }
            if matches!(difference.kind, PrefabDifferenceKind::AddedComponent | PrefabDifferenceKind::RemovedComponent) {
                clear_component_fields(&mut keys, key);
            }
            if source.is_none() || remaining.contains(&difference.field) {
                if keys.insert(key.into()) && matches!(difference.kind, PrefabDifferenceKind::Field)
                    && matches!(slots::script_path(key), Some((_, slots::ScriptField::Slot)))
                {
                    keys.insert(slots::inherited_slot_marker(key));
                }
            } else {
                keys.remove(key);
                if matches!(slots::script_path(key), Some((_, slots::ScriptField::Slot))) {
                    keys.remove(&slots::inherited_slot_marker(key));
                }
            }
        }
    }
    Ok(PrefabEditResult { has_effective_change: !changed.is_empty(), overridden_fields: keys })
}

fn clear_component_fields(keys: &mut BTreeSet<String>, component: &str) {
    keys.retain(|key| !key.strip_prefix(component).is_some_and(|suffix| suffix.starts_with('.')));
}

pub(crate) fn revert_prefab_records(scene: &mut crate::SceneAsset, registry: &mut crate::PrefabSourceRegistry, root: u64, reset_origin: bool) -> Result<(), PrefabDiffError> {
    for record in &mut scene.entities {
        if let Some(link) = &mut record.prefab_link && link.instance_root_id == root {
            // Explicit Revert Instance discards local values and opts legacy
            // members into inheritance, including audio that had no keys.
            record.prefab_audio_tracked = true;
            link.overridden_fields.clear();
            if record.stable_id == root {
                if reset_origin {
                    record.translation = [0.0; 3];
                    if let Some(rect) = &mut record.rect_transform { rect.anchored_position = [0.0; 2]; }
                } else {
                    link.overridden_fields.insert("name".into());
                }
            }
        }
    }
    reconcile::reconcile_root(scene, registry, root)?;
    if let Some(link) = scene.entities.iter_mut().find(|record| record.stable_id == root).and_then(|record| record.prefab_link.as_mut()) {
        link.overridden_fields.remove("name");
    }
    Ok(())
}

/// Copy a single field or component from the source into this instance's ID space.
pub fn copy_prefab_field(instance: &mut EntityRecord, source: &EntityRecord, source_to_instance: &HashMap<u64, u64>, field: &PrefabFieldId) -> Result<(), PrefabDiffError> {
    let source = project_source(source, source_to_instance);
    if let Some(fill) = PrefabImageFillField::from_key(field.as_str()) {
        if source.ui_image.is_none() || instance.ui_image.is_none() { return Err(PrefabDiffError::ComponentMissing); }
        if let Some(CanvasComponentEdit::Image(value)) = revert_prefab_image(source.ui_image.as_ref(), instance.ui_image.as_ref(), PrefabImageRevert::Field(fill)) {
            instance.ui_image = value;
        }
        return Ok(());
    }
    let value = read_raw(&source, field.as_str())?;
    let root = is_root(instance);
    let translation = instance.translation;
    let anchor = instance.rect_transform.map(|rect| rect.anchored_position);
    *instance = staged_field(instance, field, value.as_ref(), false)?;
    if field.as_str() == "ui_text" { instance.ui_text_overflow = crate::UiTextOverflow::canonical(source.ui_text_overflow); }
    if root && field.as_str() == "transform" { instance.translation = translation; }
    if root && field.as_str() == "rect_transform" && let Some(rect) = &mut instance.rect_transform {
        rect.anchored_position = anchor.unwrap_or([0.0; 2]);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod sprite_shape_tests;
