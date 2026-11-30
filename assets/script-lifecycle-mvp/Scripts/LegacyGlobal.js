globalThis.onLegacyHudClick = function (lo, hi, count) {
  ME.setText(ME.findEntityByName("Legacy_StatusText"), "Legacy:" + count);
  globalThis.reportScriptLifecycleEntry?.();
};

export default {};
