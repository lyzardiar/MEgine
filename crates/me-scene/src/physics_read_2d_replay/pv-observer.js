import { sample } from "./pv-step.js";
export default {
    onFixedUpdate(ctx) {
        if (ctx.getText() !== "pv-fixed") return;
        sample(ctx, "later-fixed", [3, -4]);
        ctx.setText("pv-observed");
    }
};
