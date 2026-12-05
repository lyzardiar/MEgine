const echoName = "Echo_DragStatus";
const dropZoneNames = [
  "Slot_SelfCombo", "DropZone_Bag", "DropZone_Equip", "DropZone_QuestOnly",
  "DropZone_NestedOuter", "DropZone_NestedInner",
];

function sameEntity(left, right) {
  return left !== null && right !== null && left.lo === right.lo && left.hi === right.hi;
}

export default {
  fields: {
    modalVisible: { type: "bool", default: false },
  },
  onEnable(ctx) {
    ctx.setCanvasInputEnabled(ctx.entity, true);
  },
  onCanvasInput(ctx, input) {
    const pressed = key => input.keysPressed.includes(key);
    if (pressed("B")) {
      this.modalVisible = !this.modalVisible;
      ctx.setActive(ctx.findEntityByName("Modal_Blocker"), this.modalVisible);
    } else if (pressed("D")) {
      ctx.setActive(ctx.findEntityByName("DropZone_Equip"), false);
    } else if (pressed("I")) {
      ctx.setDragSourceInteractable(ctx.findEntityByName("Source_Potion"), false);
    } else if (pressed("W")) {
      // The headless fixture host consumes this request and despawns #103 before refreshing the pointer.
      ctx.setText(ctx.findEntityByName(echoName), "Fixture:DespawnRequested(#103)");
    } else if (pressed("X")) {
      ctx.setDropZoneInteractable(ctx.findEntityByName("DropZone_QuestOnly"), false);
    } else {
      return;
    }
    ctx.consumeCanvasInput();
  },
  onCanvasDragAction(ctx, fnName, ev) {
    if (fnName !== "echo" || !ev.outcome) return;
    if (ev.outcome !== "Committed" && ev.outcome !== "Cancelled" && !ev.outcome.startsWith("Rejected")) return;
    let status = ev.outcome;
    if (ev.outcome === "Committed") {
      const zone = dropZoneNames.find(name => sameEntity(ctx.findEntityByName(name), ev.dropZoneEntity));
      if (zone) status += '("' + zone + '")';
    } else if (ev.cancelReason) {
      status += "(" + ev.cancelReason + ")";
    }
    ctx.setText(ctx.findEntityByName(echoName), status);
  },
};
