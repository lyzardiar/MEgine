type Collision = {
    kind: string;
    entityA: EntityId;
    entityB: EntityId;
    normalAToB: readonly number[];
};

const prefix = "ANDROID_PHYSICS_3D";
let floor: EntityId | null = null;
let steps: number = 0;
let previousY: number = 2;
let stableSteps: number = 0;
let fell = false;
let contact = false;
let passed = false;

function require(condition: boolean, message: string): asserts condition {
    if (!condition) throw new Error(prefix + " FAIL " + message);
}

function sameEntity(a: EntityId, b: EntityId): boolean {
    return a.lo === b.lo && a.hi === b.hi;
}

function display(ctx: ScriptContext, name: string, value: string) {
    const label = ctx.findEntityByName(name);
    if (label !== null) ctx.setText(label, value);
}

export default {
    onEnable(ctx: ScriptContext) {
        floor = ctx.findEntityByName("FixtureFloor");
        const pose = ctx.getTransform();
        require(pose !== null && Math.abs(pose.position[1] - 2) < 0.001, "initial body y");
        const hit = ctx.raycast3D([1, 4, 0], [0, -2, 0], 10, { layerMask: 0x80000000 });
        require(floor !== null && hit !== null && sameEntity(hit.entity, floor), "floor ray entity");
        require(!hit.isSensor && Math.abs(hit.toi - 4) < 0.001 && Math.abs(hit.point[1]) < 0.001 && hit.normal[1] > 0.99, "floor ray geometry");
        const miss = ctx.raycast3D([1, 4, 0], [0, -2, 0], 10, { layerMask: 1 });
        require(miss === null, "floor ray layer filter");
        display(ctx, "RaycastReading", hit.toi.toFixed(2) + " m");
        ctx.log.info(prefix + " RAYCAST toi=" + hit.toi.toFixed(3));
    },

    onFixedUpdate(ctx: ScriptContext) {
        if (passed) return;
        const pose = ctx.getTransform();
        require(pose !== null, "body transform");
        const [x, y, z] = pose.position;
        steps += 1;
        if (!contact && !fell && y < 1.75 && y > 0.85) {
            fell = true;
            display(ctx, "GravityReading", "Detected");
            ctx.log.info(prefix + " GRAVITY from=2.000 to=" + y.toFixed(3));
        }
        if (contact && Math.abs(y - 0.5) < 0.03 && Math.abs(y - previousY) < 0.002) {
            stableSteps += 1;
        } else {
            stableSteps = 0;
        }
        previousY = y;
        if (stableSteps >= 10) {
            require(Math.abs(x) < 0.03 && Math.abs(z) < 0.03, "body drift");
            passed = true;
            display(ctx, "RestingReading", y.toFixed(3) + " m");
            display(ctx, "Result", "PASS");
            display(ctx, "StepCount", String(steps) + " fixed steps");
            ctx.log.info(prefix + " PASS settled_y=" + y.toFixed(3) + " fixed_steps=" + steps);
        }
        require(steps < 120 || passed, "timeout at y=" + y.toFixed(3) + " fell=" + fell + " contact=" + contact);
    },

    onCollisionEnter3D(ctx: ScriptContext, event: Collision) {
        if (passed || contact) return;
        require(fell && floor !== null && event.kind === "enter", "contact before falling");
        const body = ctx.entity;
        const pairMatches = (sameEntity(event.entityA, body) && sameEntity(event.entityB, floor)) ||
            (sameEntity(event.entityB, body) && sameEntity(event.entityA, floor));
        require(pairMatches && Math.abs(event.normalAToB[1]) > 0.99, "collision pair or normal");
        contact = true;
        display(ctx, "CollisionReading", "Contact");
        ctx.log.info(prefix + " COLLISION body=FixtureBody floor=FixtureFloor");
    },

    onDestroy() {
        require(passed, "ended before completion");
    },
};
