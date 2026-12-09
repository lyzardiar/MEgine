function equal(actual, expected) {
    if (JSON.stringify(actual) !== JSON.stringify(expected)) {
        throw new Error(`Expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
    }
}

export default {
    onAwake(ctx) {
        this.old = ctx.findEntityByName("Old");
    },
    onCanvasAction(ctx, action) {
        const find = (name) => ctx.findEntityByName(name);
        const A = ctx.entity;
        const B = find("B");
        const C = find("C");
        const read = (...targets) => targets.map((target) => ctx.getSiblingIndex(target));
        const move = (target, index) => equal(ctx.setSiblingIndex(target, index), true);
        switch (action) {
            case "initial":
                equal(read(A, B, C, find("D"), find("E")), [0, 1, 2, 0, 1]);
                break;
            case "first": move(B, Number.MIN_SAFE_INTEGER); break;
            case "last": move(A, Number.MAX_SAFE_INTEGER); break;
            case "same":
                move(B, 1);
                move(find("Only"), -1);
                move(find("Only"), 999);
                equal(ctx.getSiblingIndex(find("Only")), 0);
                break;
            case "other": move(find("E"), 0); break;
            case "hidden": move(C, 0); break;
            case "invalid": {
                const invalid = [null, {}, "B", { lo: B.lo }, { lo: String(B.lo), hi: B.hi },
                    { get lo() { throw new Error("Bad handle"); } }, this.old, find("Root"), find("Canvas"),
                    find("Nested Canvas"), find("Detached"), find("Cyclic")];
                equal(ctx.getSiblingIndex(), null);
                equal(ctx.setSiblingIndex(), false);
                for (const target of invalid) {
                    equal(ctx.getSiblingIndex(target), null);
                    equal(ctx.setSiblingIndex(target, 0), false);
                    move(A, Number.MAX_SAFE_INTEGER);
                }
                for (const index of [undefined, 1.5, "0", NaN, Infinity, Number.MAX_SAFE_INTEGER + 1]) {
                    equal(ctx.setSiblingIndex(B, index), false);
                    move(A, Number.MAX_SAFE_INTEGER);
                }
                equal(read(A, B, C), [0, 1, 2]);
                break;
            }
            case "batch":
                equal(ctx.getSiblingIndex(B), 1);
                move(B, 0);
                move(C, 0);
                equal(ctx.getSiblingIndex(B), 1);
                break;
            case "read-batch": equal(read(A, B, C), [2, 1, 0]); break;
            case "abort":
                move(B, 0);
                throw new Error("CSO-10 rollback");
            case "deferred-same":
                move(B, 0);
                move(B, 1);
                break;
            default: throw new Error(`Unknown replay action ${action}`);
        }
    },
    reorderOnEnter(ctx, event) {
        equal(ctx.setSiblingIndex(event.source, 0), true);
    },
    reorderB(ctx) {
        equal(ctx.setSiblingIndex(ctx.findEntityByName("B"), 0), true);
    },
};
