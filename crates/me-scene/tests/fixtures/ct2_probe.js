let fixed = 0;
let saved, retired, previousContext;
let replayPair = false;

export function expectEmpty(result) {
    if (!Array.isArray(result) || result.length !== 0 || !Object.isFrozen(result)) throw Error("CT2 expected frozen empty array");
}

function sameEntity(a, b) { return a.lo === b.lo && a.hi === b.hi; }

export function expectCircle(result, own, other, nx) {
    if (result.length !== 1) throw Error("CT2 expected one circle contact");
    const hit = result[0];
    if (!sameEntity(hit.selfEntity, own) || !sameEntity(hit.otherEntity, other) || hit.selfSlot.kind !== "single" || hit.otherSlot.kind !== "single" ||
        ![...hit.point, ...hit.normal, hit.separation].every(Number.isFinite) ||
        Math.abs(hit.point[0] - 0.875) > 1e-4 || !Object.is(hit.point[1], 0) || Math.abs(hit.normal[0] - nx) > 1e-5 || !Object.is(hit.normal[1], 0) ||
        Math.abs(hit.separation + 0.25) > 1e-4 || ![result, hit, hit.selfEntity, hit.selfSlot, hit.otherEntity, hit.otherSlot, hit.point, hit.normal].every(Object.isFrozen)) {
        throw Error("CT2 wrong circle contact " + JSON.stringify(result));
    }
}

function samplePair(ctx, count) {
    const a = ctx.entity;
    const b = ctx.findEntityByName("B");
    const [sample, step, touching] = [
        ["f1", 1, true], ["ignore-zero", 1, true], ["f2", 2, false], ["restore-zero", 2, false], ["f3", 3, true],
    ][count - 4];
    if (fixed !== step) throw Error("CT2-10 unexpected fixed step " + fixed);
    const ids = ["9007199254740993", "9007199254740995"];
    const results = {};
    for (const [name, api] of [["ctx", ctx], ["ME", ME]]) {
        const forward = api.getContacts2D(a, { layerMask: 0x80000000 });
        const reverse = api.getContacts2D(b, { layerMask: 1 });
        if (touching) {
            expectCircle(forward, a, b, 1);
            expectCircle(reverse, b, a, -1);
            const [left, right] = [forward[0], reverse[0]];
            if (!left.point.every((value, i) => value === right.point[i]) || !left.normal.every((value, i) => value === -right.normal[i]) ||
                left.separation !== right.separation) throw Error("CT2-10 asymmetric circle contacts");
        } else {
            expectEmpty(forward);
            expectEmpty(reverse);
        }
        results[name] = [forward, reverse].map((points, i) => points.map(hit => ({ ...hit, selfEntity: ids[i], otherEntity: ids[1 - i] })));
    }
    if (count === 4 || count === 6) {
        const first = ctx.getColliderRef2D(a);
        const second = ME.getColliderRef2D(b);
        const queued = count === 4 ? ctx.ignoreCollision2D(first, second) : ME.ignoreCollision2D(second, first, false);
        if (!queued) throw Error("CT2-10 pair request rejected at " + sample);
    }
    ctx.log.info("CT2-10 " + JSON.stringify({ sample, fixed_step: fixed, ids, frozen: true, results }));
}

export default {
    onFixedUpdate(ctx) {
        if (replayPair) {
            fixed++;
            return;
        }
        const b = ctx.findEntityByName("B");
        for (const api of [ctx, ME]) {
            const points = api.getContacts2D(ctx.entity);
            if (fixed < 2) expectEmpty(points);
            else expectCircle(points, ctx.entity, b, 1);
        }
        ctx.log.info("CT2 fixed " + fixed + (fixed < 2 ? " empty" : " contact"));
        fixed++;
    },

    onUpdate(ctx) {
        if (replayPair || fixed !== 3) return;
        for (const api of [ctx, ME]) expectEmpty(api.getContacts2D(ctx.entity));
        ctx.log.info("CT2 frame 3 empty");
    },

    onCanvasClick(ctx, count) {
        if (count >= 4 && count <= 8) {
            replayPair = true;
            samplePair(ctx, count);
            return;
        }
        const a = ctx.entity;
        if (count === 3) {
            for (const api of [ctx, ME]) expectEmpty(api.getContacts2D(a));
        } else if (count === 2) {
            let expired = false;
            try { previousContext.getContacts2D(a); } catch (error) { expired = error instanceof TypeError; }
            if (!expired) throw Error("CT2 expired context allowed contact queries");
            for (const api of [ctx, ME]) {
                expectEmpty(api.getContacts2D(a));
                expectEmpty(api.getContacts2D(retired));
                expectCircle(saved, a, retired, 1);
            }
        } else {
            previousContext = ctx;
            retired = ctx.findEntityByName("B");
            for (const api of [ctx, ME]) {
                expectEmpty(api.getContacts2D());
                expectEmpty(api.getContacts2D({}));
                for (const invalid of [null, [], () => {}, 1, { layerMask: -1 }, { layerMask: 4294967296 }, { otherEntity: null },
                    { selfSlot: { kind: "unknown" } }, { selfSlot: { kind: "chunk", x: 0.5, y: 0 } }]) {
                    expectEmpty(api.getContacts2D(a, invalid));
                }
                expectEmpty(api.getContacts2D(a, { layerMask: 0 }));
                expectEmpty(api.getContacts2D(a, { selfSlot: { kind: "chunk", x: -1, y: 0 } }));
                expectCircle(api.getContacts2D(retired, { layerMask: 1 }), retired, a, -1);
                saved = api.getContacts2D(a, { otherEntity: retired, selfSlot: { kind: "single" }, layerMask: 0x80000000, ignored: true });
                expectCircle(saved, a, retired, 1);
                expectCircle(api.getContacts2D(a, { layerMask: undefined, otherEntity: undefined, selfSlot: undefined }), a, retired, 1);
            }
        }
        ctx.log.info("CT2 click " + count + (count === 1 ? " contact" : " empty"));
    },
};
