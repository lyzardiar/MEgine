export default {
  fields: { fractional: { type: "bool", default: false } },
  onStart() { this.step = 0; },
  onFixedUpdate(ctx) {
    const step = Math.min(++this.step, 50);
    const retreat = Math.max(step - 20, 0);
    const advance = Math.min(step, 20);
    const shift = this.fractional ? 8.02 : 0;
    ctx.setPosition([shift + 0.8 * advance - retreat, -5 + 0.65 * advance - 0.52 * retreat, 0]);
  },
};
