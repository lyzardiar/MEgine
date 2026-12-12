export default {
  onStart(ctx) {
    const { position, scale } = ctx.getTransform();
    const half = Math.sqrt(0.5);
    ctx.setTransform(ctx.entity, { position, rotation: [0, 0, half, half], scale });
    ctx.setSpotLight(ctx.entity, { innerAngleDeg: 22, outerAngleDeg: 72, color: [0.25, 0.5, 0.75] });
  },
};
