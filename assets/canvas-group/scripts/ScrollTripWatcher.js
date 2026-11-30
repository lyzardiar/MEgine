export default {
  fields: {
    tripAtFrame: { type: "i32", default: 13 },
    disableRaycastsOnly: { type: "bool", default: false },
  },
  onUpdate(ctx, _dt) {
    if (ctx.time.frame !== this.tripAtFrame) return;
    if (this.disableRaycastsOnly) {
      ctx.setCanvasGroupBlocksRaycasts(false);
    } else {
      ctx.setCanvasGroupInteractable(false);
    }
  },
};
