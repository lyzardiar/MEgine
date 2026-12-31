use super::ScriptPreflightError;
use crate::ScriptSlot;
use std::path::Path;

pub(crate) struct ExecutionOrder {
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    project: me_asset::ScriptExecutionOrder,
}

impl ExecutionOrder {
    pub(super) fn load(root: &Path) -> Result<Self, ScriptPreflightError> {
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        {
            use super::fault_log;
            use crate::{ScriptFault, ScriptFaultKind, ScriptLogOrigin};
            let project = me_asset::ScriptExecutionOrder::load(root).map_err(|error| {
                let path = me_project::script_order::SCRIPT_ORDER_PATH;
                let origin = ScriptLogOrigin { script_path: path.into(), hook: "preflight".into(), ..Default::default() };
                let fault = ScriptFault::new(ScriptFaultKind::InvalidDataSchema, path, error.to_string());
                ScriptPreflightError { failures: vec![fault_log(origin, &fault)] }
            })?;
            Ok(Self { project })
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
}
