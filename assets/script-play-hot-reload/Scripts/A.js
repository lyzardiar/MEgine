import { delta, revision } from "./step.ts";

let moduleCalls = 0;

export default {
  fields: { speed: { type: "f32", default: 1 } },
  reloadState: { counter: "number" },
  counter: 0,
  unlisted: 0,
  onAwake(ctx) { ctx.log.info(`HR life A slot=${ctx.slotId} rev=${revision} Awake counter=${this.counter}`); },
  onEnable(ctx) { ctx.log.info(`HR life A slot=${ctx.slotId} rev=${revision} Enable`); },
  onStart(ctx) { ctx.log.info(`HR life A slot=${ctx.slotId} rev=${revision} Start`); },
  onFixedUpdate(ctx) {
    const before = this.counter; // HR_DAP_A
    const [x, y, z] = ctx.getTransform().position;
    ctx.setPosition(ctx.entity, [x + delta, y, z]);
    this.counter = before + 1;
    this.unlisted += 1;
    moduleCalls += 1;
    ctx.log.info(`HR fixed A slot=${ctx.slotId} rev=${revision} counter=${this.counter} x=${x + delta} speed=${this.speed} unlisted=${this.unlisted} module=${moduleCalls}`);
  },
  onDisable(ctx) { ctx.log.info(`HR life A slot=${ctx.slotId} rev=${revision} Disable`); },
  onDestroy(ctx) { ctx.log.info(`HR life A slot=${ctx.slotId} rev=${revision} Destroy`); },
  onMarker(param, event, ctx) {
    ctx.log.info(`HR event A slot=${ctx.slotId} rev=${revision} marker=${param} tick=${event.tick}`);
  },
};
