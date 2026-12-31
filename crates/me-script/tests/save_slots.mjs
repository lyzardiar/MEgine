import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const factory = (0, eval)(readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8"));

function createHarness() {
    const calls = [];
    const records = new Map();
    const api = factory((token, op, a, b) => {
        calls.push([token, op, a, b]);
        if (op === "saveSlot.save") {
            const thumb = b.thumbnail ? new Uint8Array(b.thumbnail) : null;
            const meta = {
                slot: a,
                updatedAt: 1735600000000 + records.size,
                schemaVersion: b.schemaVersion,
                appVersion: b.appVersion,
                sizeBytes: Buffer.byteLength(b.data, "utf8"),
                hasThumbnail: thumb !== null && thumb.length > 0,
                thumbnailBytes: thumb ? thumb.length : 0,
                thumbnail: null,
                checksum: "0".repeat(64),
                recoveredFromBackup: false,
            };
            records.set(a, { dataJson: b.data, meta, thumbnail: thumb });
            return { ok: true, meta: { ...meta } };
        }
        if (op === "saveSlot.load") {
            const row = records.get(a);
            if (!row) return { ok: false, error: { code: "notFound", message: "Save slot not found" } };
            return {
                ok: true,
                dataJson: row.dataJson,
                meta: { ...row.meta, thumbnail: b && row.thumbnail ? new Uint8Array(row.thumbnail) : null },
            };
        }
        if (op === "saveSlot.list") {
            return [...records.values()].map(row => ({
                ...row.meta,
                thumbnail: a && row.thumbnail ? new Uint8Array(row.thumbnail) : null,
            }));
        }
        if (op === "saveSlot.delete") {
            return { ok: true, deleted: records.delete(a) };
        }
        throw new Error(`unexpected op: ${op}`);
    }, undefined, false);
    return { api, calls, ctx: api.context(5, { lo: 1, hi: 0 }, 1, { frame: 1 }) };
}

test("save slots round-trip metadata with thumbnail bytes off by default", () => {
    const { ctx, calls } = createHarness();
    const thumb = new Uint8Array([1, 2, 3, 4]);
    const saved = ctx.storage.slots.save("slot-1", { hp: 90, title: "冰原" }, { schemaVersion: 1, appVersion: "1.0.0", thumbnail: thumb });
    assert.equal(saved.ok, true);
    assert.ok(Object.isFrozen(saved));
    assert.ok(Object.isFrozen(saved.meta));
    assert.equal(saved.meta.hasThumbnail, true);
    assert.equal(saved.meta.thumbnailBytes, 4);
    assert.equal(saved.meta.thumbnail, null);

    // Mutating caller's buffer must not affect the copied payload sent to the host.
    thumb[0] = 255;
    assert.equal(calls[0][3].thumbnail[0], 1);

    const listedDefault = ctx.storage.slots.list();
    assert.ok(Object.isFrozen(listedDefault));
    assert.equal(listedDefault[0].thumbnail, null);

    const listedWithThumb = ctx.storage.slots.list({ includeThumbnail: true });
    assert.deepEqual([...listedWithThumb[0].thumbnail], [1, 2, 3, 4]);

    const loaded = ctx.storage.slots.load("slot-1");
    assert.equal(loaded.ok, true);
    assert.equal(loaded.migrated, false);
    assert.equal(loaded.meta.thumbnail, null);
    assert.deepEqual(loaded.data, { hp: 90, title: "冰原" });

    const del = ctx.storage.slots.delete("slot-1");
    assert.deepEqual(del, { ok: true, deleted: true });
});

test("save rejects non-JSON data, circular objects, non-finite numbers, and oversized thumbnails", () => {
    const { ctx, calls } = createHarness();
    const circular = {};
    circular.self = circular;
    for (const bad of [undefined, () => {}, Symbol("x"), 1n, NaN, Infinity, { a: undefined }, circular, new Date()]) {
        const res = ctx.storage.slots.save("bad", bad);
        assert.equal(res.ok, false);
        assert.equal(res.error.code, "invalidData");
        assert.ok(Object.isFrozen(res.error));
    }
    const bigThumb = ctx.storage.slots.save("bad-thumb", { ok: true }, { thumbnail: new Uint8Array(256 * 1024 + 1) });
    assert.equal(bigThumb.ok, false);
    assert.equal(bigThumb.error.code, "tooLarge");
    const badVersion = ctx.storage.slots.save("bad-ver", { ok: true }, { schemaVersion: -1 });
    assert.equal(badVersion.ok, false);
    assert.equal(badVersion.error.code, "invalidData");
    assert.equal(calls.length, 0);
});

test("load runs synchronous migration hook and rejects async/Promise/downgrade cases", async () => {
    const { ctx } = createHarness();
    ctx.storage.slots.save("m1", { hp: 40 }, { schemaVersion: 1 });

    const missingHook = ctx.storage.slots.load("m1", { targetVersion: 2 });
    assert.equal(missingHook.ok, false);
    assert.equal(missingHook.error.code, "migrationFailed");

    const asyncHook = ctx.storage.slots.load("m1", { targetVersion: 2, migrate: async d => d });
    assert.equal(asyncHook.ok, false);
    assert.equal(asyncHook.error.code, "migrationFailed");

    const promiseHook = ctx.storage.slots.load("m1", {
        targetVersion: 2,
        migrate: () => Promise.reject(new Error("swallowed")),
    });
    assert.equal(promiseHook.ok, false);
    assert.equal(promiseHook.error.code, "migrationFailed");

    const throwingHook = ctx.storage.slots.load("m1", {
        targetVersion: 2,
        migrate() { throw new Error("boom"); },
    });
    assert.equal(throwingHook.ok, false);
    assert.equal(throwingHook.error.code, "migrationFailed");
    assert.match(throwingHook.error.message, /boom/);

    const ok = ctx.storage.slots.load("m1", {
        targetVersion: 3,
        migrate(data, from, to, meta) {
            assert.equal(from, 1);
            assert.equal(to, 3);
            assert.ok(Object.isFrozen(meta));
            return { ...data, maxHp: 100 };
        },
    });
    assert.equal(ok.ok, true);
    assert.equal(ok.migrated, true);
    assert.equal(ok.fromVersion, 1);
    assert.equal(ok.meta.schemaVersion, 3);
    assert.deepEqual(ok.data, { hp: 40, maxHp: 100 });

    const tooNew = ctx.storage.slots.load("m1", { targetVersion: 0 });
    assert.equal(tooNew.ok, false);
    assert.equal(tooNew.error.code, "versionTooNew");

    await new Promise(resolve => setImmediate(resolve));
});
