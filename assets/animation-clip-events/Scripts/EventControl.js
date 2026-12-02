// Attach to the animation driver. F0 is published before the first fixed update.
export default {
  fields: {
    replay_step: { type: "i32", default: 0 },
    resume_step: { type: "i32", default: 0 },
    force_attack_step: { type: "i32", default: 0 },
  },
  onStart() { this.step = 0; },
  onFixedUpdate(ctx) {
    const step = ++this.step;
    if (step === this.replay_step) ctx.replayAnimation(ctx.entity);
    if (step === this.resume_step) ctx.setAnimationPaused(ctx.entity, false);
    if (step === this.force_attack_step) ctx.setAnimatorBool(ctx.entity, "ForceAttack", true);
  },
};
