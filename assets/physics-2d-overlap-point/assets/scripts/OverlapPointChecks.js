const samples = {
    "shape": [
        ["OP2-01", "box-in", [0, 16], null],
        ["OP2-01", "box-edge", [2, 16], null],
        ["OP2-01", "box-corner", [2, 17], null],
        ["OP2-01", "box-out", [2.0009765625, 16], null],
        ["OP2-01", "circle-in", [8.5, 16], null],
        ["OP2-01", "circle-edge", [9, 16], null],
        ["OP2-01", "circle-out", [9.0009765625, 16], null],
        ["OP2-01", "circle-aabb", [9, 17], null],
        ["OP2-01", "capsule-side", [16, 16.5], null],
        ["OP2-01", "capsule-cap", [17.5, 16], null],
        ["OP2-01", "capsule-out", [17.5009765625, 16], null],
        ["OP2-01", "capsule-aabb", [17.5, 16.5], null]
    ],
    "vertical": [
        ["OP2-01", "capsule-y", [16, 17.5], null]
    ],
    "rotation": [
        ["OP2-02", "rot-in", [28, 6.5], null],
        ["OP2-02", "rot-out", [29.5, 5], null],
        ["OP2-02", "offset-out", [28, 2.75], null]
    ],
    "region": [
        ["OP2-03", "poly-in", [0.5, 34], null],
        ["OP2-03", "poly-edge", [1, 34], null],
        ["OP2-03", "poly-vertex", [1, 33], null],
        ["OP2-03", "poly-gap", [2, 34], null],
        ["OP2-03", "ring-fill", [8.5, 34], null],
        ["OP2-03", "ring-wall", [9, 34], null],
        ["OP2-03", "ring-hole", [10, 34], null],
        ["OP2-03", "ring-out", [12.0009765625, 34], null]
    ],
    "edge": [
        ["OP2-04", "edge-line", [1, 0], null],
        ["OP2-04", "edge-close", [1, 3.814697265625e-06], null],
        ["OP2-04", "edge-limit", [1, 1e-05], null],
        ["OP2-04", "edge-far", [1, 1.52587890625e-05], null],
        ["OP2-04", "edge-tip", [2.0000038146972656, 0], null],
        ["OP2-04", "edge-extension", [2.0000152587890625, 0], null]
    ],
    "filter": [
        ["OP2-05", "default", [0, 48], null],
        ["OP2-05", "all", [0, 48], {"includeSensors": true}],
        ["OP2-05", "high-bit", [0, 48], {"includeSensors": true, "layerMask": 2147483648}],
        ["OP2-05", "layer-zero", [0, 48], {"includeSensors": true, "layerMask": 1}],
        ["OP2-05", "sensor-only", [0, 48], {"includeSensors": true, "includeSolids": false}],
        ["OP2-05", "zero-mask", [0, 48], {"layerMask": 0}],
        ["OP2-05", "no-types", [0, 48], {"includeSolids": false}],
        ["OP2-05", "self", [0, 48], {"excludeSelf": true}],
        ["OP2-05", "explicit", [0, 48], {"excludeEntity": "H31"}],
        ["OP2-05", "same", [0, 48], {"excludeSelf": true, "excludeEntity": "S"}],
        ["OP2-05", "conflict", [0, 48], {"excludeSelf": true, "excludeEntity": "H31"}]
    ],
    "order": [
        ["OP2-06", "ordered", [0, 64], null],
        ["OP2-06", "repeat", [0, 64], null]
    ],
    "reverse": [
        ["OP2-06", "reverse", [0, 64], null]
    ],
    "chunks": [
        ["OP2-07", "chunk-seam", [0, 80], null],
        ["OP2-07", "chunk-left", [-0.5, 80], null],
        ["OP2-07", "chunk-right", [0.5, 80], null],
        ["OP2-07", "chunk-excluded", [0, 80], {"excludeEntity": "D"}]
    ],
    "invalid": [
        ["OP2-08", "missing-point", [0, 96], {"invalid": "missing-point"}],
        ["OP2-08", "null-point", [0, 96], {"invalid": "null-point"}],
        ["OP2-08", "short", [0, 96], {"invalid": "short"}],
        ["OP2-08", "long", [0, 96], {"invalid": "long"}],
        ["OP2-08", "hole", [0, 96], {"invalid": "hole"}],
        ["OP2-08", "string", [0, 96], {"invalid": "string"}],
        ["OP2-08", "nan", [0, 96], {"invalid": "nan"}],
        ["OP2-08", "inf", [0, 96], {"invalid": "inf"}],
        ["OP2-08", "f32-overflow", [0, 96], {"invalid": "f32-overflow"}],
        ["OP2-08", "null-options", [0, 96], {"invalid": "null-options"}],
        ["OP2-08", "array-options", [0, 96], {"invalid": "array-options"}],
        ["OP2-08", "function-options", [0, 96], {"invalid": "function-options"}],
        ["OP2-08", "negative-mask", [0, 96], {"invalid": "negative-mask"}],
        ["OP2-08", "fraction-mask", [0, 96], {"invalid": "fraction-mask"}],
        ["OP2-08", "overflow-mask", [0, 96], {"invalid": "overflow-mask"}],
        ["OP2-08", "bad-bool", [0, 96], {"invalid": "bad-bool"}],
        ["OP2-08", "bad-ref", [0, 96], {"invalid": "bad-ref"}],
        ["OP2-08", "recover", [0, 96], null]
    ],
    "no-world": [
        ["OP2-08", "no-world", [0, 0], null]
    ],
    "initial": [
        ["OP2-09", "initial", [0, 112], null]
    ],
    "unpublished-old": [
        ["OP2-09", "unpublished-old", [0, 112], null]
    ],
    "unpublished-new": [
        ["OP2-09", "unpublished-new", [4, 112], null]
    ],
    "published-old": [
        ["OP2-09", "published-old", [0, 112], null]
    ],
    "published-new": [
        ["OP2-09", "published-new", [4, 112], null]
    ],
    "replacement": [
        ["OP2-09", "replacement", [4, 112], {"excludeEntity": "oldQ"}]
    ],
    "fixed": [
        ["OP2-09", "fixed", [4, 112], null]
    ]
};

function invalidArgs(label, point) {
    return {
        "missing-point": [], "null-point": [null], "short": [[0]], "long": [[0, 0, 0]],
        "hole": [[, 0]], "string": [["0", 0]], "nan": [[NaN, 0]], "inf": [[0, Infinity]], "f32-overflow": [[1e40, 0]],
        "null-options": [point, null], "array-options": [point, []], "function-options": [point, () => ({})],
        "negative-mask": [point, {layerMask: -1}], "fraction-mask": [point, {layerMask: 0.5}],
        "overflow-mask": [point, {layerMask: 4294967296}], "bad-bool": [point, {includeSensors: 1}],
        "bad-ref": [point, {excludeEntity: {lo: 0.5, hi: 0}}],
    }[label];
}

export default {
    onUpdate(ctx) {
        for (const [stage, rows] of Object.entries(samples)) {
            if (!ctx.findEntityByName("OP2 " + stage)) continue;
            if (stage === "shape") this.expiredContext = ctx;
            if (stage === "vertical") {
                let rejected = false;
                try { this.expiredContext.overlapPoint2D([16, 16]); }
                catch (error) { rejected = error instanceof TypeError && error.message.includes("active callback"); }
                if (!rejected) throw Error("Expired ctx accessed the active callback");
                delete this.expiredContext;
            }
            if (stage === "initial") this.oldQ = ctx.findEntityByName("Q");
            const results = [];
            for (const [id, label, point, options] of rows) {
                if (label === "edge-limit") point[1] = Math.fround(point[1]);
                const args = options?.invalid ? invalidArgs(label, point) : [point, options ? {...options} : undefined];
                if (options?.excludeEntity) {
                    const ref = options.excludeEntity === "oldQ" ? this.oldQ : ctx.findEntityByName(options.excludeEntity);
                    if (!ref) throw Error("missing fixture entity " + options.excludeEntity);
                    args[1].excludeEntity = ref;
                }
                const scoped = ctx.overlapPoint2D(...args);
                const global = ME.overlapPoint2D(...args);
                const frozen = [scoped, global].every(hits => Object.isFrozen(hits) && hits.every(Object.isFrozen));
                results.push({id, label, ctx: scoped, me: global, frozen});
            }
            ctx.log.info("overlap-point-2d " + JSON.stringify(results));
            return;
        }
    },
};
