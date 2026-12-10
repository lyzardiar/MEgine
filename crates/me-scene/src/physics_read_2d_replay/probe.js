import { expect as expectVelocity } from "./pv2.js";
import { expectCircle, expectEmpty } from "./ct2.js";

const refs = new Map();
const saved = new Map();
const initial = [8, 1.5, 0, 10, 21.5, 70 / 3];
const updated = [16, .75, 0, 10, 20.75, 113 / 3];
const resolve = (ctx, name) => name === null ? null : refs.get(name) ?? ctx.findEntityByName(name);
const same = (a, b) => a && b && a.lo === b.lo && a.hi === b.hi;
const frozen = value => !value || typeof value !== "object" ||
    Object.isFrozen(value) && Object.values(value).every(frozen);

function emit(ctx, row) { ctx.log.info("physics-read " + JSON.stringify(row)); }

function close(actual, expected, limit) {
    const error = Math.abs(actual - expected);
    if (typeof actual !== "number" || !(error <= limit)) throw Error(`expected ${expected}, got ${actual}, tolerance ${limit}`);
    return error;
}

function read(ctx, request) {
    const { id, sample, kind, checks } = request;
    const results = {};
    let maxError = 0;
    for (const [apiName, api] of [["ctx", ctx], ["ME", ME]]) {
        results[apiName] = checks.map(check => {
            const [target, expected, option] = check;
            const entity = resolve(ctx, target);
            if (kind === "pv") {
                const actual = [api.getBodyPointVelocity2D(entity, option[0]), api.getBodyRelativePointVelocity2D(entity, option[1])];
                for (const value of actual) {
                    expectVelocity(id, value, expected);
                    if (expected) value.forEach((v, i) => maxError = Math.max(maxError, close(v, expected[i], 1e-4)));
                }
                return actual;
            }
            if (kind === "mp") {
                const value = api.getBodyMassProperties2D(entity);
                if (expected === null) {
                    if (value !== null) throw Error("expected null mass properties");
                    return null;
                }
                if (!value || Object.keys(value).sort().join() !== "inertia,localCenterOfMass,mass,worldCenterOfMass" ||
                    value.localCenterOfMass.length !== 2 || value.worldCenterOfMass.length !== 2) throw Error("wrong mass properties shape");
                const actual = [value.mass, ...value.localCenterOfMass, ...value.worldCenterOfMass, value.inertia];
                actual.forEach((v, i) => maxError = Math.max(maxError, close(v, expected[i], i === 0 || i === 5 ? 1e-4 : 1e-5)));
                return actual;
            }
            const filter = option && { ...option };
            if (filter?.otherEntity) filter.otherEntity = resolve(ctx, filter.otherEntity);
            const values = filter ? api.getContacts2D(entity, filter) : api.getContacts2D(entity);
            if (!expected.length) expectEmpty(values);
            if (!Array.isArray(values) || !frozen(values) || values.length !== expected.length) throw Error("wrong contact count or mutability: " + JSON.stringify(values));
            return values.map((hit, i) => {
                const [other, selfId, otherId, point, normal, separation, selfSlot, otherSlot] = expected[i];
                if (!same(hit.selfEntity, entity) || !same(hit.otherEntity, resolve(ctx, other))) throw Error("wrong contact entity");
                if (values.length === 1 && separation === -.25 && point[0] === .875 && point[1] === 0 && normal[1] === 0) expectCircle(values, entity, resolve(ctx, other), normal[0]);
                const slot = value => value.kind === "single" ? "single" : value.kind === "chunk" ? [value.x, value.y] : value.kind;
                if (JSON.stringify(slot(hit.selfSlot)) !== JSON.stringify(selfSlot) || JSON.stringify(slot(hit.otherSlot)) !== JSON.stringify(otherSlot)) throw Error("wrong contact slot");
                for (const [actual, want, limit] of [[hit.point, point, 1e-4], [hit.normal, normal, 1e-5], [[hit.separation], [separation], 1e-4]]) {
                    if (!Array.isArray(actual) || actual.length !== want.length || actual.some(v => Object.is(v, -0))) throw Error("wrong contact numeric shape");
                    actual.forEach((v, j) => maxError = Math.max(maxError, close(v, want[j], limit)));
                }
                return { selfEntity: selfId, otherEntity: otherId, selfSlot: hit.selfSlot, otherSlot: hit.otherSlot, point: hit.point, normal: hit.normal, separation: hit.separation };
            });
        });
        if (id === "CT2-10" && results[apiName][0].length) {
            const [[a], [b]] = results[apiName];
            if (!a.point.every((value, i) => value === b.point[i]) || !a.normal.every((value, i) => value === -b.normal[i]) ||
                a.separation !== b.separation) throw Error("CT2-10 asymmetric circle contacts");
        }
    }
    emit(ctx, { id, sample, checks, results, max_error: maxError, ...(kind === "ct" ? { frozen: true } : {}) });
}

function contract(ctx, {id, target}) {
    const entity = resolve(ctx, target);
    for (const api of [ctx, ME]) {
        if (id === "PV2-10") {
            for (const name of ["getBodyPointVelocity2D", "getBodyRelativePointVelocity2D"]) {
                const query = api[name];
                const point = [0, 0];
                expectVelocity(id, query(point), [3, -4]);
                expectVelocity(id, query(ctx.entity, point), [3, -4]);
                expectVelocity(id, query(entity, point), [3, -4]);
                query(entity, point)[0] = 100;
                expectVelocity(id, query(entity, point), [3, -4]);
                for (const bad of [[], [0], [0, 0, 0], ["0", 0], [NaN, 0], [Infinity, 0], [Number.MAX_VALUE, 0], new Float32Array(2)]) expectVelocity(id, query(bad), null);
                for (const bad of [null, undefined, {}, {lo: "1", hi: 1}, {get lo() { throw Error("ref"); }}]) expectVelocity(id, query(bad, point), null);
                expectVelocity(id, query(), null);
                expectVelocity(id, query(ctx.entity, point, 0), null);
            }
        } else if (id === "MP2-07") {
            const value = api.getBodyMassProperties2D();
            value.mass = 0;
            value.localCenterOfMass[0] = -1;
            value.worldCenterOfMass[1] = -1;
            for (const args of [[], [undefined], [ctx.entity]]) {
                const { mass, localCenterOfMass, worldCenterOfMass, inertia } = api.getBodyMassProperties2D(...args);
                [mass, ...localCenterOfMass, ...worldCenterOfMass, inertia].forEach((v, i) => close(v, initial[i], i === 0 || i === 5 ? 1e-4 : 1e-5));
            }
            for (const args of [[null], [42], [{}], [{lo: -1, hi: 0}], [ctx.entity, undefined]]) {
                if (api.getBodyMassProperties2D(...args) !== null) throw Error("invalid mass target accepted");
            }
        } else {
            expectEmpty(api.getContacts2D());
            expectEmpty(api.getContacts2D({}));
            for (const filter of [null, [], 1, {layerMask: -1}, {layerMask: 4294967296}, {selfSlot: {kind: "invalid"}}, {selfSlot: {kind: "chunk", x: .5, y: 0}}]) {
                expectEmpty(api.getContacts2D(entity, filter));
            }
        }
    }
    emit(ctx, {id, sample: "input-contract", checked: ["ctx", "ME"]});
}

export default {
    onAwake(ctx) {
        emit(ctx, {id: "MP2-08", sample: "first-awake-raw", results: {
            ctx: ctx.getBodyMassProperties2D(), ME: ME.getBodyMassProperties2D()
        }});
        read(ctx, {id: "MP2-08", sample: "first-awake", kind: "mp", checks: [["Probe", initial]]});
        ctx.setText("MP2-08 density=3");
        read(ctx, {id: "MP2-08", sample: "awake-staged", kind: "mp", checks: [["Probe", initial]]});
    },
    onStart(ctx) {
        read(ctx, {id: "MP2-08", sample: "start", kind: "mp", checks: [["Probe", updated]]});
    },
    onFixedUpdate(ctx) {
        const value = ctx.getText();
        if (!value.startsWith("{")) return;
        const request = JSON.parse(value);
        if (request.hook === "fixed") read(ctx, request);
        if (request.before) read(ctx, request.before);
    },
    onTriggerEnter2D(ctx) {
        if (ctx.getText() === "mp4-update") read(ctx, {id: "MP2-04", sample: "enter", kind: "mp", checks: [["Probe", updated]]});
    },
    onUpdate(ctx) {
        const value = ctx.getText();
        if (value === "mp4-update") read(ctx, {id: "MP2-04", sample: "update", kind: "mp", checks: [["Probe", updated]]});
        if (value.startsWith("{")) {
            const { after } = JSON.parse(value);
            if (after) read(ctx, after);
        }
    },
    onCanvasClick(ctx) {
        const request = JSON.parse(ctx.getText());
        if (request.contract) contract(ctx, request);
        else if (request.remember) for (const name of request.remember) {
            const entity = ctx.findEntityByName(name);
            if (!entity) throw Error("missing reference " + name);
            refs.set(name, entity);
        } else if (request.forget) {
            for (const name of request.forget) refs.delete(name);
        } else if (request.pair) {
            const [a, b] = request.pair.map(name => ctx.getColliderRef2D(resolve(ctx, name)));
            if (!(request.restore ? ME.ignoreCollision2D(b, a, false) : ctx.ignoreCollision2D(a, b))) throw Error("pair command rejected");
        } else if (request.retain) {
            for (const name of request.retain) saved.set(name, ME.getContacts2D(resolve(ctx, name)));
        } else if (request.saved) {
            const [a, b] = request.saved.map(name => saved.get(name));
            expectCircle(a, resolve(ctx, request.saved[0]), resolve(ctx, request.saved[1]), 1);
            expectCircle(b, resolve(ctx, request.saved[1]), resolve(ctx, request.saved[0]), -1);
            emit(ctx, {id: "CT2-06", sample: "saved-f1", frozen: true});
        } else read(ctx, request);
    },
};
