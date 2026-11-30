export function clampStep(rawDelta, maxStep) {
  const clamped = rawDelta > maxStep ? maxStep : rawDelta;
  return clamped;
}
