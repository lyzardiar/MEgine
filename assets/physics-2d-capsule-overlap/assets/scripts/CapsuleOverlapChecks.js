const all = { includeSensors: true };
const single = { kind: "single" };
const chunk = (x, y) => ({ kind: "chunk", x, y });
const sameEntity = (a, b) => a != null && b != null && a.lo === b.lo && a.hi === b.hi;
const matchesSlot = (a, b) => a.kind === b.kind && a.x === b.x && a.y === b.y;

function sample(ctx, step, originalR) {
    const rows = [];
    const check = (label, expected, { api = ctx, center = [0, 0], size = [4, 2], axis = "horizontal", angle = 0, options } = {}) => {
        const hits = api.overlapCapsule2D(center, size, axis, angle, options);
        if (!Array.isArray(hits) || !Object.isFrozen(hits) || hits.length !== expected.length) {
            throw Error(label + ": expected " + expected.length + " frozen hits, got " + JSON.stringify(hits));
        }
        const observed = hits.map((hit, index) => {
            const entry = expected[index];
            const [name, slot = single, sensor = name === "S"] = typeof entry === "string" ? [entry] : entry;
            if (!sameEntity(hit.entity, ctx.findEntityByName(name)) || !matchesSlot(hit.slot, slot)
                || hit.isSensor !== sensor || ![hit, hit.entity, hit.slot].every(Object.isFrozen)) {
                throw Error(label + ": expected " + name + "/" + JSON.stringify(slot) + ", got " + JSON.stringify(hit));
            }
            if (step > 0 && sameEntity(hit.entity, originalR)) throw Error(label + ": stale R");
            return { entity: name, slot: hit.slot, isSensor: hit.isSensor };
        });
        rows.push({ label, hits: observed });
    };
    if (step === 0) {
        check("OCP-01/default", ["R", "T", "M"]);
        check("OCP-01/repeat", ["R", "T", "M"], { api: ME });
        check("OCP-02/all", ["R", "S", "T", "M"], { options: all });
        check("OCP-02/bit31", ["R"], { options: { ...all, layerMask: 2 ** 31 } });
        check("OCP-02/bit0", ["T", "M"], { options: { layerMask: 1 } });
        check("OCP-02/sensors", ["S"], { options: { ...all, layerMask: 1, includeSolids: false } });
        check("OCP-02/exclude-M", ["R", "S", "T"], { options: { ...all, excludeEntity: ctx.findEntityByName("M") } });
        check("OCP-02/zero-mask", [], { options: { ...all, layerMask: 0 } });
        check("OCP-02/neither", [], { options: { includeSolids: false } });
        for (const angle of [90, 450, -270]) check("OCP-03/horizontal-" + angle, ["U", "T", "M"], { angle });
        check("OCP-03/vertical", ["U", "T", "M"], { axis: "vertical", size: [2, 4] });
        check("OCP-03/positive", ["D", "T", "M"], { angle: 45 });
        check("OCP-03/negative", ["T", "M"], { angle: -45 });
        for (const axis of ["horizontal", "vertical"]) {
            for (const angle of [0, 33]) check("OCP-04/" + axis + "-" + angle, ["S", "T", "M"], { axis, angle, size: [2, 2], options: all });
        }
        const invalid = [
            ["center-nan", { center: [NaN, 0] }], ["center-infinity", { center: [0, Infinity] }],
            ["width-infinity", { size: [Infinity, 2] }], ["height-nan", { size: [4, NaN] }],
            ["width-zero", { size: [0, 2] }], ["height-negative", { size: [4, -1] }],
            ["horizontal-short", { size: [2, 4] }], ["vertical-short", { axis: "vertical" }],
            ["radius-underflow", { size: [4, 2 ** -149] }], ["angle-nan", { angle: NaN }],
            ["angle-infinity", { angle: -Infinity }], ["axis", { axis: "diagonal" }],
            ["mask-negative", { options: { layerMask: -1 } }],
        ];
        for (const [label, input] of invalid) check("OCP-07/" + label, [], input);
        check("OCP-07/recovery", ["R", "T", "M"]);
    } else {
        const center = [0, 10];
        check("OCP-05/all", ["B", ["B", chunk(-1, 0), true], ["B", chunk(0, -1), true], "E"], { center, options: all });
        check("OCP-05/solids", ["B", "E"], { center });
        check("OCP-05/exclude-B", ["E"], { center, options: { ...all, excludeEntity: ctx.findEntityByName("B") } });
    }
    check("OCP-06/publication", step === 0 ? ["R", "T", "M"] : step === 1 ? ["T", "M"] : ["R2", "T", "M"]);
    ctx.log.info("capsule-overlap-2d " + JSON.stringify({ step, samples: rows }));
}

export default {
    onAwake(ctx) {
        this.originalR = ctx.findEntityByName("R");
        this.step = 0;
        sample(ctx, this.step, this.originalR);
    },
    onFixedUpdate() { ++this.step; },
    onUpdate(ctx) { sample(ctx, this.step, this.originalR); },
};
