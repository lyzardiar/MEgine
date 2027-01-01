import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const hostSource = readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8");
const sdkSource = readFileSync(new URL("../src/behaviour_sdk.js", import.meta.url), "utf8");
const { GameObject, MeshRenderer } = await import(
    `data:text/javascript;base64,${Buffer.from(sdkSource).toString("base64")}`
);

function refFnv1a64(name) {
    const bytes = new TextEncoder().encode(name);
    let hash = 0xcbf29ce484222325n;
    for (const byte of bytes) {
        hash = ((hash ^ BigInt(byte)) * 0x00000100000001b3n) & 0xffffffffffffffffn;
    }
    return hash.toString();
}

function makeHost() {
    const calls = [];
    const factory = (0, eval)(hostSource);
    const api = factory((token, op, target, value, extra) => {
        calls.push([token, op, target, value, extra]);
        if (op === "getMaterialBaseColor") return [0.1, 0.2, 0.3, 1.0];
        return undefined;
    }, () => {}, true);
    const entity = { lo: 7, hi: 0 };
    const ctx = api.context(42, entity, 1, { dt: 1 / 60, fixedDt: 1 / 60, elapsed: 0, frame: 1 });
    return { api, ctx, entity, calls };
}

test("Shader.propertyToId matches 64-bit FNV-1a UTF-8 bytes including emoji and lone surrogates", () => {
    const { api, ctx } = makeHost();
    const samples = ["", "_BaseColor", "_Metallic", "_Roughness", "TintColor", "café", "中文属性🎨", "a\ud800b"];
    for (const name of samples) {
        const expected = refFnv1a64(name);
        assert.equal(api.global.Shader.propertyToId(name), expected, `global mismatch for ${name}`);
        assert.equal(ctx.Shader.propertyToId(name), expected, `ctx mismatch for ${name}`);
    }
    assert.throws(() => ctx.Shader.propertyToId(123), TypeError);
    assert.ok(Object.isFrozen(ctx.Shader));
    assert.ok(Object.isFrozen(ctx.Material));
});

test("host_api material flat and namespace methods forward expected payloads and freeze getter", () => {
    const { ctx, entity, calls } = makeHost();
    const base = ctx.getMaterialBaseColor(entity);
    assert.deepEqual(base, [0.1, 0.2, 0.3, 1.0]);
    assert.ok(Object.isFrozen(base));
    assert.deepEqual(ctx.Material.getBaseColor(entity), [0.1, 0.2, 0.3, 1.0]);

    const flashId = ctx.Shader.propertyToId("_HitFlash");
    ctx.setMaterialBaseColor(entity, 0.2, 0.4, 0.6, 0.8);
    ctx.setMaterialMetallic(entity, 0.7);
    ctx.setMaterialRoughness(entity, 0.3);
    ctx.setMaterialEmissive(entity, 1.0, 0.5, 0.25, 3.5);
    ctx.setMaterialAlphaCutoff(entity, 0.5);
    ctx.setMaterialUvTransform(entity, 2, 3, 0.25, -0.5);
    ctx.setMaterialFloat(entity, "_HitFlash", 0.9);
    ctx.setMaterialColor(entity, flashId, 2, 1, 0.5, 1);
    ctx.setMaterialVec4(entity, BigInt(flashId), 1, 2, 3, 4);
    ctx.clearMaterialPropertyBlock();
    ctx.Material.setFloat(entity, 42, 1.25);
    ctx.Material.clearPropertyBlock(entity);

    assert.deepEqual(calls.slice(2), [
        [42, "setMaterialBaseColor", entity, [0.2, 0.4, 0.6, 0.8], undefined],
        [42, "setMaterialMetallic", entity, 0.7, undefined],
        [42, "setMaterialRoughness", entity, 0.3, undefined],
        [42, "setMaterialEmissive", entity, { color: [1.0, 0.5, 0.25], intensity: 3.5 }, undefined],
        [42, "setMaterialAlphaCutoff", entity, 0.5, undefined],
        [42, "setMaterialUvTransform", entity, { tiling: [2, 3], offset: [0.25, -0.5] }, undefined],
        [42, "setMaterialFloat", entity, { id: flashId, value: 0.9 }, undefined],
        [42, "setMaterialColor", entity, { id: flashId, value: [2, 1, 0.5, 1] }, undefined],
        [42, "setMaterialVec4", entity, { id: flashId, value: [1, 2, 3, 4] }, undefined],
        [42, "clearMaterialPropertyBlock", entity, true, undefined],
        [42, "setMaterialFloat", entity, { id: "42", value: 1.25 }, undefined],
        [42, "clearMaterialPropertyBlock", entity, true, undefined],
    ]);

    assert.throws(() => ctx.setMaterialFloat(entity, -1n, 0.5), RangeError);
    assert.throws(() => ctx.setMaterialFloat(entity, 18446744073709551616n, 0.5), RangeError);
    assert.throws(() => ctx.setMaterialFloat(entity, "18446744073709551616", 0.5), RangeError);
    assert.throws(() => ctx.setMaterialFloat(entity, -5, 0.5), RangeError);
    assert.throws(() => ctx.setMaterialFloat(entity, 1.5, 0.5), RangeError);
    assert.throws(() => ctx.setMaterialFloat(entity, {}, 0.5), TypeError);
});

test("MeshRenderer wrapper forwards material and property block operations", () => {
    const { ctx, entity, calls } = makeHost();
    const attached = new Set(["MeshRenderer"]);
    const wrappedCtx = {
        ...ctx,
        hasNativeComponent(target, kind) { return target === entity && attached.has(kind); },
    };
    const host = { context: () => wrappedCtx, components: () => [] };
    const go = new GameObject(entity, host);
    const mesh = go.getComponent(MeshRenderer);
    assert.ok(mesh instanceof MeshRenderer);

    assert.deepEqual(mesh.getBaseColor(), [0.1, 0.2, 0.3, 1.0]);
    mesh.setBaseColor(1, 0, 0, 1);
    mesh.setMetallic(0.9);
    mesh.setRoughness(0.2);
    mesh.setEmissive(0.5, 1, 0.2, 5);
    mesh.setAlphaCutoff(0.4);
    mesh.setUvTransform(4, 4, 0, 0.5);
    mesh.setFloat("_Dissolve", 0.35);
    mesh.setColor("_Glow", 1, 2, 3, 1);
    mesh.setVec4("_Params", 1, 2, 3, 4);
    mesh.clearPropertyBlock();

    assert.equal(calls.length, 11);
    assert.equal(calls[0][1], "getMaterialBaseColor");
    assert.equal(calls[10][1], "clearMaterialPropertyBlock");

    attached.delete("MeshRenderer");
    assert.throws(() => mesh.setMetallic(0.5), /MeshRenderer no longer exists/);
});
