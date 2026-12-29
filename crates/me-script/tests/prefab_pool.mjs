import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const sdk = ["behaviour_sdk.js", "sdk_pool.js"].map(file => readFileSync(new URL("../src/" + file, import.meta.url), "utf8")).join("\n");
const { PrefabPool } = await import("data:text/javascript;base64," + Buffer.from(sdk).toString("base64"));
const handle = (lo, world = "1") => Object.freeze(Object.defineProperty({ lo, hi: 0 }, "__meWorld", { value: world }));

function fixture() {
    const sent = [], results = new Map(), nodes = new Map(), destroyed = [];
    const ctx = {
        entity: handle(0), slotId: 1, time: { frame: 0 },
        instantiatePrefab(path, options) { return { ok: true, requestId: sent.push({ path, options }) }; },
        getPrefabSpawnResult(id) { return results.get(id) ?? null; },
        getNodeInfo(entity) { return nodes.get(entity.lo) ?? null; },
        setActive(entity, active) {
            assert.equal(entity.__meWorld, "1");
            nodes.get(entity.lo).active = active;
        },
        destroyEntity(entity) {
            if (!nodes.delete(entity.lo)) return { ok: false, reason: "TargetMissing" };
            destroyed.push(entity.lo);
            return { ok: true };
        },
    };
    function publish(id, active = false) {
        nodes.set(id, { active });
        results.set(id, { ok: true, entity: handle(id) });
    }
    return { ctx, sent, results, nodes, destroyed, publish };
}

test("warm budgets, pending receipts and round reset are independent of checkout order", () => {
    const { ctx, sent, nodes, publish } = fixture();
    const offset = [1, 2, 3];
    const pool = new PrefabPool({ path: "Drone.prefab.ron", guid: null }, 2, { offset, parent: ctx.entity });
    offset[0] = 7;
    assert.equal(pool.warm(ctx, 1), false);
    assert.equal(pool.pending, 1);
    assert.deepEqual(sent[0], { path: "Drone.prefab.ron", options: { offset: [1, 2, 3], parent: ctx.entity } });
    pool.warm(ctx);
    assert.equal(pool.acquire(ctx), null);
    publish(2, true);
    assert.equal(pool.warm(ctx, 0), false);
    assert.equal(nodes.get(2).active, false);
    const b = pool.acquire(ctx);
    assert.equal(nodes.get(2).active, true);
    publish(1);
    assert.equal(pool.warm({ ...ctx, entity: handle(0) }), true);
    const a = pool.acquire(ctx);
    assert.equal(pool.ready, true);
    assert.equal(pool.activeCount, 2);
    assert.equal(pool.available, 0);
    assert.equal(pool.acquire(ctx), null);
    assert.equal(pool.release(ctx, { ...b }), false);
    assert.equal(pool.release(ctx, b), true);
    assert.equal(pool.release(ctx, b), false);
    const c = pool.acquire(ctx);
    assert.notEqual(c, b);
    assert.equal(c.lo, b.lo);
    assert.equal(Object.isFrozen(c), true);
    assert.deepEqual(Object.keys(c), ["lo", "hi"]);
    assert.equal(pool.release(ctx, b), false);
    pool.reset(ctx);
    assert.equal(pool.release(ctx, a), false);
    assert.equal(pool.activeCount, 0);
    assert.equal(pool.available, 2);
    assert.equal(sent.length, 2);
    assert.ok([...nodes.values()].every(node => !node.active));
});

test("dispose drains late receipts and retries throttled destruction exactly once", () => {
    const { ctx, publish, destroyed, nodes } = fixture();
    const pool = new PrefabPool("Drone.prefab.ron", 3);
    pool.warm(ctx);
    publish(1); publish(2);
    pool.warm(ctx);
    pool.acquire(ctx);
    nodes.delete(1);
    const blocked = { ...ctx, destroyEntity: () => ({ ok: false, reason: "QueueFull" }) };
    assert.equal(pool.dispose(blocked), false);
    assert.equal(pool.error, "QueueFull");
    assert.equal(pool.activeCount, 0);
    assert.equal(pool.available, 0);
    assert.equal(pool.acquire(ctx), null);
    assert.equal(pool.warm(ctx), false);
    assert.equal(pool.dispose(ctx), false);
    publish(3);
    assert.equal(pool.dispose(ctx), true);
    assert.equal(pool.dispose(ctx), true);
    assert.deepEqual(destroyed, [2, 3]);
});

test("invalid sources, ownership, unsupported hosts and a failed receipt never produce loans", () => {
    const { ctx, results, sent } = fixture();
    for (const size of [0, -1, 1.5, 1025, Infinity]) assert.throws(() => new PrefabPool("p", size), RangeError);
    assert.throws(() => new PrefabPool("", 1), TypeError);
    const pool = new PrefabPool("p", 1);
    assert.throws(() => pool.warm(ctx, -1), RangeError);
    assert.equal(pool.warm({ ...ctx, instantiatePrefab: () => ({ ok: false, reason: "UnsupportedHost" }) }), false);
    assert.equal(pool.error, "UnsupportedHost");
    for (const other of [{ entity: handle(0, "2") }, { slotId: 2 }, { entity: handle(1) }]) {
        assert.throws(() => pool.dispose({ ...ctx, ...other }), /another script slot/);
    }
    pool.warm(ctx);
    results.set(1, { ok: false, reason: "ParentMissing" });
    assert.equal(pool.warm(ctx), false);
    assert.equal(pool.pending, 0);
    assert.equal(pool.error, "ParentMissing");
    assert.equal(sent.length, 1);
    pool.warm(ctx);
    ctx.time.frame += 120;
    assert.equal(pool.warm(ctx), false);
    assert.equal(pool.error, "SpawnResultExpired");
    assert.equal(pool.pending, 0);
    assert.equal(pool.acquire(ctx), null);
});

test("external destruction, callbacks that throw and reentrancy do not duplicate loans", () => {
    const { ctx, publish, nodes } = fixture();
    const pool = new PrefabPool("p", 1);
    pool.warm(ctx);
    publish(1);
    pool.warm(ctx);
    assert.throws(() => pool.acquire({ ...ctx, setActive() { pool.reset(ctx); } }), /Reentrant/);
    assert.equal(pool.available, 1);
    const loan = pool.acquire(ctx);
    assert.throws(() => pool.release({ ...ctx, setActive() { throw Error("denied"); } }, loan), /denied/);
    assert.equal(pool.activeCount, 1);
    nodes.delete(1);
    assert.equal(pool.release(ctx, loan), false);
    assert.equal(pool.ready, false);
    pool.warm(ctx);
    publish(2);
    pool.warm(ctx);
    nodes.delete(2);
    assert.equal(pool.acquire(ctx), null);
    assert.equal(pool.ready, false);
});
