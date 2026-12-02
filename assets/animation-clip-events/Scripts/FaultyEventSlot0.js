export default {
  onImpactCheck(_param, _eventCtx, ctx) {
    const guard = ctx.findEntityByName("Guard_StatusText");
    if (guard === null) throw new Error("Missing Guard_StatusText");
    ctx.setText(guard, "Guard:DirtyUncommitted");
    ctx.setPosition(guard, [13, 17, 0]);
    throw new Error("Slot0EventBoom");
  },
};
