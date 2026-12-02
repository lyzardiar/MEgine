function show(ctx, eventCtx, name, param) {
  const status = ctx.findEntityByName("Status_EventText");
  if (status !== null) {
    const payload = param === undefined ? "" : `:${param}`;
    ctx.setText(status, `Player:${name}@T${eventCtx.tick}${payload}`);
  }
}

export default {
  fields: {
    pause_on_combo: { type: "bool", default: false },
  },
  onClipStart(param, eventCtx, ctx) { show(ctx, eventCtx, "ClipStart", param); },
  onComboWindow(param, eventCtx, ctx) {
    show(ctx, eventCtx, "ComboWindow", param);
    if (this.pause_on_combo) ctx.setAnimationPaused(eventCtx.playerEntityId, true);
  },
  onComboWeight(param, eventCtx, ctx) { show(ctx, eventCtx, "ComboWeight", param); },
  onClipTail(param, eventCtx, ctx) { show(ctx, eventCtx, "ClipTail", param); },
  onMicroHead(param, eventCtx, ctx) { show(ctx, eventCtx, "MicroHead", param); },
  onMicroMid(param, eventCtx, ctx) { show(ctx, eventCtx, "MicroMid", param); },
  onMicroTail(param, eventCtx, ctx) { show(ctx, eventCtx, "MicroTail", param); },
  onIdleBegin(param, eventCtx, ctx) { show(ctx, eventCtx, "IdleBegin", param); },
  onIdleBreath(param, eventCtx, ctx) { show(ctx, eventCtx, "IdleBreath", param); },
  onIdleExitReady(param, eventCtx, ctx) { show(ctx, eventCtx, "IdleExitReady", param); },
  onIdleLate(param, eventCtx, ctx) { show(ctx, eventCtx, "IdleLate", param); },
  onAttackStart(param, eventCtx, ctx) { show(ctx, eventCtx, "AttackStart", param); },
  onAttackEnd(param, eventCtx, ctx) { show(ctx, eventCtx, "AttackEnd", param); },
  onCycleHealthyStart(param, eventCtx, ctx) { show(ctx, eventCtx, "CycleHealthyStart", param); },
};
