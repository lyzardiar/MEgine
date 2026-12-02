//! Shared observations and isolated asset operations for Canvas inline Sprite replays.

pub mod observe;
pub mod resources;

use serde::Deserialize;
use serde_json::{Map, Value};
use std::{collections::BTreeMap, fs, path::Path};

pub type VerifyResult = Result<(), Box<dyn std::error::Error>>;
pub const TARGET: &str = "ProbeText";

#[derive(Deserialize)]
pub struct Truth {
    pub profiles: BTreeMap<String, Profile>,
    pub cases: BTreeMap<String, Case>,
}

#[derive(Deserialize)]
pub struct Profile {
    pub sizes: Vec<[u32; 2]>,
    pub pixel_tolerance: u8,
}

#[derive(Deserialize)]
pub struct Case {
    pub scene: String,
    pub steps: Vec<Step>,
}

#[derive(Deserialize)]
pub struct Step {
    pub name: String,
    pub scene: Option<String>,
    pub environment: Option<String>,
    pub resource_chain: Option<String>,
    #[serde(default)]
    pub reset_scene: bool,
    pub actions: Vec<Vec<Value>>,
    pub expect: Map<String, Value>,
    pub same_frame_as: Option<String>,
}

pub fn string(value: &Value) -> Result<&str, Box<dyn std::error::Error>> { value.as_str().ok_or_else(|| format!("expected text, got {value}").into()) }
pub fn number(value: &Value) -> Result<f32, Box<dyn std::error::Error>> { value.as_f64().map(|number| number as f32).ok_or_else(|| format!("expected number, got {value}").into()) }
pub fn require(ok: bool, message: impl Into<String>) -> VerifyResult { if ok { Ok(()) } else { Err(message.into().into()) } }
pub fn digest(path: &Path) -> std::io::Result<String> { Ok(blake3::hash(&fs::read(path)?).to_hex().to_string()) }
