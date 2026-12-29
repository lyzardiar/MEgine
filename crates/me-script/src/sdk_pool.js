// Spawn handles are published at a lifecycle boundary. Never retain a callback context.
export class PrefabPool {
    #path;
    #options;
    #capacity;
    #owner;
    #slot;
    #pending = new Map();
    #idle = [];
    #active = new Set();
    #closed = false;
    #busy = false;
    #error = null;

    constructor(source, capacity, options) {
        const path = typeof source === "string" ? source : source?.path;
        if (typeof path !== "string" || !path.trim()) throw new TypeError("Expected a prefab path");
        if (!Number.isInteger(capacity) || capacity < 1 || capacity > 1024) throw new RangeError("PrefabPool capacity must be 1..1024");
        this.#path = path;
        this.#capacity = capacity;
        if (options !== undefined) {
            const { parent, offset } = options;
            this.#options = Object.freeze({ parent, offset: offset === undefined ? undefined : Object.freeze([...offset]) });
        }
    }

    get capacity() { return this.#capacity; }
    get ready() { return !this.#closed && this.available + this.activeCount === this.#capacity; }
    get pending() { return this.#pending.size; }
    get available() { return this.#closed ? 0 : this.#idle.length; }
    get activeCount() { return this.#active.size; }
    get error() { return this.#error; }

    #enter(ctx) {
        if (this.#busy) throw new Error("Reentrant PrefabPool operation");
        const entity = ctx.entity;
        if (!this.#owner) {
            this.#owner = entity;
            this.#slot = ctx.slotId;
        } else if (this.#owner.lo !== entity.lo || this.#owner.hi !== entity.hi || this.#owner.__meWorld !== entity.__meWorld || this.#slot !== ctx.slotId) {
            throw new Error("PrefabPool belongs to another script slot");
        }
        this.#busy = true;
    }

    #poll(ctx) {
        for (const [id, frame] of this.#pending) {
            const result = ctx.getPrefabSpawnResult(id);
            if (result === null) {
                // Missing receipts can mean an expired result or a rolled-back callback.
                if (ctx.time.frame - frame < 120) continue;
                this.#error = "SpawnResultExpired";
            } else if (!result.ok) {
                this.#error = result.reason;
            } else if (this.#closed) {
                this.#idle.push(result.entity);
            } else {
                const node = ctx.getNodeInfo(result.entity);
                if (node) {
                    if (node.active) ctx.setActive(result.entity, false);
                    this.#idle.push(result.entity);
                }
            }
            this.#pending.delete(id);
        }
    }

    warm(ctx, budget = 8) {
        if (this.#closed) return false;
        if (!Number.isSafeInteger(budget) || budget < 0) throw new RangeError("Expected a non-negative spawn budget");
        this.#enter(ctx);
        try {
            this.#error = null;
            this.#poll(ctx);
            const count = Math.min(budget, this.capacity - this.available - this.activeCount - this.pending);
            for (let i = 0; i < count && !this.#error; i++) {
                const result = ctx.instantiatePrefab(this.#path, this.#options);
                if (!result.ok) { this.#error = result.reason; break; }
                this.#pending.set(result.requestId, ctx.time.frame);
            }
            return this.ready;
        } finally { this.#busy = false; }
    }

    acquire(ctx) {
        if (this.#closed) return null;
        this.#enter(ctx);
        try {
            while (this.#idle.length) {
                const entity = this.#idle[this.#idle.length - 1];
                if (!ctx.getNodeInfo(entity)) { this.#idle.pop(); continue; }
                // Each loan needs a new identity, including the non-enumerable world stamp.
                const lease = Object.freeze(Object.defineProperties({}, Object.getOwnPropertyDescriptors(entity)));
                ctx.setActive(lease, true);
                this.#idle.pop();
                this.#active.add(lease);
                return lease;
            }
            return null;
        } finally { this.#busy = false; }
    }

    #return(ctx, lease) {
        if (!this.#active.has(lease)) return false;
        const alive = !!ctx.getNodeInfo(lease);
        if (alive) {
            ctx.setActive(lease, false);
            this.#idle.push(lease);
        }
        this.#active.delete(lease);
        return alive;
    }

    release(ctx, lease) {
        if (this.#closed) return false;
        this.#enter(ctx);
        try { return this.#return(ctx, lease); }
        finally { this.#busy = false; }
    }

    reset(ctx) {
        if (this.#closed) return;
        this.#enter(ctx);
        try { for (const lease of this.#active) this.#return(ctx, lease); }
        finally { this.#busy = false; }
    }

    dispose(ctx) {
        this.#enter(ctx);
        try {
            this.#closed = true;
            this.#error = null;
            for (const lease of this.#active) this.#idle.push(lease);
            this.#active.clear();
            this.#poll(ctx);
            while (this.#idle.length) {
                const result = ctx.destroyEntity(this.#idle[this.#idle.length - 1]);
                if (!result.ok && result.reason !== "TargetMissing") { this.#error = result.reason; return false; }
                this.#idle.pop();
            }
            return this.pending === 0;
        } finally { this.#busy = false; }
    }
}
