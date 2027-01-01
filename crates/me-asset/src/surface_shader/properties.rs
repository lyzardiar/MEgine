//! Blackboard properties, keywords, groups, sticky notes, diagnostics and compile stats for v4 graphs.
use super::graph::Port;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const MAX_PROPERTY_FLOATS: usize = 16;

/// Stable 64-bit FNV-1a identifier for a Blackboard property name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PropertyId(pub u64);

impl PropertyId {
    pub const fn from_name(name: &str) -> Self {
        let bytes = name.as_bytes();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            i += 1;
        }
        Self(hash)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GraphPropertyKind {
    Float(f32),
    Range { value: f32, min: f32, max: f32, power: f32 },
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Color([f32; 4]),
    HdrColor { color: [f32; 3], intensity: f32 },
    Bool(bool),
}

impl GraphPropertyKind {
    pub fn port(&self) -> Port {
        match self {
            Self::Float(_) | Self::Range { .. } => Port::Float,
            Self::Vec2(_) => Port::Vec2,
            Self::Vec3(_) => Port::Rgb,
            Self::Vec4(_) | Self::Color(_) | Self::HdrColor { .. } => Port::Vec4,
            Self::Bool(_) => Port::Bool,
        }
    }

    pub fn float_count(&self) -> usize {
        match self {
            Self::Float(_) | Self::Range { .. } | Self::Bool(_) => 1,
            Self::Vec2(_) => 2,
            Self::Vec3(_) => 3,
            Self::Vec4(_) | Self::Color(_) | Self::HdrColor { .. } => 4,
        }
    }

    pub fn default_floats(&self) -> [f32; 4] {
        match *self {
            Self::Float(v) => [v, 0.0, 0.0, 0.0],
            Self::Range { value, min, max, .. } => [value.clamp(min.min(max), min.max(max)), 0.0, 0.0, 0.0],
            Self::Vec2([x, y]) => [x, y, 0.0, 0.0],
            Self::Vec3([x, y, z]) => [x, y, z, 0.0],
            Self::Vec4(v) | Self::Color(v) => v,
            Self::HdrColor { color: [r, g, b], intensity } => {
                let s = intensity.max(0.0);
                [r * s, g * s, b * s, 1.0]
            }
            Self::Bool(b) => [if b { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
        }
    }

    pub fn is_finite(&self) -> bool {
        match *self {
            Self::Float(v) => v.is_finite(),
            Self::Range { value, min, max, power } => {
                value.is_finite() && min.is_finite() && max.is_finite() && power.is_finite() && min <= max && power > 0.0
            }
            Self::Vec2(v) => v.iter().all(|x| x.is_finite()),
            Self::Vec3(v) => v.iter().all(|x| x.is_finite()),
            Self::Vec4(v) | Self::Color(v) => v.iter().all(|x| x.is_finite()),
            Self::HdrColor { color, intensity } => color.iter().all(|x| x.is_finite()) && intensity.is_finite(),
            Self::Bool(_) => true,
        }
    }
}

fn default_exposed() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphProperty {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub display_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tooltip: String,
    #[serde(default = "default_exposed")]
    pub exposed: bool,
    pub kind: GraphPropertyKind,
}

impl GraphProperty {
    pub fn id(&self) -> PropertyId {
        PropertyId::from_name(&self.name)
    }

    pub fn ui_label(&self) -> &str {
        if self.display_name.is_empty() { &self.name } else { &self.display_name }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropertySlot {
    pub id: PropertyId,
    pub name: String,
    pub port: Port,
    pub is_bool: bool,
    /// Index into `custom_params: array<vec4<f32>, 4>` (`0..4`).
    pub vec4_index: u8,
    /// Starting component offset within that `vec4<f32>` (`0..4`).
    pub component: u8,
    /// Number of packed `f32` components (`1..=4`).
    pub width: u8,
    pub default_value: [f32; 4],
}

impl PropertySlot {
    pub fn swizzle(&self) -> &'static str {
        match (self.component, self.width) {
            (0, 1) => "x",
            (1, 1) => "y",
            (2, 1) => "z",
            (3, 1) => "w",
            (0, 2) => "xy",
            (1, 2) => "yz",
            (2, 2) => "zw",
            (0, 3) => "xyz",
            (1, 3) => "yzw",
            _ => "xyzw",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropertyLayout {
    pub slots: Vec<PropertySlot>,
    by_name: BTreeMap<String, usize>,
    by_id: BTreeMap<PropertyId, usize>,
}

impl PropertyLayout {
    /// Greedily pack properties into 4 `vec4<f32>` slots (max 16 floats):
    /// vec4 -> vec3 (+ optional float) -> vec2 (+ vec2 / floats) -> floats.
    pub fn build(props: &[GraphProperty]) -> Result<Self, String> {
        let mut seen = BTreeSet::new();
        let mut total = 0usize;
        for prop in props {
            validate_property_name(&prop.name)?;
            if !seen.insert(prop.name.as_str()) {
                return Err(format!("Duplicate Blackboard property '{}'.", prop.name));
            }
            if !prop.kind.is_finite() {
                return Err(format!("Blackboard property '{}' contains non-finite or invalid values.", prop.name));
            }
            total += prop.kind.float_count();
        }
        if total > MAX_PROPERTY_FLOATS {
            return Err(format!(
                "Blackboard properties require {total} floats, exceeding the maximum of {MAX_PROPERTY_FLOATS}."
            ));
        }

        // Sort indices by descending float width, keeping original order for ties.
        let mut order: Vec<usize> = (0..props.len()).collect();
        order.sort_by_key(|&idx| (std::cmp::Reverse(props[idx].kind.float_count()), idx));

        // Track remaining free mask inside each vec4 as a contiguous tail offset [0..=4].
        let mut used_in_vec = [0u8; 4];
        let mut slots = Vec::with_capacity(props.len());
        for idx in order {
            let prop = &props[idx];
            let width = prop.kind.float_count() as u8;
            let Some((vec_i, comp)) = (0..4usize).find_map(|vi| {
                let u = used_in_vec[vi];
                (u + width <= 4).then_some((vi as u8, u))
            }) else {
                return Err(format!(
                    "Blackboard property '{}' cannot be packed into 4x vec4<f32> without exceeding alignment.",
                    prop.name
                ));
            };
            used_in_vec[usize::from(vec_i)] += width;
            slots.push(PropertySlot {
                id: prop.id(),
                name: prop.name.clone(),
                port: prop.kind.port(),
                is_bool: matches!(prop.kind, GraphPropertyKind::Bool(_)),
                vec4_index: vec_i,
                component: comp,
                width,
                default_value: prop.kind.default_floats(),
            });
        }
        // Keep slots deterministic by property name for lookups and iteration.
        slots.sort_by(|a, b| a.name.cmp(&b.name));
        let mut by_name = BTreeMap::new();
        let mut by_id = BTreeMap::new();
        for (i, slot) in slots.iter().enumerate() {
            by_name.insert(slot.name.clone(), i);
            by_id.insert(slot.id, i);
        }
        Ok(Self { slots, by_name, by_id })
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn slot_by_name(&self, name: &str) -> Option<&PropertySlot> {
        self.by_name.get(name).map(|&i| &self.slots[i])
    }

    pub fn slot_by_id(&self, id: PropertyId) -> Option<&PropertySlot> {
        self.by_id.get(&id).map(|&i| &self.slots[i])
    }

    pub fn wgsl_expr(&self, obj_ident: &str, name: &str) -> Option<String> {
        let slot = self.slot_by_name(name)?;
        let field = format!("{obj_ident}.custom_params[{}].{}", slot.vec4_index, slot.swizzle());
        if slot.is_bool {
            Some(format!("({field} > 0.5f)"))
        } else {
            Some(field)
        }
    }

    pub fn pack_defaults(&self) -> [[f32; 4]; 4] {
        let mut out = [[0.0f32; 4]; 4];
        for slot in &self.slots {
            Self::set_slot_value(&mut out, slot, slot.default_value);
        }
        out
    }

    pub fn pack_overrides(&self, overrides: &BTreeMap<String, [f32; 4]>) -> [[f32; 4]; 4] {
        let mut out = self.pack_defaults();
        for (name, &val) in overrides {
            if let Some(slot) = self.slot_by_name(name) {
                Self::set_slot_value(&mut out, slot, val);
            }
        }
        out
    }

    #[inline]
    pub fn set_slot_value(params: &mut [[f32; 4]; 4], slot: &PropertySlot, val: [f32; 4]) {
        let row = &mut params[usize::from(slot.vec4_index)];
        let start = usize::from(slot.component);
        let len = usize::from(slot.width);
        row[start..start + len].copy_from_slice(&val[..len]);
    }
}

fn validate_property_name(name: &str) -> Result<(), String> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 48 {
        return Err(format!("Invalid Blackboard property name '{name}': expected 1..=48 bytes."));
    }
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        || !bytes[1..].iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(format!("Invalid Blackboard property name '{name}': must be a valid identifier."));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphKeyword {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub display_name: String,
    #[serde(default)]
    pub default_enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphGroup {
    pub id: u32,
    pub title: String,
    pub color: [f32; 3],
    pub at: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StickyNote {
    pub id: u32,
    pub title: String,
    pub body: String,
    pub at: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphDiagnostic {
    pub node_id: Option<u32>,
    pub port: Option<u8>,
    pub message: String,
}

impl GraphDiagnostic {
    pub fn plain(message: impl Into<String>) -> Self {
        Self { node_id: None, port: None, message: message.into() }
    }

    pub fn node(node_id: u32, message: impl Into<String>) -> Self {
        Self { node_id: Some(node_id), port: None, message: message.into() }
    }

    pub fn port(node_id: u32, port: u8, message: impl Into<String>) -> Self {
        Self { node_id: Some(node_id), port: Some(port), message: message.into() }
    }
}

impl fmt::Display for GraphDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GraphDiagnostic {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompileStats {
    pub reachable_nodes: usize,
    pub folded_constants: usize,
    pub cse_hits: usize,
    pub texture_samples: usize,
    pub estimated_alu: usize,
    pub compile_us: u64,
}
