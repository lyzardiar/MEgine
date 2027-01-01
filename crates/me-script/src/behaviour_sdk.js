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
function readNativeComponent(component, getter) {
    const { gameObject } = component;
    const ctx = gameObject.ctx;
    const value = ctx[getter](gameObject.entity);
    if (value === null) throw new ReferenceError(`${component.constructor.name} no longer exists`);
    return value;
}

export class Text extends NativeComponent {
    get text() { return readNativeComponent(this, "getText"); }
    set text(value) { this.gameObject.ctx.setText(this.gameObject.entity, value); }
    get fontSize() { return readNativeComponent(this, "getTextFontSize"); }
    set fontSize(value) { callNativeComponent(this, "setTextFontSize", value); }
    get richText() { return readNativeComponent(this, "getTextRichText"); }
    set richText(value) { callNativeComponent(this, "setTextRichText", value); }
    get color() { return readNativeComponent(this, "getTextColor"); }
    set color(value) { callNativeComponent(this, "setTextColor", value); }
    get characterSpacing() { return readNativeComponent(this, "getTextCharacterSpacing"); }
    set characterSpacing(value) { callNativeComponent(this, "setTextCharacterSpacing", value); }
}
export class Image extends NativeComponent {
    get fillAmount() { return readNativeComponent(this, "getImageFillAmount"); }
    set fillAmount(value) { this.gameObject.ctx.setImageFillAmount(this.gameObject.entity, value); }
    get color() { return readNativeComponent(this, "getImageColor"); }
    set color(value) { this.gameObject.ctx.setImageColor(this.gameObject.entity, value); }
    get flipX() { return readNativeComponent(this, "getImageFlipX"); }
    set flipX(value) { callNativeComponent(this, "setImageFlipX", value); }
    get flipY() { return readNativeComponent(this, "getImageFlipY"); }
    set flipY(value) { callNativeComponent(this, "setImageFlipY", value); }
    get cornerRadius() { return readNativeComponent(this, "getImageCornerRadius"); }
    set cornerRadius(value) { callNativeComponent(this, "setImageCornerRadius", value); }
    get raycastTarget() { return readNativeComponent(this, "getImageRaycastTarget"); }
    set raycastTarget(value) { callNativeComponent(this, "setImageRaycastTarget", value); }
}
export class Button extends NativeComponent {
    get interactable() { return readNativeComponent(this, "getButtonInteractable"); }
    set interactable(value) { this.gameObject.ctx.setButtonInteractable(this.gameObject.entity, value); }
}
function requireNativeComponent(component) {
    const { ctx, entity } = component.gameObject;
    const kind = nativeKinds.get(component.constructor);
    if (!ctx.hasNativeComponent(entity, kind)) throw new ReferenceError(`${kind} no longer exists`);
    return ctx;
}

function callNativeComponent(component, method, ...args) {
    return requireNativeComponent(component)[method](component.gameObject.entity, ...args);
}

export class AudioSource extends NativeComponent {
    get outputGroup() { return requireNativeComponent(this).audio.getSourceOutputGroup(this.gameObject.entity); }
    setOutputGroup(group) { return requireNativeComponent(this).audio.setSourceOutputGroup(this.gameObject.entity, group); }
    get clipDuration2D() { return requireNativeComponent(this).audio.getClipDuration2D?.(this.gameObject.entity) ?? null; }
    playOneShot2D(volumeScale) { return requireNativeComponent(this).audio.playOneShot2D(this.gameObject.entity, volumeScale); }
}
export class Animator extends NativeComponent {
    setFloat(name, value) { callNativeComponent(this, "setAnimatorFloat", name, value); }
    setInteger(name, value) { callNativeComponent(this, "setAnimatorInt", name, value); }
    setBool(name, value) { callNativeComponent(this, "setAnimatorBool", name, value); }
    setTrigger(name) { callNativeComponent(this, "fireAnimatorTrigger", name); }
    resetTrigger(name) { callNativeComponent(this, "resetAnimatorTrigger", name); }
    setOverrideWeight2D(weight) { callNativeComponent(this, "setAnimatorOverrideWeight", weight); }
    setLayerWeight3D(layerIndex, weight) { callNativeComponent(this, "setAnimatorLayerWeight3D", layerIndex, weight); }
    setControllerLayerWeight(layerIndex, weight) { callNativeComponent(this, "setLayerWeight", layerIndex, weight); }
}
export class Camera extends NativeComponent {
    setFollowTarget(target, mode) { callNativeComponent(this, "setCameraFollowTarget", target, mode); }
    snapFollow() { callNativeComponent(this, "snapCameraFollow"); }
    setFollowOffset(offset) { callNativeComponent(this, "setCameraFollowOffset", offset); }
    setFollowBounds(bounds) { callNativeComponent(this, "setCameraFollowBounds", bounds); }
}
export class Rigidbody3D extends NativeComponent {
    get velocity() { return Object.freeze(callNativeComponent(this, "getBodyVelocity3D")); }
    set velocity(value) { callNativeComponent(this, "setBodyVelocity3D", value); }
    addForce(force) { callNativeComponent(this, "addForce3D", force); }
    addImpulse(impulse) { callNativeComponent(this, "addImpulse3D", impulse); }
}
export class Light extends NativeComponent {
    setSpot(settings) { callNativeComponent(this, "setSpotLight", settings); }
    setIntensity2D(intensity) { callNativeComponent(this, "setLightIntensity2D", intensity); }
    setOuterRadius2D(radius) { callNativeComponent(this, "setLightOuterRadius2D", radius); }
    setShadows2D(enabled) { callNativeComponent(this, "setLightShadows2D", enabled); }
    setSpotAngles2D(innerAngleDeg, outerAngleDeg) { callNativeComponent(this, "setLightSpotAngles2D", innerAngleDeg, outerAngleDeg); }
    setShadowSoftness2D(softness) { callNativeComponent(this, "setLightShadowSoftness2D", softness); }
    setHeight2D(height) { callNativeComponent(this, "setLightHeight2D", height); }
}
export class ParticleSystem3D extends NativeComponent {
    play() { return this.gameObject.ctx.playParticles3D(this.gameObject.entity); }
    stop() { return this.gameObject.ctx.stopParticles3D(this.gameObject.entity); }
}
export class MeshRenderer extends NativeComponent {
    get enabled() { return readNativeComponent(this, "getMeshRendererEnabled"); }
    set enabled(value) { callNativeComponent(this, "setMeshRendererEnabled", value); }
    getBaseColor() { return callNativeComponent(this, "getMaterialBaseColor"); }
    setBaseColor(r, g, b, a) { callNativeComponent(this, "setMaterialBaseColor", r, g, b, a); }
    setMetallic(value) { callNativeComponent(this, "setMaterialMetallic", value); }
    setRoughness(value) { callNativeComponent(this, "setMaterialRoughness", value); }
    setEmissive(r, g, b, intensity) { callNativeComponent(this, "setMaterialEmissive", r, g, b, intensity); }
    setAlphaCutoff(value) { callNativeComponent(this, "setMaterialAlphaCutoff", value); }
    setUvTransform(tileX, tileY, offX, offY) { callNativeComponent(this, "setMaterialUvTransform", tileX, tileY, offX, offY); }
    setFloat(nameOrId, value) { callNativeComponent(this, "setMaterialFloat", nameOrId, value); }
    setColor(nameOrId, r, g, b, a) { callNativeComponent(this, "setMaterialColor", nameOrId, r, g, b, a); }
    setVec4(nameOrId, x, y, z, w) { callNativeComponent(this, "setMaterialVec4", nameOrId, x, y, z, w); }
    clearPropertyBlock() { callNativeComponent(this, "clearMaterialPropertyBlock"); }
}
export class Canvas extends NativeComponent {
    get size() { return Object.freeze(callNativeComponent(this, "getCanvasSize")); }
    setInputEnabled(enabled) { callNativeComponent(this, "setCanvasInputEnabled", enabled); }
    setModal(panel) { callNativeComponent(this, "setCanvasModal", panel); }
    setFocus(target) { callNativeComponent(this, "setCanvasFocus", target); }
}
export class RectTransform extends NativeComponent {
    get anchoredPosition() { return readNativeComponent(this, "getAnchoredPosition"); }
    set anchoredPosition(value) { callNativeComponent(this, "setAnchoredPosition", value); }
    get sizeDelta() { return readNativeComponent(this, "getRectSizeDelta"); }
    set sizeDelta(value) { callNativeComponent(this, "setRectSizeDelta", value); }
    get anchorMin() { return readNativeComponent(this, "getRectAnchorMin"); }
    set anchorMin(value) { callNativeComponent(this, "setRectAnchorMin", value); }
    get anchorMax() { return readNativeComponent(this, "getRectAnchorMax"); }
    set anchorMax(value) { callNativeComponent(this, "setRectAnchorMax", value); }
    get pivot() { return readNativeComponent(this, "getRectPivot"); }
    set pivot(value) { callNativeComponent(this, "setRectPivot", value); }
    get rotation() { return readNativeComponent(this, "getRectRotation"); }
    set rotation(value) { callNativeComponent(this, "setRectRotation", value); }
}
export class CanvasGroup extends NativeComponent {
    get alpha() { return readNativeComponent(this, "getCanvasGroupAlpha"); }
    set alpha(value) { callNativeComponent(this, "setCanvasGroupAlpha", value); }
    get interactable() { return readNativeComponent(this, "getCanvasGroupInteractable"); }
    set interactable(value) { callNativeComponent(this, "setCanvasGroupInteractable", value); }
    get blocksRaycasts() { return readNativeComponent(this, "getCanvasGroupBlocksRaycasts"); }
    set blocksRaycasts(value) { callNativeComponent(this, "setCanvasGroupBlocksRaycasts", value); }
    get ignoreParentGroups() { return readNativeComponent(this, "getCanvasGroupIgnoreParentGroups"); }
    set ignoreParentGroups(value) { callNativeComponent(this, "setCanvasGroupIgnoreParentGroups", value); }
}
export class Slider extends NativeComponent {
    get value() { return readNativeComponent(this, "getSliderValue"); }
    set value(value) { callNativeComponent(this, "setSliderValue", value, true); }
    get minValue() { return readNativeComponent(this, "getSliderMinValue"); }
    get maxValue() { return readNativeComponent(this, "getSliderMaxValue"); }
    get interactable() { return readNativeComponent(this, "getSliderInteractable"); }
    set interactable(value) { callNativeComponent(this, "setSliderInteractable", value); }
}
export class Toggle extends NativeComponent {
    get isOn() { return readNativeComponent(this, "getToggleOn"); }
    set isOn(value) { callNativeComponent(this, "setToggleOn", value, true); }
    get interactable() { return readNativeComponent(this, "getToggleInteractable"); }
    set interactable(value) { callNativeComponent(this, "setToggleInteractable", value); }
}
export class InputField extends NativeComponent {
    get text() { return readNativeComponent(this, "getInputFieldText"); }
    set text(value) { callNativeComponent(this, "setInputFieldText", value); }
    get readOnly() { return readNativeComponent(this, "getInputFieldReadOnly"); }
    set readOnly(value) { callNativeComponent(this, "setInputFieldReadOnly", value); }
    get interactable() { return readNativeComponent(this, "getInputFieldInteractable"); }
    set interactable(value) { callNativeComponent(this, "setInputFieldInteractable", value); }
}
export class ProgressBar extends NativeComponent {
    get value() { return readNativeComponent(this, "getProgressBarValue"); }
    set value(value) { callNativeComponent(this, "setProgressBarValue", value); }
    get normalizedValue() { return readNativeComponent(this, "getProgressBarNormalizedValue"); }
    get minValue() { return readNativeComponent(this, "getProgressBarMinValue"); }
    set minValue(value) { callNativeComponent(this, "setProgressBarMinValue", value); }
    get maxValue() { return readNativeComponent(this, "getProgressBarMaxValue"); }
    set maxValue(value) { callNativeComponent(this, "setProgressBarMaxValue", value); }
}
export class Dropdown extends NativeComponent {
    get value() { return readNativeComponent(this, "getDropdownValue"); }
    set value(value) { callNativeComponent(this, "setDropdownValue", value, true); }
    get interactable() { return readNativeComponent(this, "getDropdownInteractable"); }
    set interactable(value) { callNativeComponent(this, "setDropdownInteractable", value); }
}

const nativeComponents = new Map(Object.entries({ CharacterController3D, Text, Image, Button, AudioSource, Animator, Camera, Rigidbody3D, Light, ParticleSystem3D, MeshRenderer, Canvas, RectTransform, CanvasGroup, Slider, Toggle, InputField, ProgressBar, Dropdown }));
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
