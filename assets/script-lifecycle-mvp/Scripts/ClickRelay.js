export default {
  fields: {
    moverEntity: { type: "entity" },
    statusLabel: { type: "entity" },
  },
  onCanvasClick(ctx, count) {
    if (this.moverEntity === null || this.statusLabel === null) return;
    const status = ctx.getText(this.statusLabel);
    ctx.setText(this.statusLabel, status.replace(/:C\d+$/, "") + ":C" + count);
  },
};
