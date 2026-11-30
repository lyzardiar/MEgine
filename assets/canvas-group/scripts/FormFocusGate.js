export default {
  fields: { tripAtFrame: { type: "i32", default: 21 } },
  onUpdate(ctx, _dt) {
    if (ctx.time.frame === this.tripAtFrame) ctx.setCanvasGroupInteractable(false);
  },
};
