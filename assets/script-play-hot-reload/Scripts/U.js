export default {
  fields: { speed: { type: "f32", default: 1 } },
  reloadState: { counter: "number" },
  counter: 0,
  onAwake(ctx) { ctx.log.info(`HR life U slot=${ctx.slotId} rev=1 Awake counter=${this.counter}`); },
  onEnable(ctx) { ctx.log.info(`HR life U slot=${ctx.slotId} rev=1 Enable`); },
  onStart(ctx) { ctx.log.info(`HR life U slot=${ctx.slotId} rev=1 Start`); },
  onFixedUpdate(ctx) {
    this.counter += 1;
    ctx.log.info(`HR fixed U slot=${ctx.slotId} rev=1 counter=${this.counter} speed=${this.speed}`);
  },
  onDisable(ctx) { ctx.log.info(`HR life U slot=${ctx.slotId} rev=1 Disable`); },
  onDestroy(ctx) { ctx.log.info(`HR life U slot=${ctx.slotId} rev=1 Destroy`); },
};
