function check(condition, label) {
    if (!condition) throw new Error(label);
}

function typeError(call) {
    try { call(); } catch (error) { return error instanceof TypeError; }
    return false;
}

function equal(a, b) {
    return a.lo === b.lo && a.hi === b.hi;
}

export default {
    onAwake(ctx) {
        check(ctx.getColliderRef2D(ctx.entity) === null, "unpublished collider");
        check(typeError(() => ME.getColliderRef2D({ lo: -1, hi: 0 })), "invalid EntityId");
        check(typeError(() => ctx.getColliderRef2D(null)), "null EntityId");
        this.step = 0;
        this.hits = 0;
        ctx.log.info("awake");
    },
    onFixedUpdate(ctx) {
        this.step++;
        if (this.step === 1) {
            this.bId = ctx.findEntityByName("B");
            this.a = ctx.getColliderRef2D(ctx.entity);
            this.b = ME.getColliderRef2D(this.bId);
            check(Object.isFrozen(this.a) && Object.keys(this.a).length === 0, "opaque reference");
            check(typeError(() => ctx.ignoreCollision2D({}, this.b)), "forged reference");
            check(typeError(() => ctx.ignoreCollision2D({ ...this.a }, this.b)), "copied reference");
            check(typeError(() => ME.ignoreCollision2D(this.bId, this.b)), "EntityId used as collider reference");
            check(typeError(() => ctx.ignoreCollision2D(null, this.b)), "null reference");
            check(typeError(() => ctx.ignoreCollision2D(this.a, this.b, 1)), "non-boolean ignore");
            check(ctx.ignoreCollision2D(this.a, ME.getColliderRef2D(ctx.entity)) === false, "self pair");
            check(ME.ignoreCollision2D(this.b, this.a, false), "restore never-ignored pair");
        }
        if (this.step === 3) check(ME.ignoreCollision2D(this.a, this.b, false), "restore from fixed update");
        ctx.log.info("fixed " + this.step);
    },
    onTriggerEnter2D(ctx, sensor, other) {
        if (!equal(sensor, ctx.entity)) return;
        if (!equal(other, this.bId)) {
            ctx.log.info("C enter " + this.step);
            return;
        }
        this.hits++;
        if (this.hits === 1) check(ctx.ignoreCollision2D(this.b, this.a, undefined), "queue ignore from trigger");
        ctx.log.info("B enter " + this.step);
    }
};
