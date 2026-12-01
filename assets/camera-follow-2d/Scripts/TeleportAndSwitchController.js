export default {
  fields: { snap: { type: "bool", default: false } },
  onStart() { this.step = 0; },
  onFixedUpdate(ctx) {
    if (++this.step === 5) ctx.setPosition([15, 0, 0]);
  },
  onUpdate(ctx) {
    if (this.step !== 10 || this.switched) return;
    this.switched = true;
    const camera = ctx.findEntityByName("Camera");
    const target = ctx.findEntityByName("Target_B");
    ctx.setCameraFollowTarget(camera, target, this.snap ? "snap" : "smooth");
  },
};
