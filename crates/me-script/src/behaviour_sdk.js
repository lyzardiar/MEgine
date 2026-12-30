// The TypeScript compiler lowers decorators to static metadata. Running an
// uncompiled decorator must not silently leave an unusable component behind.
export function component() { throw new TypeError("Compile @component with the MEngine TypeScript loader"); }
export function serializeField() { throw new TypeError("Compile @serializeField with the MEngine TypeScript loader"); }

export class Transform {
    #object;
    constructor(object) { this.#object = object; }
    get gameObject() { return this.#object; }
    get local() {
        const value = this.#object.ctx.getTransform(this.#object.entity);
        if (value == null) throw new ReferenceError("Transform no longer exists");
        return value;
    }
    set local(value) { this.#object.ctx.setTransform(this.#object.entity, value); }
    get position() { return this.local.position; }
    set position(value) { this.#object.ctx.setPosition(this.#object.entity, value); }
    get rotation() { return this.local.rotation; }
    set rotation(value) { this.local = { ...this.local, rotation: value }; }
    get scale() { return this.local.scale; }
    set scale(value) { this.local = { ...this.local, scale: value }; }
}

const characterControllerKey = Symbol();
let controllerFor;
export class CharacterController3D {
    #object;
    constructor(object, key) {
        if (key !== characterControllerKey) throw new TypeError("Obtain CharacterController3D through getComponent");
        this.#object = object;
        Object.freeze(this);
    }
    get gameObject() { return this.#object; }
    move(displacement) { this.#object.ctx.moveCharacter3D(this.#object.entity, displacement); }
    getMovement() { return this.#object.ctx.getCharacterMovement3D(this.#object.entity); }
}

export class GameObject {
    #host;
    #characterController;
    static { controllerFor = object => object.#characterController ??= new CharacterController3D(object, characterControllerKey); }
    constructor(entity, host) {
        this.#host = host;
        this.entity = Object.isFrozen(entity) ? entity : Object.freeze({ lo: entity.lo, hi: entity.hi });
        this.transform = new Transform(this);
        Object.freeze(this);
    }
    get ctx() { return this.#host.context(); }
    get active() { return this.ctx.isActive(this.entity); }
    set active(value) { this.ctx.setActive(this.entity, value); }
    get name() { return this.ctx.getNodeInfo(this.entity)?.name ?? null; }
    get parent() { return this.resolve(this.ctx.getNodeInfo(this.entity)?.parent); }
    get children() { return (this.ctx.getNodeInfo(this.entity)?.children ?? []).map(entity => this.resolve(entity)); }
    resolve(entity) {
        if (entity == null) return null;
        return entity.lo === this.entity.lo && entity.hi === this.entity.hi ? this : new GameObject(entity, this.#host);
    }
    getComponents(type) {
        if (typeof type !== "function") throw new TypeError("Expected a component constructor");
        if (type === Transform) return [this.transform];
        if (type === CharacterController3D) {
            const controller = this.getComponent(type);
            return controller === null ? [] : [controller];
        }
        return this.#host.components(this.entity).filter(value => value instanceof type);
    }
    getComponent(type, slotId) {
        if (type === CharacterController3D) {
            if (slotId !== undefined || !this.ctx.hasCharacterController3D(this.entity)) return null;
            return controllerFor(this);
        }
        return this.getComponents(type).find(value => slotId === undefined || value.slotId === slotId) ?? null;
    }
    destroy() { return this.ctx.destroyEntity(this.entity); }
}

export class Component {
    static __mengine_object(entity, host, register) {
        const object = new GameObject(entity, host);
        // Field targets are checked by the host before injection, outside any callback.
        register((target, type) => {
            if (type === "CharacterController3D") return controllerFor(object.resolve(target));
            throw new TypeError("Unsupported component field type");
        });
        return object;
    }
    get ctx() { return this.gameObject.ctx; }
    get entity() { return this.gameObject.entity; }
    get transform() { return this.gameObject.transform; }
    getComponent(type, slotId) { return this.gameObject.getComponent(type, slotId); }
    getComponents(type) { return this.gameObject.getComponents(type); }
}
export class Behaviour extends Component {}
