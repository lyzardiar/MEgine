export default {
  fields: {
    targetPos: { type: "vec3", default: [4.0, 0.0, 0.0] },
    allowPartial: { type: "bool", default: false },
  },
  onAwake(ctx) {
    ctx.setDestination(this.targetPos, { allowPartial: this.allowPartial });
  },
};
