export function expect(label, actual, expected) {
    const error = Array.isArray(actual) && actual.length === 2
        ? Math.max(Math.abs(actual[0] - expected?.[0]), Math.abs(actual[1] - expected?.[1])) : NaN;
    if (expected === null ? actual !== null : !(error <= 1e-4)) {
        throw Error(`${label}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}, error ${error}`);
    }
}

function pair(ctx, label, target, world, local, expected) {
    expect(`${label} world ME ${world}`, ME.getBodyPointVelocity2D(target, world), expected);
    expect(`${label} local ME ${local}`, ME.getBodyRelativePointVelocity2D(target, local), expected);
    expect(`${label} world ctx ${world}`, ctx.getBodyPointVelocity2D(target, world), expected);
    expect(`${label} local ctx ${local}`, ctx.getBodyRelativePointVelocity2D(target, local), expected);
}

export default {
    onEnable(ctx) {
        const at = (name, world, local, expected) => pair(ctx, name, ctx.findEntityByName(name), world, local, expected);
        at("PV2-01", [12, 2], [2, 5], [3, -4]);
        at("PV2-02", [4, 1], [3, -1], [2, 6]);
        at("PV2-03", [-1, 5], [-2, 3], [8, 10]);
        at("PV2-04", [10, 20], [0, 0], [-1, -7]);
        at("PV2-04", [12, 19], [2, -1], [1, -3]);
        at("PV2-04", [15, 23], [5, 3], [-7, 3]);
        at("PV2-05", [1, 0], [2, 3], [4, 11]);
        at("PV2-08", [1, 0], [2, 3], [-2, -3]);
        at("collider only", [0, 0], [0, 0], null);
        for (const api of [ME, ctx]) {
            for (const name of ["getBodyPointVelocity2D", "getBodyRelativePointVelocity2D"]) {
                const query = api[name];
                expect("PV2-10 self", query([0, 0]), [3, -4]);
                expect("PV2-10 explicit self", query(ctx.entity, [0, 0]), [3, -4]);
                for (const ref of [null, undefined, {}, {lo: "1", hi: 1}, {get lo() { throw Error("ref"); }}]) {
                    expect("PV2-06 invalid ref", query(ref, [0, 0]), null);
                }
                for (const input of [[], [0], [0, 0, 0], [0, "0"], [NaN, 0], [Infinity, 0], [Number.MAX_VALUE, 0], new Float32Array(2)]) {
                    expect("PV2-10 invalid point", query(input), null);
                }
                expect("PV2-10 missing args", query(), null);
                expect("PV2-10 extra args", query(ctx.entity, [0, 0], 0), null);
                query([0, 0])[0] = 100;
                expect("PV2-10 isolated return", query([0, 0]), [3, -4]);
            }
        }
        this.reference = ctx.findEntityByName("PV2-02");
        ctx.setText("startup");
    },
    onFixedUpdate(ctx) {
        pair(ctx, "PV2-07 pre-step", ctx.entity, [12, 2], [2, 5], [3, -4]);
        ctx.setBodyVelocity2D([7, 2]);
        pair(ctx, "PV2-07 staged write", ctx.entity, [12, 2], [2, 5], [3, -4]);
        ctx.setText("fixed");
    },
    onTriggerEnter2D(ctx) {
        if (ctx.getText() !== "observed") throw Error("PV2-07 missing later fixed callback");
        pair(ctx, "PV2-07 trigger", ctx.entity, [12, 2], [2, 5], [7, 2]);
        ctx.setText("trigger");
    },
    onUpdate(ctx) {
        pair(ctx, "PV2-07 update", ctx.entity, [12, 2], [2, 5], [7, 2]);
        if (ctx.getText() !== "trigger" && !ctx.getText().startsWith("trigger|")) throw Error("PV2-07 missing trigger");
        if (ctx.findEntityByName("PV2-02") === null) pair(ctx, "PV2-06 destroyed", this.reference, [4, 1], [3, -1], null);
        ctx.setText(ctx.getText() + "|frame");
    }
};
