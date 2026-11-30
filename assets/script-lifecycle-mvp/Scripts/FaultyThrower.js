export default {
  fields: {
    targetLabel: { type: "entity" },
  },
  onAwake() {
    this.frames = 0;
  },
  onUpdate(ctx) {
    this.frames += 1;
    if (this.frames === 1) ctx.setText(this.targetLabel, "Fault:F1_OK");
    if (this.frames === 2) {
      ctx.setText(this.targetLabel, "DIRTY_UNCOMMITTED");
      throw new Error("BoomFrame2");
    }
  },
};
