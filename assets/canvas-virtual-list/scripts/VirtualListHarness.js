const KEYS = Array.from({ length: 10000 }, (_, index) => `row_${String(index).padStart(4, "0")}`);
const THREE = KEYS.slice(0, 3);
const REVERSED_THREE = [...THREE].reverse();
const REVERSED_KEYS = [...KEYS].reverse();

function record(key) {
  const color = key === "row_9999" ? [0, 1, 0, 1] : Number(key.slice(4)) % 2 ? [0.68, 0.42, 0.16, 1] : [0.16, 0.36, 0.68, 1];
  return { key, fields: { color } };
}

function replace(ctx, list, keys) {
  ctx.setVirtualListItems(list, keys.map(record));
}

export default {
  fields: {
    listEntity: { type: "entity" },
    statusEntity: { type: "entity" },
    controlsOnly: { type: "bool", default: false },
  },

  onStart(ctx) {
    if (!this.controlsOnly) {
      this.rowClicks = 0;
      this.replayForward = false;
      replace(ctx, this.listEntity, []);
    }
  },

  onCanvasAction(ctx, action) {
    if (!this.controlsOnly) return;
    const list = this.listEntity;
    switch (action) {
      case "set0": replace(ctx, list, []); break;
      case "set3": this.reverseThree = false; replace(ctx, list, THREE); break;
      case "set10k": this.reverseMany = false; replace(ctx, list, KEYS); break;
      case "jumpMid": ctx.scrollVirtualListToOffset(list, 299845); break;
      case "jumpTop": ctx.scrollVirtualListToOffset(list, 0); break;
      case "jumpBottom": ctx.scrollVirtualListToOffset(list, 599690); break;
      case "reverse":
        if (ctx.getVirtualListCount(list) !== KEYS.length) return;
        this.reverseMany = !this.reverseMany;
        replace(ctx, list, this.reverseMany ? REVERSED_KEYS : KEYS);
        break;
      case "reorder3":
        if (ctx.getVirtualListCount(list) !== THREE.length) return;
        this.reverseThree = !this.reverseThree;
        replace(ctx, list, this.reverseThree ? REVERSED_THREE : THREE);
        break;
      case "guardClick": ctx.setText(this.statusEntity, "Guard clicked"); break;
    }
  },

  onUpdate(ctx) {
    if (this.controlsOnly) return;
    const list = this.listEntity;
    const edges = ctx.getInput().keysPressed;
    // Explicit frame input keeps the replay independent of startup and presentation tick counts.
    if (edges.includes("Digit1")) ctx.removeVirtualListItem(list, "row_0001");
    if (edges.includes("Digit2")) ctx.scrollVirtualListToOffset(list, 360);
    if (edges.includes("Digit3")) replace(ctx, list, THREE);
    if (edges.includes("Digit4") && ctx.getVirtualListCount(list) === THREE.length) {
      // The replay enters the held-row cases after F26 has reversed the three keys.
      this.replayForward = !this.replayForward;
      replace(ctx, list, this.replayForward ? THREE : REVERSED_THREE);
    }
  },

  onVirtualListRowBind(ctx, row) {
    if (this.controlsOnly) return;
    const label = ctx.findRowChild(row.rowEntity, "RowLabel");
    ctx.setText(label, row.key);
    ctx.setImageColor(row.rowEntity, row.fields.color);
  },

  onVirtualListRowClick(ctx, event) {
    if (this.controlsOnly) return;
    this.rowClicks += 1;
    ctx.setText(this.statusEntity, `Row clicks: ${this.rowClicks}`);
    ctx.log.info("VList click " + JSON.stringify({ key: event.key, index: event.index }));
  },
};
