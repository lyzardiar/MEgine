globalThis.onLegacyHudClick = function (lo, hi, count) {
  ME.setText(ME.findEntityByName("Legacy_StatusText"), "Legacy:" + count);
};

export default {};
