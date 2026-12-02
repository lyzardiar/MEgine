import { delta, revision } from "./step.ts";

let moduleCalls = 0;

export default {
  fields: { speed: { type: "f32", default: 1 } },
  reloadState: { counter: "number" },
  counter: 0,
  unlisted: 0,
  onAwake(ctx: ScriptContext): void { ctx.log.info(`HR life B slot=${ctx.slotId} rev=${revision} Awake counter=${this.counter}`); },
  onEnable(ctx: ScriptContext): void { ctx.log.info(`HR life B slot=${ctx.slotId} rev=${revision} Enable`); },
  onStart(ctx: ScriptContext): void { ctx.log.info(`HR life B slot=${ctx.slotId} rev=${revision} Start`); },
  onFixedUpdate(ctx: ScriptContext): void {
    const before: number = this.counter; // HR_DAP_B
    this.counter = before + 1;
    this.unlisted += 1;
    moduleCalls += 1;
    ctx.log.info(`HR fixed B slot=${ctx.slotId} rev=${revision} counter=${this.counter} delta=${delta} speed=${this.speed} unlisted=${this.unlisted} module=${moduleCalls}`);
  },
  onDisable(ctx: ScriptContext): void { ctx.log.info(`HR life B slot=${ctx.slotId} rev=${revision} Disable`); },
  onDestroy(ctx: ScriptContext): void { ctx.log.info(`HR life B slot=${ctx.slotId} rev=${revision} Destroy`); },
};
