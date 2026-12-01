export default {
  onStart() { this.step = 0; },
  onFixedUpdate(ctx) {
    const step = Math.min(++this.step, 60);
    ctx.setPosition([step / 10, 0, 0]);
  },
};
