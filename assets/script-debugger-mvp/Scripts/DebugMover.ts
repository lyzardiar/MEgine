import { clampStep } from "./MathHelper.js";

export interface MoveStats {
  readonly frame: number;
  readonly appliedDelta: number;
}

export default {
  fields: {
    speed: { type: "f32", default: 2.0 },
    maxStep: { type: "f32", default: 0.4 },
    hudLabel: { type: "entity" },
  },
  onStart(ctx: ScriptContext): void {
    this.frameCount = 0;
  },
  onUpdate(ctx: ScriptContext, dt: number): void {
    type LocalVec = [number, number, number];
    this.frameCount += 1;
    const rawDelta: number = Math.round(this.speed * dt * 1000) / 1000;
    const applied: number = clampStep(rawDelta, this.maxStep);
    const stats: MoveStats = { frame: this.frameCount, appliedDelta: applied };
    const pos: LocalVec = ctx.getTransform().position;
    ctx.setPosition(ctx.entity, [pos[0] + stats.appliedDelta, pos[1], pos[2]]);
    ctx.setText(this.hudLabel, `TS:F${stats.frame}:D${stats.appliedDelta.toFixed(2)}`);
  },
};
