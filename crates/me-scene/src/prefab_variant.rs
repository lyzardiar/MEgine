//! Authoring-only sparse Prefab documents. Scene and runtime archives use materialized records.

use crate::{EntityRecord, PrefabAsset, PrefabSourceRef, format::SCENE_SCHEMA_VERSION, prefab_diff::{self, PrefabDiffError, PrefabFieldId, PrefabFieldValue}, prefab_instance::{map_references, upgrade_prefab}};
#[cfg(feature = "ron-format")]
use ron::value::RawValue;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub const PREFAB_VARIANT_SCHEMA_VERSION: u32 = SCENE_SCHEMA_VERSION;
const DIRECTIONAL_SHADOW_SCHEMA_VERSION: u32 = 96;
#[cfg(feature = "ron-format")]
const NAV_OBSTACLE_SCHEMA_VERSION: u32 = 100;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrefabVariantDocument {
    pub schema_version: u32,
    pub name: String,
    pub base: PrefabSourceRef,
    pub patches: Vec<PrefabVariantPatch>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrefabVariantPatch {
    pub source_entity_id: u64,
    pub fields: Vec<PrefabVariantField>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrefabVariantField {
    pub key: String,
    pub op: PrefabVariantOp,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PrefabVariantOp {
    #[cfg(feature = "ron-format")]
    Set(Box<RawValue>),
    #[cfg(not(feature = "ron-format"))]
    Set(String),
    Remove,
}

impl PrefabVariantOp {
    /// The value must already be projected to template-local member IDs.
    #[cfg(feature = "ron-format")]
    pub fn set(value: &PrefabFieldValue) -> Result<Self, PrefabVariantError> {
        Ok(Self::Set(RawValue::from_ron(value.as_ron())?.to_owned()))
    }

    #[cfg(not(feature = "ron-format"))]
    pub fn set(_value: &PrefabFieldValue) -> Result<Self, PrefabVariantError> {
        Err(PrefabVariantError::Invalid("RON format disabled in this build".into()))
    }
}

pub type PrefabVariantKeys = BTreeMap<u64, BTreeSet<PrefabFieldId>>;

#[derive(Clone, Debug)]
pub struct MaterializedPrefabVariant {
    pub template: PrefabAsset,
    pub effective_keys: PrefabVariantKeys,
    pub dormant_keys: PrefabVariantKeys,
    pub orphan_keys: PrefabVariantKeys,
}

#[derive(Debug, thiserror::Error)]
pub enum PrefabVariantError {
    #[error("unsupported Prefab variant schema version {0}")]
    UnsupportedVersion(u32),
    #[error("{0}")]
    Invalid(String),
    #[cfg(feature = "ron-format")]
    #[error(transparent)]
    Parse(#[from] ron::error::SpannedError),
    #[cfg(feature = "ron-format")]
    #[error(transparent)]
    Serialize(#[from] ron::Error),
}

impl PrefabVariantDocument {
    #[cfg(feature = "ron-format")]
    pub fn from_ron(text: &str) -> Result<Self, PrefabVariantError> {
        let text = text.trim_start_matches('\u{feff}');
        let mut document: Self = ron::from_str(text).or_else(|error| {
            #[derive(Deserialize)]
            struct Version { schema_version: u32 }
            if let Ok(version) = ron::from_str::<Version>(text) && version.schema_version > PREFAB_VARIANT_SCHEMA_VERSION {
                return Err(PrefabVariantError::UnsupportedVersion(version.schema_version));
            }
            Err(PrefabVariantError::Parse(error))
        })?;
        document.sort_and_validate()?;
        Ok(document)
    }

    #[cfg(not(feature = "ron-format"))]
    pub fn from_ron(_text: &str) -> Result<Self, PrefabVariantError> {
        Err(PrefabVariantError::Invalid("RON format disabled in this build".into()))
    }

    pub fn to_ron(&self) -> Result<String, PrefabVariantError> {
        self.clone().to_ron_for_save()
    }

    #[cfg(feature = "ron-format")]
    pub(crate) fn to_ron_for_save(&mut self) -> Result<String, PrefabVariantError> {
        self.sort_and_validate()?;
        if self.schema_version < DIRECTIONAL_SHADOW_SCHEMA_VERSION
            && self.patches.iter().flat_map(|patch| &patch.fields).any(has_directional_shadow_override) {
            self.schema_version = DIRECTIONAL_SHADOW_SCHEMA_VERSION;
        }
        if self.schema_version < NAV_OBSTACLE_SCHEMA_VERSION
            && self.patches.iter().flat_map(|patch| &patch.fields).any(|field| field.key == "navmesh_obstacle_3d" || field.key.starts_with("navmesh_obstacle_3d.")) {
            self.schema_version = NAV_OBSTACLE_SCHEMA_VERSION;
        }
        if self.schema_version < 102 && self.patches.iter().flat_map(|patch| &patch.fields).any(|field| {
            matches!(field.key.as_str(), "navmesh_obstacle_3d" | "navmesh_obstacle_3d.carve" | "navmesh_obstacle_3d.shape" |
                "particle_system_3d" | "particle_system_3d.simulation_backend" | "ragdoll_3d" | "decal_projector")
                || field.key.starts_with("ragdoll_3d.") || field.key.starts_with("decal_projector.")
        }) {
            self.schema_version = 102;
        }
        if self.schema_version < 103 && self.patches.iter().flat_map(|patch| &patch.fields).any(|field| {
            matches!(field.key.split('.').next(), Some("physics_combine_3d" | "render_target_layers_3d" | "ui_safe_area" | "ui_tooltip"))
        }) {
            self.schema_version = 103;
        }
        if self.schema_version < 104 && self.patches.iter().flat_map(|patch| &patch.fields).any(has_v104_animation_override) {
            self.schema_version = 104;
        }
        if self.schema_version < 105 && self.patches.iter().flat_map(|patch| &patch.fields).any(|field| {
            matches!(field.key.split('.').next(), Some("post_process_volume_3d"))
                || matches!(field.key.as_str(), "nav_agent_3d.agent_type_id" | "navmesh_surface_3d.agent_type_id" | "lod_group.fade_mode")
        }) {
            self.schema_version = 105;
        }
        if self.schema_version < 106 && self.patches.iter().flat_map(|patch| &patch.fields).any(|field| {
            matches!(
                field.key.split('.').next(),
                Some("distance_joint_2d" | "spring_joint_2d" | "prismatic_joint_2d" | "distance_joint_3d" | "spring_joint_3d" | "prismatic_joint_3d")
            )
        }) {
            self.schema_version = 106;
        }
        if self.schema_version < 107 && self.patches.iter().flat_map(|patch| &patch.fields).any(|field| {
            matches!(field.key.split('.').next(), Some("configurable_joint_3d"))
                || matches!(field.key.as_str(), "rig_3d.constraints" | "rig_3d.foot_ik" | "animator_controller.sub_state_machine_3d")
                || has_v107_override(field)
        }) {
            self.schema_version = 107;
        }
        Ok(ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())?)
    }

    #[cfg(not(feature = "ron-format"))]
    pub(crate) fn to_ron_for_save(&mut self) -> Result<String, PrefabVariantError> {
        Err(PrefabVariantError::Invalid("RON format disabled in this build".into()))
    }

    /// Replace one authored operation, or remove the key so it inherits the base again.
    pub fn set_patch(&mut self, source_entity_id: u64, key: &PrefabFieldId, op: Option<PrefabVariantOp>) -> Result<(), PrefabVariantError> {
        let mut next = self.clone();
        if let Some(patch) = next.patches.iter_mut().find(|patch| patch.source_entity_id == source_entity_id) {
            patch.fields.retain(|field| field.key != key.as_str());
            if let Some(op) = op { patch.fields.push(PrefabVariantField { key: key.as_str().into(), op }); }
        } else if let Some(op) = op {
            next.patches.push(PrefabVariantPatch { source_entity_id, fields: vec![PrefabVariantField { key: key.as_str().into(), op }] });
        }
        next.patches.retain(|patch| patch.source_entity_id != source_entity_id || !patch.fields.is_empty());
        next.sort_and_validate()?;
        *self = next;
        Ok(())
    }

    /// Apply one layer to the effective immediate parent in its stable member space.
    /// Presence precedes fields. Explicit equal-value patches remain authored.
    pub fn materialize(&self, base: &PrefabAsset) -> Result<MaterializedPrefabVariant, PrefabVariantError> {
        let mut document = self.clone();
        document.sort_and_validate()?;
        let mut template = upgrade_prefab(base.clone()).map_err(|error| invalid(error.to_string()))?;
        template.name.clone_from(&self.name);
        let root = template.entities[0].stable_id;
        let positions: BTreeMap<_, _> = template.entities.iter().enumerate().map(|(index, record)| (record.stable_id, index)).collect();
        let ids = positions.keys().copied().collect::<HashSet<_>>();
        let mut effective_keys = PrefabVariantKeys::new();
        let mut dormant_keys = PrefabVariantKeys::new();
        let mut orphan_keys = PrefabVariantKeys::new();
        for patch in document.patches {
            let id = patch.source_entity_id;
            let position = positions.get(&id).copied();
            let mut record = template.entities[position.unwrap_or(0)].clone();
            let placement_root = id == root || record.prefab_link.as_ref().is_some_and(|link| link.instance_root_id == id);
            for field in &patch.fields {
                let key = parse_key(field)?;
                if key.is_root_placement(placement_root) || (placement_root && field.key == "rect_transform" && matches!(field.op, PrefabVariantOp::Remove)) {
                    return Err(field_error(id, &field.key, "protected root placement"));
                }
                let value = match &field.op {
                    PrefabVariantOp::Set(raw) => Some(PrefabFieldValue::from_variant_ron(raw)),
                    PrefabVariantOp::Remove => None,
                };
                let applied = apply_field(&mut record, &key, value.as_ref(), position.map(|_| &ids)).map_err(|error| field_error(id, &field.key, error))?;
                let keys = match (position, applied) {
                    (None, _) => &mut orphan_keys,
                    (_, false) => &mut dormant_keys,
                    (_, true) => &mut effective_keys,
                };
                keys.entry(id).or_default().insert(key);
            }
            if let Some(position) = position {
                prefab_diff::validate_physics(&template.entities[position], &record).map_err(|error| field_error(id, "physics", error))?;
                prefab_diff::validate_authored_changes(&template.entities[position], &record).map_err(|error| field_error(id, "component", error))?;
                prefab_diff::normalize(&mut record);
                if placement_root && let Some(rect) = &mut record.rect_transform {
                    rect.anchored_position = template.entities[position].rect_transform.map_or([0.0; 2], |rect| rect.anchored_position);
                }
                template.entities[position] = record;
            }
        }
        let template = upgrade_prefab(template).map_err(|error| invalid(error.to_string()))?;
        Ok(MaterializedPrefabVariant { template, effective_keys, dormant_keys, orphan_keys })
    }

    fn sort_and_validate(&mut self) -> Result<(), PrefabVariantError> {
        if self.schema_version > PREFAB_VARIANT_SCHEMA_VERSION { return Err(PrefabVariantError::UnsupportedVersion(self.schema_version)); }
        if self.schema_version < 2 { return Err(invalid(format!("invalid Prefab variant schema version {}", self.schema_version))); }
        me_base::sort::sort_unstable_by_key(&mut self.patches, |patch| patch.source_entity_id);
        if self.patches.windows(2).any(|pair| pair[0].source_entity_id == pair[1].source_entity_id) {
            return Err(invalid("duplicate Prefab variant member patch"));
        }
        for patch in &mut self.patches {
            let id = patch.source_entity_id;
            let mut removals = BTreeSet::new();
            let mut keys = BTreeMap::new();
            for field in &patch.fields {
                let key = parse_key(field).map_err(|error| field_error(id, &field.key, error))?;
                if key.is_variant_presence() && matches!(field.op, PrefabVariantOp::Remove) { removals.insert(field.key.as_str()); }
                if keys.insert(field.key.as_str(), key).is_some() { return Err(field_error(id, &field.key, "duplicate key")); }
            }
            for key in keys.values() {
                if key.component_key().is_some_and(|host| host != key.as_str() && removals.contains(host)) {
                    return Err(field_error(id, key.as_str(), "component removal conflicts with its field patch"));
                }
            }
            me_base::sort::sort_unstable_by(&mut patch.fields, |left, right| left.key.cmp(&right.key));
        }
        Ok(())
    }
}

#[cfg(feature = "ron-format")]
fn has_v104_animation_override(field: &PrefabVariantField) -> bool {
    let PrefabVariantOp::Set(raw) = &field.op else { return false; };
    let has_tree = |states: &[me_anim::AnimatorStateNode]| states.iter().any(|state| state.blend_tree_2d_cartesian.is_some());
    match field.key.as_str() {
        "timeline_player.key_curves" => true,
        "timeline_player" => ron::from_str::<crate::format::SerializedTimelinePlayer>(raw.get_ron()).is_ok_and(|player| !player.key_curves.is_empty()),
        "animator_controller.states" => ron::from_str::<Vec<me_anim::AnimatorStateNode>>(raw.get_ron()).is_ok_and(|states| has_tree(&states)),
        "animator_controller" => ron::from_str::<crate::format::SerializedAnimatorController>(raw.get_ron()).is_ok_and(|graph| has_tree(&graph.states)),
        _ => false,
    }
}

#[cfg(feature = "ron-format")]
fn has_v107_override(field: &PrefabVariantField) -> bool {
    let PrefabVariantOp::Set(raw) = &field.op else { return false; };
    match field.key.as_str() {
        "rig_3d" => ron::from_str::<crate::SerializedRig3D>(raw.get_ron())
            .is_ok_and(|rig| !rig.constraints.is_empty() || rig.foot_ik.is_some()),
        "animator_controller" => ron::from_str::<crate::format::SerializedAnimatorController>(raw.get_ron())
            .is_ok_and(|graph| graph.sub_state_machine_3d.is_some() || graph.layers_3d.iter().any(|l| l.sub_state_machine_3d.is_some())),
        "animator_controller.layers_3d" => ron::from_str::<Vec<me_anim::AnimatorLayer3D>>(raw.get_ron())
            .is_ok_and(|layers| layers.iter().any(|l| l.sub_state_machine_3d.is_some())),
        _ => false,
    }
}

#[cfg(feature = "ron-format")]
fn has_directional_shadow_override(field: &PrefabVariantField) -> bool {
    let PrefabVariantOp::Set(raw) = &field.op else { return false; };
    field.key.starts_with("dir_light.shadow_") || field.key == "dir_light"
        && ron::from_str::<me_render::DirectionalLight>(raw.get_ron()).is_ok_and(|light| {
            light.shadow_strength.is_some() || light.shadow_distance.is_some() || light.shadow_bias.is_some() || light.shadow_normal_bias.is_some()
        })
}

fn parse_key(field: &PrefabVariantField) -> Result<PrefabFieldId, PrefabVariantError> {
    let key = field.key.parse::<PrefabFieldId>().map_err(|error| invalid(error.to_string()))?;
    if matches!(key.as_str(), "parent_id" | "sibling_index" | "transform") {
        return Err(invalid("protected Prefab topology or transform"));
    }
    if matches!(field.op, PrefabVariantOp::Remove) && !key.supports_variant_remove() { return Err(invalid("key requires a value")); }
    Ok(key)
}

fn apply_field(record: &mut EntityRecord, key: &PrefabFieldId, value: Option<&PrefabFieldValue>, ids: Option<&HashSet<u64>>) -> Result<bool, PrefabDiffError> {
    let previous_agent = record.nav_agent_3d;
    match prefab_diff::write_raw(record, key.as_str(), value) {
        Err(PrefabDiffError::ComponentMissing) => {
            if key.component_key() == Some("nav_agent_3d") {
                let mut probe = Some(crate::NavAgent3D::default());
                prefab_diff::nav_agent::edit(&mut probe, key.as_str(), value)?;
                prefab_diff::nav_agent::validate(None, probe)?;
            }
            if let (Some(value), Some(ids)) = (value, ids) { validate_dormant_reference(key, value, ids)?; }
            return Ok(false);
        }
        result => result?,
    }
    prefab_diff::nav_agent::validate(previous_agent, record.nav_agent_3d)?;
    prefab_diff::validate_authored_field(record, key)?;
    if let Some(ids) = ids {
        let mut outside = None;
        map_references(record, |reference, id, missing| {
            let selected = reference == key.as_str() || key.is_variant_presence() && reference.strip_prefix(key.as_str()).is_some_and(|suffix| suffix.starts_with('.'));
            let allowed = if missing {
                matches!(reference, crate::format::lod_group::LEVELS | crate::format::composite_2d::GROUP_FIELD | crate::format::relative_joint_2d::BINDING_FIELD)
            } else { ids.contains(&id) };
            if selected && !allowed { outside = Some(id); }
            Some((id, missing))
        });
        if let Some(id) = outside { return Err(outside_reference(id)); }
    }
    Ok(true)
}

fn invalid(reason: impl Into<String>) -> PrefabVariantError { PrefabVariantError::Invalid(reason.into()) }
fn field_error(id: u64, key: &str, reason: impl std::fmt::Display) -> PrefabVariantError { invalid(format!("member {id}, {key}: {reason}")) }

fn outside_reference(id: u64) -> PrefabDiffError { PrefabDiffError::InvalidValue(format!("reference to {id} is outside the base Prefab")) }

fn validate_dormant_reference(key: &PrefabFieldId, value: &PrefabFieldValue, ids: &HashSet<u64>) -> Result<(), PrefabDiffError> {
    use crate::{AnimationTarget2D, CanvasEntityBinding};
    use me_render::SceneEntityBinding;
    use me_script::model::{ScriptEntityRef, ScriptFieldValue};
    let drag_target = |binding| match binding {
        CanvasEntityBinding::Entity(id) => Some((id, false)),
        CanvasEntityBinding::Missing(id) => Some((id, true)),
        CanvasEntityBinding::Unassigned => None,
    };
    let target = match key.as_str() {
        "ui_drag_source.on_drag_event" => value.decode::<crate::SerializedDragSourceBinding>()?.target().copied().and_then(drag_target),
        "ui_drop_zone.on_drop_event" => value.decode::<crate::SerializedDropZoneBinding>()?.target().copied().and_then(drag_target),
        "ui_drag_source.preview_entity" | "ui_drop_zone.target_graphic" => drag_target(value.decode()?),
        "ui_canvas.camera_binding" | "ui_canvas.first_selected" | "ui_navigation.select_on_up" | "ui_navigation.select_on_down"
        | "ui_navigation.select_on_left" | "ui_navigation.select_on_right" | "ui_scroll_rect.viewport" | "ui_scroll_rect.content"
        | "ui_scrollbar.handle_rect" | "ui_scrollbar.scroll_rect" | "ui_virtual_list.scroll_rect" | "ui_virtual_list.row_template"
        | "ui_input_field.text_entity" | "ui_input_field.placeholder_entity" | "ui_slider.fill_rect" | "ui_slider.handle_rect"
        | "ui_slider.target_graphic" | "ui_toggle.group" | "ui_toggle.graphic" | "ui_toggle.target_graphic"
        | "ui_dropdown.caption_text" | "ui_dropdown.caption_image" | "ui_dropdown.target_graphic" => match value.decode()? {
            CanvasEntityBinding::Entity(id) => Some((id, false)), CanvasEntityBinding::Missing(id) => Some((id, true)), _ => None,
        },
        "camera_follow_2d.target" => match value.decode()? {
            SceneEntityBinding::Entity(id) => Some((id, false)), SceneEntityBinding::Missing(id) => Some((id, true)), _ => None,
        },
        crate::format::relative_joint_2d::BINDING_FIELD => match value.decode()? {
            crate::SerializedRelativeBodyBinding2D::Entity(id) => Some((id, false)), _ => None,
        },
        key if crate::particle_references::is_slot(key) => value.decode::<Option<me_vfx::ParticleSubEmitterSlot2D>>()?.map(|slot| {
            (slot.target.record_id(), matches!(slot.target, me_vfx::ParticleSubEmitterTarget2D::Missing(_)))
        }),
        crate::format::composite_2d::GROUP_FIELD | "fixed_joint_2d.connected_body" | "hinge_joint_2d.connected_body"
        | "distance_joint_2d.connected_body" | "spring_joint_2d.connected_body" | "prismatic_joint_2d.connected_body"
        | "fixed_joint_3d.connected_body" | "hinge_joint_3d.connected_body"
        | "distance_joint_3d.connected_body" | "spring_joint_3d.connected_body" | "prismatic_joint_3d.connected_body"
        | "configurable_joint_3d.connected_body" => match value.decode()? {
            me_physics::SerializedBodyBinding::Entity(id) => Some((id, false)), _ => None,
        },
        crate::format::lod_group::LEVELS => {
            let levels: Vec<crate::SerializedLodLevel> = value.decode()?;
            levels.into_iter().flat_map(|level| level.members).find_map(|member| match member {
                crate::SerializedLodMemberRef::Entity(id) if !ids.contains(&id) => Some((id, false)),
                _ => None,
            })
        }
        "virtual_camera_rig_2d.cameras" => {
            let cameras: [SceneEntityBinding; 2] = value.decode()?;
            cameras.into_iter().find_map(|binding| match binding {
                SceneEntityBinding::Entity(id) if !ids.contains(&id) => Some((id, false)),
                SceneEntityBinding::Missing(id) => Some((id, true)),
                _ => None,
            })
        }
        "camera_stack_2d.overlays" => {
            let overlays: Vec<crate::SerializedCameraStackOverlay2D> = value.decode()?;
            overlays.into_iter().find_map(|row| match row.camera {
                SceneEntityBinding::Entity(id) if !ids.contains(&id) => Some((id, false)),
                SceneEntityBinding::Missing(id) => Some((id, true)),
                _ => None,
            })
        }
        key if key.starts_with("animation_player_2d.bindings.") => match value.decode()? {
            AnimationTarget2D::Entity(id) => Some((id, false)), AnimationTarget2D::Missing(id) => Some((id, true)),
        },
        key if key.starts_with("scripts.") && !key.contains(".@") => {
            let value: ScriptFieldValue = value.decode()?;
            value.entity_refs().iter().find_map(|reference| match *reference {
                ScriptEntityRef::Entity(id) | ScriptEntityRef::Bound { stable_id: id, .. } if !ids.contains(&id) => Some((id, false)),
                ScriptEntityRef::Missing(id) => Some((id, true)),
                _ => None,
            })
        },
        _ => None,
    };
    match target.filter(|(id, missing)| *missing || !ids.contains(id)) { Some((id, _)) => Err(outside_reference(id)), None => Ok(()) }
}
