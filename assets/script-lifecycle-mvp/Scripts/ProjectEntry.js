// This global is available only when the project manifest's script_entry runs.
globalThis.reportScriptLifecycleEntry = function () {
  ME.log.info("ScriptLifecycleProjectEntry");
};
