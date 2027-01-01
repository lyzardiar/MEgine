//! Per-script defaults for desktop Play sessions. Nonzero component priorities take precedence.
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

pub const SCRIPT_ORDER_PATH: &str = "ProjectSettings/ScriptExecutionOrder.ron";
pub const MAX_SCRIPT_ORDERS: usize = 512;

/// Lifecycle callback stage supporting per-stage execution order overrides.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum ScriptLifecycleStage {
    Awake,
    OnEnable,
    Start,
    FixedUpdate,
    Update,
    LateUpdate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptOrderEntry {
    #[serde(with = "guid")]
    pub guid: AssetGuid,
    pub priority: i32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stage_priorities: BTreeMap<ScriptLifecycleStage, i32>,
}

impl ScriptOrderEntry {
    pub fn priority_for_stage(&self, stage: ScriptLifecycleStage) -> i32 {
        self.stage_priorities.get(&stage).copied().unwrap_or(self.priority)
    }
}

mod guid {
    use super::*;
    pub fn serialize<S: serde::Serializer>(value: &AssetGuid, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<AssetGuid, D::Error> {
        String::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectScriptOrder {
    pub schema_version: u32,
    pub entries: Vec<ScriptOrderEntry>,
}

impl Default for ProjectScriptOrder {
    fn default() -> Self { Self { schema_version: 1, entries: Vec::new() } }
}

fn invalid(message: impl std::fmt::Display) -> crate::ProjectError {
    crate::ProjectError::at("InvalidScriptExecutionOrder", Path::new(SCRIPT_ORDER_PATH), message)
}

impl ProjectScriptOrder {
    pub fn priority_for_stage(&self, guid: AssetGuid, stage: ScriptLifecycleStage) -> i32 {
        self.entries
            .iter()
            .find(|entry| entry.guid == guid)
            .map_or(0, |entry| entry.priority_for_stage(stage))
    }

    pub fn set_stage_priority(&mut self, guid: AssetGuid, stage: ScriptLifecycleStage, priority: i32) {
        if let Some(index) = self.entries.iter().position(|entry| entry.guid == guid) {
            let entry = &mut self.entries[index];
            if priority == 0 && entry.priority == 0 {
                entry.stage_priorities.remove(&stage);
                if entry.stage_priorities.is_empty() {
                    self.entries.remove(index);
                }
            } else {
                entry.stage_priorities.insert(stage, priority);
            }
        } else if priority != 0 {
            let mut stage_priorities = BTreeMap::new();
            stage_priorities.insert(stage, priority);
            self.entries.push(ScriptOrderEntry { guid, priority: 0, stage_priorities });
        }
    }

    pub fn validate(&self) -> crate::Result<()> {
        if self.schema_version != 1 { return Err(invalid("Expected schema_version 1.")); }
        if self.entries.len() > MAX_SCRIPT_ORDERS { return Err(invalid(format!("At most {MAX_SCRIPT_ORDERS} script defaults are supported."))); }
        let mut seen = BTreeSet::new();
        for entry in &self.entries {
            if entry.guid.is_zero() { return Err(invalid("A script must have a nonzero GUID.")); }
            if !seen.insert(entry.guid) { return Err(invalid(format!("Duplicate script GUID {}.", entry.guid))); }
        }
        Ok(())
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(bytes: &[u8]) -> crate::Result<Self> {
        let text = std::str::from_utf8(bytes).map_err(invalid)?;
        let settings: Self = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(invalid)?;
        settings.validate()?;
        Ok(settings)
    }

    #[cfg(feature = "ron-format")]
    pub fn load(root: &Path) -> crate::Result<Self> {
        crate::player_settings::load_settings(root, SCRIPT_ORDER_PATH, "ReadScriptExecutionOrderFailed", Self::from_ron)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    #[test]
    fn project_script_order_validates_schema_size_identity_and_preserves_full_priority_range() {
        let temp = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let file = temp.path().join(SCRIPT_ORDER_PATH);
        assert_eq!(ProjectScriptOrder::load(temp.path()).unwrap(), ProjectScriptOrder::default());
        assert!(!file.parent().unwrap().exists());
        let mut order = ProjectScriptOrder::default();
        for i in 0..MAX_SCRIPT_ORDERS {
            order.entries.push(ScriptOrderEntry {
                guid: AssetGuid::from_hash(&i.to_le_bytes()),
                priority: if i == 0 { i32::MAX } else { i32::MIN },
                stage_priorities: BTreeMap::new(),
            });
        }
        let text = ron::ser::to_string_pretty(&order, ron::ser::PrettyConfig::default()).unwrap();
        std::fs::create_dir(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("\u{feff}{text}")).unwrap();
        assert_eq!(ProjectScriptOrder::load(temp.path()).unwrap(), order);
        order.entries.push(ScriptOrderEntry { guid: AssetGuid::from_hash(b"overflow"), priority: 0, stage_priorities: BTreeMap::new() });
        assert!(order.validate().is_err());
        order.entries.truncate(2);
        order.entries[1] = order.entries[0].clone();
        assert!(order.validate().unwrap_err().message.contains("Duplicate"));
        order.entries[1].guid = AssetGuid::ZERO;
        assert!(order.validate().is_err());
        for bad in ["(entries:[])", "(schema_version:2,entries:[])", "(schema_version:1,entries:[],extra:true)", "bad"] {
            assert!(ProjectScriptOrder::from_ron(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn script_order_stage_priorities_fallback_roundtrip_and_prune() {
        let a = AssetGuid::from_hash(b"script-a");
        let b = AssetGuid::from_hash(b"script-b");
        let mut order = ProjectScriptOrder::default();
        order.entries.push(ScriptOrderEntry { guid: a, priority: 10, stage_priorities: BTreeMap::new() });
        assert_eq!(order.priority_for_stage(a, ScriptLifecycleStage::Update), 10);
        assert_eq!(order.priority_for_stage(b, ScriptLifecycleStage::Update), 0);
        let legacy_text = ron::to_string(&order).unwrap();
        assert!(!legacy_text.contains("stage_priorities"));
        assert_eq!(ProjectScriptOrder::from_ron(legacy_text.as_bytes()).unwrap(), order);

        order.set_stage_priority(a, ScriptLifecycleStage::FixedUpdate, -25);
        order.set_stage_priority(a, ScriptLifecycleStage::LateUpdate, 0);
        order.set_stage_priority(b, ScriptLifecycleStage::Awake, -5);
        assert_eq!(order.priority_for_stage(a, ScriptLifecycleStage::FixedUpdate), -25);
        assert_eq!(order.priority_for_stage(a, ScriptLifecycleStage::LateUpdate), 0);
        assert_eq!(order.priority_for_stage(a, ScriptLifecycleStage::Update), 10);
        assert_eq!(order.priority_for_stage(b, ScriptLifecycleStage::Awake), -5);
        assert_eq!(order.priority_for_stage(b, ScriptLifecycleStage::Start), 0);
        let encoded = ron::to_string(&order).unwrap();
        assert_eq!(ProjectScriptOrder::from_ron(encoded.as_bytes()).unwrap(), order);

        order.set_stage_priority(b, ScriptLifecycleStage::Awake, 0);
        assert_eq!(order.entries.len(), 1);
    }
}
