function show(ctx, eventCtx, name, param, status = ctx.findEntityByName("Status_EventText")) {
  if (status !== null) {
    const payload = param === undefined ? "" : `:${param}`;
    ctx.setText(status, `Banner:${name}@T${eventCtx.tick}${payload}`);
  }
}

export default {
  onBannerPulse(param, eventCtx, ctx) { show(ctx, eventCtx, "Pulse", param); },
  onAttackHit(param, eventCtx, ctx) { show(ctx, eventCtx, "AttackHit", param); },
  onInactivePanelHit(param, eventCtx, ctx) { show(ctx, eventCtx, "InactivePanelHit", param); },
  onUnboundSlotHit(param, eventCtx, ctx) { show(ctx, eventCtx, "UnboundSlotHit", param); },
  onHealthyBannerEnd(param, eventCtx, ctx) { show(ctx, eventCtx, "HealthyBannerEnd", param); },
  onBannerFollowUp(param, eventCtx, ctx) { show(ctx, eventCtx, "FollowUp", param, ctx.entity); },
};
