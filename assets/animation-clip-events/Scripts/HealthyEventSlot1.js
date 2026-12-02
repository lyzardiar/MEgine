export default {
  onStart() { this.impactCount = 0; },
  onImpactCheck(param, eventCtx, ctx) {
    const status = ctx.findEntityByName("Status_EventText");
    if (status === null) throw new Error("Missing Status_EventText");
    ctx.setText(status, `Slot1:OK#${++this.impactCount}@T${eventCtx.tick}:${param ?? "impact"}`);
  },
};
