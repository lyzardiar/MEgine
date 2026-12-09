const tolerance = 1e-5;
const tieOffset = 2 ** -20;
const baseline = { layerMask: 1 << 3 };
const filterOrigin = [0, 20];

function requireThat(condition, message) {
    if (!condition) throw Error(message);
}

function close(actual, expected, limit, label) {
    requireThat(Math.abs(actual - expected) <= limit, `${label}: expected ${expected}, got ${actual}`);
}

function observe(ctx, label, hit, entity, distance, {
    origin = [0, 0], normal = [-1, 0], isSensor = false, distanceTolerance = tolerance,
} = {}) {
    if (entity === undefined) {
        requireThat(hit === null, `${label}: expected no hit`);
        return { label, hit: null };
    }
    requireThat(hit != null, `${label}: missing hit on ${entity}`);
    const expected = ctx.findEntityByName(entity);
    requireThat(expected != null && hit.entity.lo === expected.lo && hit.entity.hi === expected.hi, `${label}: expected entity ${entity}`);
    requireThat(hit.isSensor === isSensor, `${label}: wrong sensor flag`);
    requireThat([hit, hit.entity, hit.center, hit.normal].every(Object.isFrozen), `${label}: hit must be read-only`);
    const spatialTolerance = distance === 0 ? 0 : tolerance;
    close(hit.distance, distance, distance === 0 ? 0 : distanceTolerance, `${label} distance`);
    close(hit.center[0], origin[0] + distance, spatialTolerance, `${label} center x`);
    close(hit.center[1], origin[1], spatialTolerance, `${label} center y`);
    close(hit.normal[0], normal[0], spatialTolerance, `${label} normal x`);
    close(hit.normal[1], normal[1], spatialTolerance, `${label} normal y`);
    close(Math.hypot(...hit.normal), 1, spatialTolerance, `${label} normal length`);
    return { label, hit: { entity, entity_handle: [hit.entity.lo, hit.entity.hi], distance: hit.distance, center: hit.center, normal: hit.normal, isSensor: hit.isSensor } };
}

function cast(api, { origin = [0, 0], size = [4, 2], axis = "horizontal", angle = 0, direction = [2, 0], limit = 10, options = baseline } = {}) {
    return api.capsuleCast2D(origin, size, axis, angle, direction, limit, options);
}

const cases = [
    (ctx) => [
        observe(ctx, "ctx-horizontal", cast(ctx), "Baseline A", 3.5),
        observe(ctx, "ctx-vertical", cast(ctx, { axis: "vertical", size: [2, 4] }), "Baseline A", 4.5),
        observe(ctx, "ctx-unit-direction", cast(ctx, { direction: [1, 0] }), "Baseline A", 3.5),
        observe(ctx, "ME-large-direction", cast(ME, { direction: [1e30, 0] }), "Baseline A", 3.5),
    ],
    (ctx) => [90, 45, 405].map(angle => {
        const distance = angle === 90 ? 4.5 : 6 - 1 / Math.sqrt(2) - Math.sqrt(7) / 2;
        const normal = angle === 90 ? [-1, 0] : [-Math.sqrt(7) / 3, Math.sqrt(2) / 3];
        return observe(ctx, `rotation-${angle}`, cast(ctx, { angle }), "Baseline A", distance, { normal });
    }),
    (ctx) => [
        ["overlap", 4, "Initial overlap A"], ["tangent", 5, "Initial tangent A"], ["gap", 6],
    ].flatMap(([label, layer, entity]) => [0, 10].map(limit => observe(
        ctx, `${label}-${limit}`, cast(ctx, { options: { layerMask: 1 << layer }, direction: [-2, 0], limit }), entity, 0, { normal: [1, 0] },
    ))),
    (ctx) => {
        const g = Math.fround(1.4999);
        const dx = Math.sqrt(2.25 - g * g);
        return [
            observe(ctx, "endpoint-grazing", cast(ctx, { options: { layerMask: 1 << 7 }, limit: 5 }), "Grazing exact A", 5, { normal: [0, -1] }),
            observe(ctx, "truncated", cast(ctx, { options: { layerMask: 1 << 7 }, limit: 4.9999 })),
            observe(ctx, "outside", cast(ctx, { options: { layerMask: 1 << 8 } })),
            observe(ctx, "inside", cast(ctx, { options: { layerMask: 1 << 9 }, limit: 5 }), "Grazing inside A", 5 - dx, { normal: [-dx / 1.5, -g / 1.5] }),
        ];
    },
    (ctx) => {
        const circle = ["horizontal", "vertical"].flatMap(axis => [0, 45].map(angle => observe(
            ctx, `circle-${axis}-${angle}`, cast(ctx, { size: [2, 2], axis, angle }), "Baseline A", 4.5,
        )));
        const invalid = [
            ["zero-width", { size: [0, 2] }], ["zero-height", { size: [4, 0] }],
            ["negative-width", { size: [-4, 2] }], ["negative-height", { size: [4, -2] }],
            ["horizontal-short-axis", { size: [2, 4] }], ["vertical-short-axis", { axis: "vertical" }],
            ["radius-underflow", { size: [4, 2 ** -149] }],
            ["zero-direction", { direction: [0, 0] }], ["short-direction", { direction: [1e-8, 0] }],
            ["negative-limit", { limit: -1 }],
            ["unknown-axis", { axis: "diagonal" }], ["wrong-axis-type", { axis: 0 }],
            ["wrong-vector-type", { origin: "0,0" }], ["wrong-vector-component-type", { direction: ["2", 0] }],
            ["wrong-angle-type", { angle: "0" }], ["wrong-limit-type", { limit: "10" }],
            ["conflicting-exclusions", { origin: filterOrigin, options: { includeSensors: true, excludeSelf: true, excludeEntity: ctx.findEntityByName("Filter solid B") } }],
        ].map(([label, input]) => observe(ctx, label, cast(ctx, input)));
        const nonfinite = [["nan", NaN], ["positive-infinity", Infinity], ["negative-infinity", -Infinity]].flatMap(([label, value]) => [
            ["origin-x", { origin: [value, 0] }], ["origin-y", { origin: [0, value] }],
            ["width", { size: [value, 2] }], ["height", { size: [4, value] }],
            ["angle", { angle: value }], ["direction-x", { direction: [value, 0] }],
            ["direction-y", { direction: [2, value] }], ["limit", { limit: value }],
        ].map(([parameter, input]) => observe(ctx, `${parameter}-${label}`, cast(ctx, input))));
        return [...circle, ...invalid, ...nonfinite,
            observe(ctx, "missing-axis", ctx.capsuleCast2D([0, 0], [4, 2], undefined, 0, [2, 0], 10, baseline)),
            observe(ctx, "short-call", ctx.capsuleCast2D([0, 0], [4, 2])),
            observe(ctx, "ME-miss", cast(ME, { origin: [0, -20] }))];
    },
    (ctx) => {
        const solid = (label, options) => observe(ctx, label, ctx.capsuleCast2D(filterOrigin, [4, 2], "horizontal", 0, [2, 0], 10, options),
            "Filter solid B", 5.5, { origin: filterOrigin });
        const sensor = (label, options) => observe(ctx, label, cast(ctx, { origin: filterOrigin, options }),
            "Filter sensor A", 3.5, { origin: filterOrigin, isSensor: true });
        const miss = (label, options) => observe(ctx, label, cast(ctx, { origin: filterOrigin, options }));
        return [
            solid("default"), sensor("include-sensors", { includeSensors: true }),
            sensor("sensor-only", { includeSensors: true, includeSolids: false }),
            solid("exclude-layer-2", { includeSensors: true, layerMask: 1 << 1 }),
            miss("zero-mask", { includeSensors: true, layerMask: 0 }),
            miss("both-disabled", { includeSensors: false, includeSolids: false }),
            solid("exclude-entity", { includeSensors: true, excludeEntity: ctx.entity }),
            solid("exclude-self", { includeSensors: true, excludeSelf: true }),
            solid("matching-exclusions", { includeSensors: true, excludeSelf: true, excludeEntity: ctx.entity }),
            miss("exclude-only-sensor", { includeSensors: true, includeSolids: false, excludeEntity: ctx.entity }),
        ];
    },
    (ctx) => {
        const inLayer = layer => cast(ctx, { options: { layerMask: 1 << layer } });
        return [
            observe(ctx, "equal-forward", inLayer(10), "Equal forward winner", 2),
            observe(ctx, "equal-reverse", inLayer(11), "Equal reverse winner", 2),
            observe(ctx, "global-tolerance-window", inLayer(12), "Tolerance B", 2 + tieOffset, { distanceTolerance: 2 ** -22 }),
            observe(ctx, "initial-tangent-tie", inLayer(13), "Tangent winner", 0),
            observe(ctx, "open-edge", inLayer(14), "Open edge", 4),
        ];
    },
    (ctx, step) => [observe(ctx, "kinematic-position", cast(ME, { options: { layerMask: 1 << 15 } }), "Moving A", 3.5 + step)],
];

function sample(ctx, phase, step) {
    cases.forEach((run, index) => {
        const id = `CC-0${index + 1}`;
        let payload;
        try {
            requireThat(phase !== "F0" || ctx.time.frame === 0, `expected frame 0, got ${ctx.time.frame}`);
            payload = { id, phase, step, passed: true, details: run(ctx, step) };
        } catch (error) {
            payload = { id, phase, step, passed: false, details: String(error) };
        }
        ctx.log.info(`capsule-cast-2d ${JSON.stringify(payload)}`);
    });
}

export default {
    onAwake(ctx) {
        this.fixedStep = 0;
        this.sampledStep = 0;
        sample(ctx, "F0", 0);
    },
    onFixedUpdate() { ++this.fixedStep; },
    onUpdate(ctx) {
        if (this.fixedStep > this.sampledStep && this.fixedStep <= 3) {
            this.sampledStep = this.fixedStep;
            sample(ctx, "fixed", this.fixedStep);
        }
    },
};
