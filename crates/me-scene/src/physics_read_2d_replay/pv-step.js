import { expect as check } from "./pv2.js";
export function sample(ctx, label, expected) {
    const results = {};
    for (const [name, api] of [["ctx", ctx], ["ME", ME]]) {
        const actual = [api.getBodyPointVelocity2D([12, 2]), api.getBodyRelativePointVelocity2D([2, 5])];
        actual.forEach(value => check(label, value, expected));
        results[name] = actual;
    }
    ctx.log.info("physics-read " + JSON.stringify({id: "PV2-07", sample: label, expected, results,
        max_error: Math.max(...Object.values(results).flat().flatMap(v => v.map((x, i) => Math.abs(x - expected[i]))))}));
}
export default {
    onFixedUpdate(ctx) {
        if (ctx.getText() !== "pv-ready") return;
        sample(ctx, "pre-step", [3, -4]);
        ctx.setBodyVelocity2D([7, 2]);
        sample(ctx, "staged", [3, -4]);
        ctx.setText("pv-fixed");
    },
    onTriggerEnter2D(ctx) {
        if (ctx.getText() !== "pv-observed") return;
        sample(ctx, "enter", [7, 2]);
        ctx.setText("pv-running");
    },
    onUpdate(ctx) {
        if (ctx.getText() === "pv-running") sample(ctx, "update", [7, 2]);
    }
};
