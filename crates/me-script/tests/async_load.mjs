import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const factory = (0, eval)(readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8"));

function createHarness() {
    const calls = [];
    const callbacks = new Map();
    let nextId = 1;
    const api = factory((token, op, a, b, c) => {
        calls.push([token, op, a, b, c]);
        const id = nextId++;
        if (op === "asyncLoad.preload") {
            callbacks.set(id, b);
            return id;
        }
        if (op === "asyncLoad.scene") {
            callbacks.set(id, c);
            return id;
        }
        if (op === "asyncLoad.cancel" || op === "asyncLoad.activate") {
            return callbacks.has(a);
        }
        throw new Error(`unexpected op: ${op}`);
    }, undefined, false);
    const ctx = api.context(4, { lo: 1, hi: 0 }, 1, { frame: 1 });
    return { api, calls, callbacks, ctx };
}

test("assets.preload reports monotonic progress and settles lazy promise", async () => {
    const { ctx, callbacks } = createHarness();
    const seen = [];
    const handle = ctx.assets.preload(["assets/Data/a.json", "assets/textures/b.png"], {
        onProgress(progress, info) {
            assert.ok(Object.isFrozen(info));
            seen.push(progress);
        },
        onComplete(res) {
            assert.ok(Object.isFrozen(res));
            assert.equal(res.loaded, 2);
        },
    });
    assert.equal(handle.status, "pending");
    assert.equal(handle.progress, 0);
    const emit = callbacks.get(handle.id);
    assert.equal(emit("progress", { progress: 0.5, phase: "loading", completed: 1, total: 2, failed: 0, current: "assets/Data/a.json" }, ctx), false);
    assert.equal(handle.status, "loading");
    assert.equal(handle.progress, 0.5);
    // Out-of-order lower progress must not regress handle.progress.
    emit("progress", { progress: 0.25, phase: "loading", completed: 1, total: 2, failed: 0, current: null }, ctx);
    assert.equal(handle.progress, 0.5);
    const promise = handle.promise;
    emit("progress", { progress: 1, phase: "complete", completed: 2, total: 2, failed: 0, current: "assets/textures/b.png" }, ctx);
    assert.equal(emit("preloadDone", { ok: true, progress: 1, total: 2, loaded: 2, failed: 0, items: [] }, ctx), true);
    assert.equal(handle.status, "complete");
    assert.equal(handle.progress, 1);
    const result = await promise;
    assert.equal(result.ok, true);
    assert.deepEqual(seen, [0.5, 0.5, 1]);
});

test("scene.loadAsync forwards options, cancel, activate, and callback-only errors do not create unhandled rejections", async () => {
    const { ctx, calls, callbacks } = createHarness();
    let errorCode = null;
    const handle = ctx.scene.loadAsync("Sanctum", {
        additive: true,
        activateOnReady: false,
        onError(err) {
            assert.ok(Object.isFrozen(err));
            errorCode = err.code;
        },
    });
    assert.deepEqual(calls[0][3], { additive: true, activateOnReady: false });
    assert.equal(handle.activate(), true);
    assert.equal(handle.cancel(), true);
    assert.equal(calls[1][1], "asyncLoad.activate");
    assert.equal(calls[1][3], "scene");
    assert.equal(calls[2][1], "asyncLoad.cancel");
    assert.equal(calls[2][3], "scene");
    const emit = callbacks.get(handle.id);
    assert.equal(emit("canceled", { code: "canceled", message: "Async load request was canceled" }, ctx), false);
    assert.equal(handle.status, "canceled");
    assert.equal(errorCode, "canceled");
    await new Promise(resolve => setImmediate(resolve));
});
