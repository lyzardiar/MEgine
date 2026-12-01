export default {
  onStart() { this.step = 0; },
  onFixedUpdate(ctx) {
    const step = ++this.step;
    const target = ctx.findEntityByName("Target_A");
    if (target === null) return;
    if (step === 31) ctx.setActive(target, true);
    if (step <= 20 || step >= 31) ctx.setPosition(target, [(step - (step >= 31 ? 10 : 0)) / 10, 0, 0]);
  },
  onUpdate(ctx) {
    if (this.step === 20 && !this.inactivated) {
      this.inactivated = true;
      ctx.setActive(ctx.findEntityByName("Target_A"), false);
    }
  },
};
