import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const factory = (0, eval)(readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8"));

for (const native of [false, true]) {
    test(`timer units, callback scope and coroutine cancellation (native=${native})`, () => {
        const calls = [];
        const api = factory((...args) => { calls.push(args); return calls.length; }, undefined, native);
        const entity = { lo: 1, hi: 0 };
        const context = token => api.context(token, entity, 0, { frame: token });
        const ctx = context(1);
        const tick = () => {};
        ctx.setTimeout(tick, 250);
        ctx.setInterval(tick, 500, { unscaled: true });
        assert.deepEqual(calls, [[1, "setCallbackTimer", 0.25, 0, tick], [1, "setCallbackTimer", 0.5, 3, tick]]);
        assert.throws(() => ctx.setTimeout(async () => {}, 20), TypeError);
        assert.throws(() => ctx.WaitForSeconds(Infinity), RangeError);
        const frames = [];
        const job = ctx.startCoroutine(function* (step) {
            frames.push(step.time.frame);
            const next = yield step.WaitForSeconds(0.125, { unscaled: true });
            frames.push(next.time.frame);
            yield;
        });
        assert.deepEqual(frames, []);
        calls.at(-1)[4](context(2));
        assert.deepEqual(calls.at(-1).slice(0, 4), [0, "setCallbackTimer", 0.125, 2]);
        calls.at(-1)[4](context(3));
        assert.deepEqual(frames, [2, 3]);
        assert.deepEqual(calls.at(-1).slice(0, 4), [0, "setCallbackTimer", 0, 0]);
        job.cancel();
        assert.deepEqual(calls.at(-1), [0, "cancelTimer", 5]);
    });
}
