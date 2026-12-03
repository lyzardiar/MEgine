export default {
    onStart() { this.step = 0; },
    onFixedUpdate(ctx) {
        if (++this.step === 2) ctx.setPosition([0.25, 0, 0]);
    },
};
