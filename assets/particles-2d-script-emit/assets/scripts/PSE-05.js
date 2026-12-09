function emit(ctx, label, count) {
    const result = ME.emitParticles2D(ME.findEntityByName("Emitter"), count);
    ctx.log.info("PSE " + JSON.stringify({ label, count, result }));
}

export default {
    onAwake(ctx) {
        this.fixed = 0;
        emit(ctx, "startup", 2);
    },
    onFixedUpdate(ctx) {
        if (++this.fixed === 2) emit(ctx, "after-restart", 2);
    },
    onUpdate(ctx) {
        if (this.fixed === 1) emit(ctx, "pending-restart", 1);
        if (this.fixed === 2) emit(ctx, "pending-stop", 1);
    },
};
