const revision = 1;
const mark = (ctx, label) => ctx.log.info(`SP ${label} ${revision}`);

export default {
  fields: { label: { type: "string", default: "" } },
  onAwake(ctx) { mark(ctx, this.label); },
  onEnable(ctx) { mark(ctx, this.label); },
  onStart(ctx) { mark(ctx, this.label); },
  onFixedUpdate(ctx) { mark(ctx, this.label); },
  onUpdate(ctx) { mark(ctx, this.label); },
  onDisable(ctx) { ctx.getTransform(); },
  onDestroy(ctx) { ctx.getTransform(); },
};
