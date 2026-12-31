import type { EntityId, ScriptHostApi, ScriptRgba, ScriptTransform, ScriptVec3 } from "@mengine/sdk";

/** World-space shot. Give each shot a stable, unique id. A null follow target disables the shot. */
export type VirtualCamera3D = {
    id: string;
    priority?: number;
    enabled?: boolean;
    /** Duration on entry, in seconds. Zero cuts immediately. */
    blendSeconds?: number;
    /** XYZW. Defaults to looking at the follow target, or down -Z for a fixed shot. */
    rotation?: ScriptRgba;
} & ({ position: ScriptVec3 } | { follow: EntityId | null; offset: ScriptVec3 });

type Pose = { position: ScriptVec3; rotation: ScriptRgba };
type Blend = { from: Pose; elapsed: number; duration: number };
const identity: ScriptRgba = [0, 0, 0, 1];
const defaultBlendSeconds = 0.3;

function validVector(v: number[], length: number): boolean {
    if (!Array.isArray(v) || v.length !== length) return false;
    for (const n of v) if (!Number.isFinite(n) || !Number.isFinite(Math.fround(n))) return false;
    return true;
}

function unit(q: ScriptRgba): ScriptRgba | null {
    if (!validVector(q, 4)) return null;
    const length = Math.hypot(...q);
    return length > 1e-8 ? [q[0] / length, q[1] / length, q[2] / length, q[3] / length] : null;
}

function same(a: EntityId | null, b: EntityId | null): boolean {
    return a === b || (a !== null && b !== null && a.lo === b.lo && a.hi === b.hi);
}

function validIdPart(n: number): boolean {
    return Number.isInteger(n) && n >= 0 && n <= 0xffffffff;
}

// Compose the target's ancestors from the inside out. Never follow the output or its descendants.
function worldPosition(ctx: ScriptHostApi, target: EntityId, output: EntityId): ScriptVec3 | null {
    if (!validIdPart(target.lo) || !validIdPart(target.hi) || !ctx.isActive(target)) return null;
    let node: EntityId | null = target;
    let point: ScriptVec3 = [0, 0, 0];
    for (let depth = 0; node && depth <= 128; depth++) {
        if (same(node, output)) return null;
        const local = ctx.getTransform(node);
        const info = ctx.getNodeInfo(node);
        if (!local || !info) return null;
        const q = unit(local.rotation);
        if (!q || !validVector(local.position, 3) || !validVector(local.scale, 3)) return null;
        const [x, y, z, w] = q;
        const [px, py, pz] = local.position;
        const a = point[0] * local.scale[0], b = point[1] * local.scale[1], c = point[2] * local.scale[2];
        const u = 2 * (y * c - z * b), v = 2 * (z * a - x * c), t = 2 * (x * b - y * a);
        point = [px + a + w * u + y * t - z * v, py + b + w * v + z * u - x * t, pz + c + w * t + x * v - y * u];
        node = info.parent;
    }
    return node === null && validVector(point, 3) ? point : null;
}

function faceTarget([x, y, z]: ScriptVec3): ScriptRgba {
    const horizontal = Math.hypot(x, z);
    const yaw = horizontal === 0 ? 0 : Math.atan2(x, z) / 2;
    const pitch = -Math.atan2(y, horizontal) / 2;
    const sx = Math.sin(pitch), cx = Math.cos(pitch), sy = Math.sin(yaw), cy = Math.cos(yaw);
    return [cy * sx, sy * cx, -sy * sx, cy * cx];
}

function sample(ctx: ScriptHostApi, shot: VirtualCamera3D, output: EntityId): Pose | null {
    let position: ScriptVec3;
    let rotation = shot.rotation;
    if ("follow" in shot) {
        if (!shot.follow || !validVector(shot.offset, 3)) return null;
        const target = worldPosition(ctx, shot.follow, output);
        if (!target) return null;
        const [x, y, z] = shot.offset;
        position = [target[0] + x, target[1] + y, target[2] + z];
        rotation ??= faceTarget(shot.offset);
    } else {
        position = shot.position;
    }
    const q = unit(rotation ?? identity);
    return q && validVector(position, 3) ? { position, rotation: q } : null;
}

function interpolate(from: Pose, to: Pose, t: number): Pose {
    const [x, y, z] = from.position;
    const position: ScriptVec3 = [x + (to.position[0] - x) * t, y + (to.position[1] - y) * t, z + (to.position[2] - z) * t];
    const a = from.rotation, b = to.rotation;
    const dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    // Shortest-arc slerp, with normalized linear interpolation near coincident orientations.
    let u = 1 - t, v = t;
    if (Math.abs(dot) < 0.9995) {
        const angle = Math.acos(Math.abs(dot)), sin = Math.sin(angle);
        u = Math.sin(u * angle) / sin;
        v = Math.sin(v * angle) / sin;
    }
    if (dot < 0) v = -v;
    const rotation = unit([a[0] * u + b[0] * v, a[1] * u + b[1] * v, a[2] * u + b[2] * v, a[3] * u + b[3] * v]);
    return { position, rotation: rotation ?? a };
}

/**
 * Copy this file beside a project script and import { VirtualCameraRig3D } from "./virtual_camera_3d.ts".
 * Bind only a dedicated root perspective camera. The SDK exposes Camera attachment, not projection.
 * In onStart: this.rig = new VirtualCameraRig3D(ctx.entity)
 * In onUpdate: this.rig.update(ctx, [{ id: "chase", follow: this.player, offset: [0, 2, 5] }], dt)
 * In onDisable: this.rig.release(ctx)
 */
export class VirtualCameraRig3D {
    private readonly output: EntityId;
    private home: Pose | null = null;
    private active: string | null = null;
    private target: EntityId | null = null;
    private blend: Blend | null = null;

    constructor(output: EntityId) {
        this.output = output;
    }

    private readOutput(ctx: ScriptHostApi): ScriptTransform | null {
        if (!ctx.hasNativeComponent(this.output, "Camera") || ctx.getNodeInfo(this.output)?.parent !== null) return null;
        const pose = ctx.getTransform(this.output);
        return pose && validVector(pose.position, 3) && unit(pose.rotation) && validVector(pose.scale, 3) ? pose : null;
    }

    /** Highest priority wins. Equal priorities keep the first valid entry in list order. */
    update(ctx: ScriptHostApi, shots: readonly VirtualCamera3D[], dt: number, mode: "blend" | "cut" = "blend"): string | null {
        const current = this.readOutput(ctx);
        if (!current || !ctx.isActive(this.output)) {
            this.reset();
            if (!current) this.home = null;
            return null;
        }
        let best: VirtualCamera3D | null = null;
        let pose: Pose | null = null;
        let priority = -Infinity;
        for (const shot of shots) {
            const rank = shot.priority ?? 0, duration = shot.blendSeconds ?? defaultBlendSeconds;
            if (shot.enabled === false || typeof shot.id !== "string" || !shot.id || !Number.isFinite(rank) || rank <= priority || !Number.isFinite(duration) || duration < 0) continue;
            const candidate = sample(ctx, shot, this.output);
            if (!candidate) continue;
            best = shot;
            pose = candidate;
            priority = rank;
        }
        if (!best || !pose) {
            this.restore(ctx, current);
            return null;
        }
        this.home ??= current;
        const target = "follow" in best ? best.follow : null;
        if (this.active !== best.id || !same(this.target, target)) {
            this.active = best.id;
            this.target = target;
            const duration = best.blendSeconds ?? defaultBlendSeconds;
            this.blend = duration > 0 ? { from: { position: current.position, rotation: unit(current.rotation)! }, elapsed: 0, duration } : null;
        }
        if (mode === "cut") this.blend = null;
        if (this.blend) {
            const blend = this.blend;
            if (Number.isFinite(dt) && dt > 0) blend.elapsed += dt;
            const t = blend.elapsed / blend.duration;
            if (t >= 1) this.blend = null;
            else pose = interpolate(blend.from, pose, t * t * (3 - 2 * t));
        }
        ctx.setTransform(this.output, { position: pose.position, rotation: pose.rotation, scale: current.scale });
        return this.active;
    }

    /** Restore the pose captured on first takeover, preserving the camera's current scale. */
    release(ctx: ScriptHostApi): void {
        this.restore(ctx, this.readOutput(ctx));
    }

    private restore(ctx: ScriptHostApi, current: ScriptTransform | null): void {
        if (this.home && current) ctx.setTransform(this.output, { position: this.home.position, rotation: this.home.rotation, scale: current.scale });
        this.home = null;
        this.reset();
    }

    private reset(): void {
        this.active = null;
        this.target = null;
        this.blend = null;
    }
}
