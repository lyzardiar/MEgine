export default {
  step: 0,
  onFixedUpdate(ctx) {
    if (++this.step !== 4) return;
    ctx.setTransform({
      position: [-1, 1, 0.25],
      rotation: [0, 0, Math.SQRT1_2, Math.SQRT1_2],
      scale: [2, 3, 0.5],
    });
  },
};
