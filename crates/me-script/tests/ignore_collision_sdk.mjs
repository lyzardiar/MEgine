import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import test from "node:test";

const factory = (0, eval)(readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8"));

test("IC2 browser SDK preserves reference identity across host instances", () => {
    const refs = new WeakMap();
    const calls = [];
    const connect = world => factory((_, op, a, b, value) => {
        if (op === "getColliderRef2D") return a === 1 || a === 2 ? world + ":" + a : null;
        calls.push([a, b, value]);
        return a.startsWith(world + ":") && b.startsWith(world + ":") && a !== b;
    }, undefined, false, refs);
    const first = connect("first");
    const second = connect("second");
    const a = first.global.getColliderRef2D({ lo: 1, hi: 0 });
    const ctx = first.context(7, { lo: 2, hi: 0 }, 1, {});
    const b = ctx.getColliderRef2D(ctx.entity);
    assert(Object.isFrozen(a));
    assert.deepEqual(Reflect.ownKeys(a), []);
    assert.equal(ctx.getColliderRef2D({ lo: 3, hi: 0 }), null);
    assert.equal(ctx.ignoreCollision2D(b, a, undefined), true);
    assert.equal(first.global.ignoreCollision2D(a, b, false), true);
    assert.equal(second.global.ignoreCollision2D(a, b), false);
    assert.throws(() => ctx.ignoreCollision2D({ ...a }, b), TypeError);
    assert.throws(() => ctx.ignoreCollision2D(a, b, 1), TypeError);
    assert.throws(() => ctx.getColliderRef2D({ lo: 1.5, hi: 0 }), TypeError);
    assert.deepEqual(calls, [["first:2", "first:1", true], ["first:1", "first:2", false], ["first:1", "first:2", true]]);
});
