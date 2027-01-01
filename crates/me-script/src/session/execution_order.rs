use super::ScriptPreflightError;
use crate::ScriptSlot;
use me_project::script_order::ScriptLifecycleStage;
use std::path::Path;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use {me_base::AssetGuid, std::collections::BTreeMap};

pub(crate) const fn stage_index(stage: ScriptLifecycleStage) -> usize {
    match stage {
        ScriptLifecycleStage::Awake => 0,
        ScriptLifecycleStage::OnEnable => 1,
        ScriptLifecycleStage::Start => 2,
        ScriptLifecycleStage::FixedUpdate => 3,
        ScriptLifecycleStage::Update => 4,
        ScriptLifecycleStage::LateUpdate => 5,
    }
}

pub(crate) const ALL_STAGES: [ScriptLifecycleStage; 6] = [
    ScriptLifecycleStage::Awake,
    ScriptLifecycleStage::OnEnable,
    ScriptLifecycleStage::Start,
    ScriptLifecycleStage::FixedUpdate,
    ScriptLifecycleStage::Update,
    ScriptLifecycleStage::LateUpdate,
];

pub(crate) struct ExecutionOrder {
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    project: me_asset::ScriptExecutionOrder,
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    stage_by_guid: BTreeMap<AssetGuid, BTreeMap<ScriptLifecycleStage, i32>>,
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    stage_by_path: BTreeMap<String, BTreeMap<ScriptLifecycleStage, i32>>,
}

impl ExecutionOrder {
    pub(super) fn load(root: &Path) -> Result<Self, ScriptPreflightError> {
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        {
            use super::fault_log;
            use crate::{ScriptFault, ScriptFaultKind, ScriptLogOrigin};
            let preflight_err = |error: String| {
                let path = me_project::script_order::SCRIPT_ORDER_PATH;
                let origin = ScriptLogOrigin { script_path: path.into(), hook: "preflight".into(), ..Default::default() };
                let fault = ScriptFault::new(ScriptFaultKind::InvalidDataSchema, path, error);
                ScriptPreflightError { failures: vec![fault_log(origin, &fault)] }
            };
            let project = me_asset::ScriptExecutionOrder::load(root).map_err(|error| preflight_err(error.to_string()))?;
            let settings = me_project::script_order::ProjectScriptOrder::load(root).map_err(|error| preflight_err(error.to_string()))?;
            let mut stage_by_guid = BTreeMap::new();
            let mut stage_by_path = BTreeMap::new();
            if settings.entries.iter().any(|entry| !entry.stage_priorities.is_empty()) {
                let index = me_asset::ScriptAssetIndex::scan(root).map_err(|error| preflight_err(error.to_string()))?;
                for entry in settings.entries {
                    if entry.stage_priorities.is_empty() { continue; }
                    let Some(path) = index.path_of(entry.guid) else { continue; };
                    stage_by_guid.insert(entry.guid, entry.stage_priorities.clone());
                    stage_by_path.insert(path.to_owned(), entry.stage_priorities);
                }
            }
            Ok(Self { project, stage_by_guid, stage_by_path })
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        { let _ = root; Ok(Self {}) }
    }

    pub(crate) fn priority(&self, slot: &ScriptSlot, module_path: &str) -> i32 {
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        { self.project.priority(slot.script_guid, module_path, slot.execution_priority) }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        { let _ = module_path; slot.execution_priority }
    }

    pub(crate) fn priority_for_stage(&self, slot: &ScriptSlot, module_path: &str, stage: ScriptLifecycleStage) -> i32 {
        if slot.execution_priority != 0 {
            return slot.execution_priority;
        }
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        {
            let map = match slot.script_guid {
                Some(guid) => self.stage_by_guid.get(&guid),
                None if module_path.contains('\\') => self.stage_by_path.get(&module_path.replace('\\', "/")),
                None => self.stage_by_path.get(module_path),
            };
            if let Some(&override_priority) = map.and_then(|stages| stages.get(&stage)) {
                return override_priority;
            }
        }
        self.priority(slot, module_path)
    }

    pub(crate) fn stage_priorities(&self, slot: &ScriptSlot, module_path: &str) -> [i32; 6] {
        ALL_STAGES.map(|stage| self.priority_for_stage(slot, module_path, stage))
    }
}
