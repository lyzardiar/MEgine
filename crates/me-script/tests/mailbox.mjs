import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const factory = (0, eval)(readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8"));

function host() {
    const calls = [];
    const api = factory((...args) => { calls.push(args); return args[1] === "setTimer" ? 17 : true; }, undefined, false);
    return { ctx: api.context(9, { lo: 1, hi: 0 }, 0, { frame: 1 }), calls, api };
}

test("messages cross domains as snapshots and timer IDs stay scoped to the callback", () => {
    const { ctx, calls, api } = host();
    const data = { hp: [10, false, null, "角色"] };
    assert.equal(api.global.sendEvent, undefined);
    assert.equal(ctx.sendEvent(ctx.entity, 0, "hit", data), true);
    data.hp[0] = 0;
    assert.equal(ctx.setTimer(1), 17);
    assert.equal(ctx.cancelTimer(17), true);
    assert.deepEqual(calls, [
        [9, "sendEvent", ctx.entity, 0, ["hit", '{"hp":[10,false,null,"角色"]}']],
        [9, "setTimer", 1, false, "null"],
        [9, "cancelTimer", 17],
    ]);
    assert.equal(api.parseMessage(calls[0][4][1]).hp[0], 10);
});

test("message encoding respects UTF-8, depth and node bounds without invoking getters", () => {
    const { ctx, calls } = host();
    let accessed = false;
    const accessor = { get hp() { accessed = true; return 1; } };
    const cycle = {};
    cycle.self = cycle;
    const send = data => ctx.sendEvent(ctx.entity, 1, "hit", data);
    assert.ok(send("🐱".repeat(1023) + "ab"));
    assert.ok(send(Array(127).fill(true)));
    for (const value of ["🐱".repeat(1023) + "abc", Array(128).fill(0), Array(1), cycle, accessor, { hp: NaN }, Infinity, new Date(), 1n, () => {}]) {
        assert.throws(() => send(value), /Script message/);
        assert.throws(() => ctx.setTimer(0, false, value), /Script message/);
    }
    assert.equal(accessed, false);
    assert.equal(calls.length, 2);
});
