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

const nativeComponentKey = Symbol();
class NativeComponent {
    #object;
    constructor(object, key) {
        if (key !== nativeComponentKey) throw new TypeError(`Obtain ${new.target.name} through getComponent`);
        this.#object = object;
        Object.freeze(this);
    }
    get gameObject() { return this.#object; }
}

export class CharacterController3D extends NativeComponent {
    move(displacement) { this.gameObject.ctx.moveCharacter3D(this.gameObject.entity, displacement); }
    getMovement() { return this.gameObject.ctx.getCharacterMovement3D(this.gameObject.entity); }
}
export class Text extends NativeComponent {
    set text(value) { this.gameObject.ctx.setText(this.gameObject.entity, value); }
}
export class Image extends NativeComponent {
    set fillAmount(value) { this.gameObject.ctx.setImageFillAmount(this.gameObject.entity, value); }
    set color(value) { this.gameObject.ctx.setImageColor(this.gameObject.entity, value); }
}
export class Button extends NativeComponent {
    set interactable(value) { this.gameObject.ctx.setButtonInteractable(this.gameObject.entity, value); }
}
export class AudioSource extends NativeComponent {}
export class Animator extends NativeComponent {}
export class Camera extends NativeComponent {}
export class Rigidbody3D extends NativeComponent {}
export class Light extends NativeComponent {}
export class ParticleSystem3D extends NativeComponent {}
export class MeshRenderer extends NativeComponent {}
export class Canvas extends NativeComponent {}

const nativeComponents = new Map(Object.entries({ CharacterController3D, Text, Image, Button, AudioSource, Animator, Camera, Rigidbody3D, Light, ParticleSystem3D, MeshRenderer, Canvas }));
const nativeKinds = new Map(Array.from(nativeComponents, ([kind, type]) => [type, kind]));
let nativeComponentFor;

export class GameObject {
    #host;
    #nativeComponents;
    static {
        nativeComponentFor = (object, type) => {
            const cache = object.#nativeComponents ??= new Map();
            if (!cache.has(type)) cache.set(type, new type(object, nativeComponentKey));
            return cache.get(type);
        };
    }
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
        if (nativeKinds.has(type)) {
            const component = this.getComponent(type);
            return component === null ? [] : [component];
        }
        return this.#host.components(this.entity).filter(value => value instanceof type);
    }
    getComponent(type, slotId) {
        const kind = nativeKinds.get(type);
        if (kind !== undefined) {
            if (slotId !== undefined) return null;
            const ctx = this.ctx;
            const attached = type === CharacterController3D ? ctx.hasCharacterController3D(this.entity) : ctx.hasNativeComponent(this.entity, kind);
            return attached ? nativeComponentFor(this, type) : null;
        }
        return this.getComponents(type).find(value => slotId === undefined || value.slotId === slotId) ?? null;
    }
    destroy() { return this.ctx.destroyEntity(this.entity); }
}

export class Component {
    static __mengine_object(entity, host, register) {
        const object = new GameObject(entity, host);
        // Field targets are checked by the host before injection, outside any callback.
        register((target, kind) => {
            const type = nativeComponents.get(kind);
            if (type === undefined) throw new TypeError("Unsupported component field type");
            return nativeComponentFor(object.resolve(target), type);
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
