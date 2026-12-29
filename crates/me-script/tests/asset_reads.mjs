import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const factory = (0, eval)(readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8"));

function host() {
    const calls = [];
    const cancelResults = [true, false];
    const api = factory((...args) => {
        calls.push(args);
        return args[1] === "asset.cancel" ? cancelResults.shift() : 17;
    }, undefined, false);
    const entity = { lo: 1, hi: 0 };
    const ctx = api.context(9, entity, 1, { frame: 1 });
    const fresh = api.context(10, entity, 1, { frame: 2 });
    return { api, calls, ctx, fresh };
}

test("text and JSON reads deliver values before completion with the callback context", () => {
    for (const [method, reference, payload, expected] of [
        ["readText", "assets/Data/greeting.txt", "你好\n", "你好\n"],
        ["readJson", "550e8400-e29b-41d4-a716-446655440000", '{"items":[1,null,"配置"],"active":true}', { items: [1, null, "配置"], active: true }],
    ]) {
        const { api, ctx, fresh, calls } = host();
        const receiver = {};
        const order = [];
        assert.equal(api.global.assets, undefined);
        assert.notEqual(ctx, fresh);
        ctx.assets[method](reference, {
            onSuccess(value, context) {
                assert.deepEqual(value, expected);
                assert.equal(context, fresh);
                assert.equal(this, receiver);
                order.push("success");
            },
            onError() { assert.fail("Successful asset read reached onError"); },
            onComplete(context) {
                assert.equal(context, fresh);
                assert.equal(this, receiver);
                order.push("complete");
            },
        });

        assert.deepEqual(order, []);
        assert.equal(calls.length, 1);
        const [token, operation, input, deliver] = calls[0];
        assert.deepEqual([token, operation, input], [9, "asset." + method, reference]);
        deliver.call(receiver, fresh, "", "", payload);
        assert.deepEqual(order, ["success", "complete"]);
    }
});

test("JSON parse errors and native errors reach onError before completion", () => {
    for (const [method, nativeCode, nativeMessage, expected] of [
        ["readJson", "", "", { code: "invalidJson", message: "Script asset contains invalid JSON" }],
        ["readJson", "invalidUtf8", "Invalid UTF-8", { code: "invalidUtf8", message: "Invalid UTF-8" }],
        ["readText", "unregistered", "Unknown asset", { code: "unregistered", message: "Unknown asset" }],
    ]) {
        const { ctx, fresh, calls } = host();
        const order = [];
        ctx.assets[method]("assets/Data/input", {
            onSuccess() { assert.fail("Failed asset read reached onSuccess"); },
            onError(error, context) {
                assert.deepEqual(error, expected);
                assert.ok(Object.isFrozen(error));
                assert.equal(context, fresh);
                order.push("error");
            },
            onComplete(context) {
                assert.equal(context, fresh);
                order.push("complete");
            },
        });
        calls[0][3](fresh, nativeCode, nativeMessage, "{invalid JSON");
        assert.deepEqual(order, ["error", "complete"]);
    }
});

test("invalid references and async handlers are rejected before native dispatch", () => {
    const { ctx, calls } = host();
    assert.throws(() => ctx.assets.readText(17), /Expected a script asset GUID or path/);
    for (const hook of ["onSuccess", "onError", "onComplete"]) {
        assert.throws(() => ctx.assets.readText("input", { [hook]: true }), /Expected a script asset handler function/);
        for (const handler of [async () => {}, async function* () {}]) {
            assert.throws(() => ctx.assets.readJson("input", { [hook]: handler }), {
                name: "TypeError", message: /Script asset handlers must execute synchronously/,
            });
        }
    }
    assert.deepEqual(calls, []);
});

test("returning a Promise from any handler is rejected and completion still runs once", async () => {
    for (const hook of ["onSuccess", "onError", "onComplete"]) {
        const { ctx, fresh, calls } = host();
        const order = [];
        const handlers = { onComplete: () => { order.push("onComplete"); } };
        handlers[hook] = () => {
            order.push(hook);
            return hook === "onError" ? Promise.resolve() : Promise.reject(new Error("handled by the asset bridge"));
        };
        ctx.assets.readText("input", handlers);
        const code = hook === "onError" ? "unregistered" : "";
        assert.throws(() => calls[0][3](fresh, code, "", "value"), {
            name: "TypeError", message: /Script asset handlers must execute synchronously/,
        });
        assert.deepEqual(order, hook === "onComplete" ? [hook] : [hook, "onComplete"]);
    }
    await new Promise(resolve => setImmediate(resolve));
});

test("a throwing outcome handler still runs completion and preserves the exception", () => {
    const { ctx, fresh, calls } = host();
    const fault = new Error("callback fault");
    let completions = 0;
    ctx.assets.readText("input", {
        onSuccess() { throw fault; },
        onComplete(context) {
            assert.equal(context, fresh);
            ++completions;
        },
    });
    assert.throws(() => calls[0][3](fresh, "", "", "value"), error => error === fault);
    assert.equal(completions, 1);
});

test("a request forwards cancel with its native ID and reports the native result", () => {
    const { ctx, calls } = host();
    const request = ctx.assets.readText("assets/Data/greeting.txt");
    assert.ok(Object.isFrozen(request));
    assert.equal(request.cancel(), true);
    assert.equal(request.cancel(), false);
    assert.deepEqual(calls.slice(1), [[0, "asset.cancel", 17], [0, "asset.cancel", 17]]);
});
