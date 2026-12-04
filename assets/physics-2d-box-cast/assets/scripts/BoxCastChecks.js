const size = [2, 1];
const direction = [2, 0];

function requireThat(condition, message) {
    if (!condition) throw Error(message);
}

function close(actual, expected, label) {
    requireThat(Math.abs(actual - expected) <= 1e-5, `${label}: expected ${expected}, got ${actual}`);
}

function expectHit(ctx, hit, entity, distance, center, normal = [-1, 0], isSensor = false) {
    requireThat(hit !== null, `missing hit on ${entity}`);
    const expected = ctx.findEntityByName(entity);
    requireThat(expected !== null && hit.entity.lo === expected.lo && hit.entity.hi === expected.hi, `wrong entity, expected ${entity}`);
    close(hit.distance, distance, `${entity} distance`);
    for (let axis = 0; axis < 2; ++axis) {
        close(hit.center[axis], center[axis], `${entity} center[${axis}]`);
        close(hit.normal[axis], normal[axis], `${entity} normal[${axis}]`);
    }
    requireThat(hit.isSensor === isSensor, `wrong sensor flag on ${entity}`);
    requireThat(Object.isFrozen(hit) && Object.isFrozen(hit.entity) && Object.isFrozen(hit.center) && Object.isFrozen(hit.normal), "hit must be read-only");
    return { entity, entity_handle: [hit.entity.lo, hit.entity.hi], distance: hit.distance, center: hit.center, normal: hit.normal, isSensor: hit.isSensor };
}

function runCase(ctx, id, run) {
    let payload;
    try {
        requireThat(ctx.time.frame === 0, `expected frame 0, got ${ctx.time.frame}`);
        payload = { id, passed: true, details: run() };
    } catch (error) {
        payload = { id, passed: false, details: String(error) };
    }
    ctx.log.info(`box-cast-2d ${JSON.stringify(payload)}`);
}

export default {
    onAwake(ctx) {
        runCase(ctx, "BC-01", () => [90, 0].map((angle, index) => {
            const distance = [4, 3.5][index];
            const cast = limit => ctx.boxCast2D([0, 0], size, angle, direction, limit);
            const hit = expectHit(ctx, cast(10), "Near wall", distance, [distance, 0]);
            const endpoint = expectHit(ctx, cast(distance), "Near wall", distance, [distance, 0]);
            requireThat(cast(distance - 1e-5) === null, "hit beyond maxDistance");
            return { angle, hit, endpoint, truncated: true };
        }));
        runCase(ctx, "BC-02", () => [10, 0].map(limit => {
            const origin = [0, 10];
            const hit = ME.boxCast2D(origin, size, 23, [3, 4], limit);
            return { limit, hit: expectHit(ctx, hit, "Initial overlap", 0, origin, [-0.6, -0.8]) };
        }));
        runCase(ctx, "BC-03", () => {
            const cast = options => ctx.boxCast2D([0, 20], [1, 1], 0, direction, 3, options);
            const nearest = expectHit(ctx, cast({ excludeEntity: ctx.findEntityByName("Within tolerance") }), "Absolute nearest", 1, [1, 20]);
            const winner = expectHit(ctx, cast(), "Within tolerance", 1.00000075, [1.00000075, 20]);
            const next = expectHit(ctx, cast({ excludeEntity: ctx.findEntityByName("Absolute nearest") }), "Outside tolerance", 1.0000015, [1.0000015, 20]);
            requireThat(winner.distance > nearest.distance && winner.distance - nearest.distance <= 1e-6 && next.distance - nearest.distance > 1e-6, "invalid tolerance chain");
            return { nearest, winner, next };
        });
        runCase(ctx, "BC-04", () => {
            const cast = options => ctx.boxCast2D([0, 30], [1, 1], 0, direction, 10, options);
            const own = expectHit(ctx, cast(), "Caster", 0, [0, 30]);
            const solid = expectHit(ctx, cast({ excludeSelf: true }), "Layer 31 wall", 4, [4, 30]);
            const withSensor = expectHit(ctx, cast({ excludeSelf: true, includeSensors: true, layerMask: 0x80000000 }), "Sensor", 2, [2, 30], [-1, 0], true);
            const sensorOnly = expectHit(ctx, cast({ includeSensors: true, includeSolids: false }), "Sensor", 2, [2, 30], [-1, 0], true);
            const layer31 = expectHit(ctx, cast({ layerMask: 0x80000000, excludeEntity: ctx.entity }), "Layer 31 wall", 4, [4, 30]);
            const layer2 = expectHit(ctx, cast({ layerMask: 4 }), "Layer 2 wall", 6, [6, 30]);
            requireThat(cast({ layerMask: 0, includeSensors: true }) === null, "empty layer mask matched");
            requireThat(cast({ includeSolids: false }) === null, "disabled solid and sensor filters matched");
            return { own, solid, withSensor, sensorOnly, layer31, layer2 };
        });
        runCase(ctx, "BC-05", () => {
            const calls = {
                originNaN: [[NaN, 0], size, 0, direction, 10],
                sizeInfinity: [[0, 0], [2, Infinity], 0, direction, 10],
                angleNaN: [[0, 0], size, NaN, direction, 10],
                directionInfinity: [[0, 0], size, 0, [Infinity, 0], 10],
                limitInfinity: [[0, 0], size, 0, direction, Infinity],
                zeroWidth: [[0, 0], [0, 1], 0, direction, 10],
                negativeHeight: [[0, 0], [2, -1], 0, direction, 10],
                nearZeroDirection: [[0, 0], size, 0, [1e-8, 0], 10],
                negativeLimit: [[0, 0], size, 0, direction, -1],
                miss: [[0, -10], size, 0, direction, 10],
                stationaryMiss: [[0, 0], size, 0, direction, 0],
            };
            return Object.keys(calls).map(label => {
                requireThat(ctx.boxCast2D(...calls[label]) === null, `${label} must return null`);
                return label;
            });
        });
    },
};
