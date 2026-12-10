function emit(ctx, label, count) {
    const result = ME.emitParticles2D(ME.findEntityByName("Emitter"), count);
    ctx.log.info("PSE " + JSON.stringify({ label, count, result }));
}

export default {
    onAwake() { this.updates = 0; },
    onUpdate(ctx) {
        const count = [1, 2, 1][this.updates++];
        if (count !== undefined) emit(ctx, "update", count);
    },
    onTriggerEnter2D(ctx) { emit(ctx, "physics", 1); },
};
