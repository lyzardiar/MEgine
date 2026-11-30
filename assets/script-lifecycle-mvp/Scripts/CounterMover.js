function publishStatus(mover, ctx) {
  ctx.setText(mover.statusLabel, `${mover.tagPrefix}:${mover.trace}:F${mover.frames}:C${mover.clicks}`);
}

export default {
  fields: {
    stepPerFrame: { type: "f32", default: 0.02 },
    tagPrefix: { type: "string", default: "Def" },
    statusLabel: { type: "entity" },
  },
  onAwake() {
    this.trace = "A";
    this.frames = 0;
    this.clicks = 0;
  },
  onEnable() {
    this.trace += "E";
  },
  onStart() {
    this.trace += "S";
  },
  onUpdate(ctx) {
    const { position: [x, y, z] } = ctx.getTransform();
    ctx.setPosition(ctx.entity, [x + this.stepPerFrame, y, z]);
    this.frames += 1;
    // The button relay writes its own count through the shared HUD label.
    const count = ctx.getText(this.statusLabel)?.match(/:C(\d+)$/)?.[1];
    if (count !== undefined) this.clicks = Number(count);
    publishStatus(this, ctx);
  },
  onCanvasClick(ctx) {
    this.clicks += 1;
    publishStatus(this, ctx);
  },
  onDisable() {
    this.trace += "D";
  },
};
