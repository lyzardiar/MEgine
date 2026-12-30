import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const sdk = readFileSync(new URL("../src/behaviour_sdk.js", import.meta.url), "utf8");
const { Behaviour, CharacterController3D, Transform, Text, Image, Button, AudioSource, Animator, Camera, Rigidbody3D, Light, ParticleSystem3D, MeshRenderer, Canvas } = await import("data:text/javascript;base64," + Buffer.from(sdk).toString("base64"));

function fixture() {
    const owner = Object.freeze({ lo: 1, hi: 2 });
    const external = Object.freeze({ lo: 3, hi: 4 });
    const controllers = new Map([[external, { enabled: false, movement: null }]]);
    const calls = [];
    let active = null;
    let resolveField;
    const behaviour = new Behaviour();
    behaviour.gameObject = Behaviour.__mengine_object(owner, {
        context() {
            if (!active) throw new ReferenceError("No active callback");
            return active;
        },
        components(entity) { return entity === owner ? [behaviour] : []; },
    }, bind => { resolveField = bind; });
    function enter(token) {
        const context = {
            hasCharacterController3D(target) { return invoke("has", target, () => controllers.has(target)); },
            moveCharacter3D(target, displacement) { invoke("move", target, () => calls.push([token, "displacement", displacement])); },
            getCharacterMovement3D(target) { return invoke("movement", target, () => controllers.get(target)?.movement ?? null); },
        };
        function invoke(method, target, operation) {
            if (active !== context) throw new ReferenceError("Expired callback");
            calls.push([token, method, target]);
            return operation();
        }
        active = context;
    }
    return { behaviour, owner, external, controllers, calls, resolveField, enter, leave: () => { active = null; } };
}

test("serialized controller binding requires no active callback and never queries live physics", () => {
    const { external, calls, resolveField, enter } = fixture();
    const controller = resolveField(external, "CharacterController3D");
    assert(controller instanceof CharacterController3D);
    assert.equal(controller.gameObject.entity, external);
    assert.throws(() => resolveField(external, "Transform"), /Unsupported component field type/);
    assert.throws(() => controller.getMovement(), /No active callback/);
    assert.deepEqual(calls, []);
    enter(1);
    assert.equal(controller.gameObject.getComponent(CharacterController3D), controller);
    assert.deepEqual(calls, [[1, "has", external]]);
});

test("component lookup uses constructor identity and current attachment without a script slot", () => {
    const { behaviour, owner, external, controllers, calls, enter } = fixture();
    const target = behaviour.gameObject.resolve(external);
    const Other = class CharacterController3D {};
    enter(1);
    assert.equal(behaviour.getComponent(CharacterController3D), null);
    assert.equal(behaviour.getComponent(Transform), behaviour.transform);
    assert.equal(behaviour.getComponent(Behaviour), behaviour);
    assert.equal(target.getComponent(Other), null);
    assert.equal(target.getComponent(CharacterController3D, 1), null);
    const controller = target.getComponent(CharacterController3D);
    assert(controller instanceof CharacterController3D);
    assert.equal(controller.gameObject, target);
    assert.equal("slotId" in controller, false);
    assert.throws(() => { controller.gameObject = behaviour.gameObject; }, TypeError);
    assert.throws(() => new CharacterController3D(target), TypeError);
    assert.deepEqual(target.getComponents(CharacterController3D), [controller]);
    controllers.delete(external);
    assert.equal(target.getComponent(CharacterController3D), null);
    assert.deepEqual(target.getComponents(CharacterController3D), []);
    assert.deepEqual(calls, [[1, "has", owner], ...Array.from({ length: 4 }, () => [1, "has", external])]);
});

test("retained controller uses the current callback and its bound external entity", () => {
    const { behaviour, external, controllers, calls, enter, leave } = fixture();
    const target = behaviour.gameObject.resolve(external);
    enter(1);
    const controller = target.getComponent(CharacterController3D);
    assert.equal(controller.getMovement(), null);
    leave();
    assert.throws(() => controller.getMovement(), /No active callback/);
    assert.throws(() => controller.move([1, 0, 0]), /No active callback/);
    assert.throws(() => target.getComponent(CharacterController3D), /No active callback/);
    enter(2);
    const displacement = Object.freeze([1, 0, 0]);
    const movement = Object.freeze({ translation: displacement, grounded: true, slidingDownSlope: false });
    controllers.set(external, { enabled: true, movement });
    assert.equal(controller.move(displacement), undefined);
    assert.equal(controller.getMovement(), movement);
    assert.deepEqual(calls, [[1, "has", external], [1, "movement", external], [2, "move", external], [2, "displacement", displacement], [2, "movement", external]]);
});

test("native UI and scene components bind fields, track attachment and use the active callback", () => {
    const owner = Object.freeze({ lo: 1, hi: 0 });
    const target = Object.freeze({ lo: 2, hi: 0 });
    const types = [Text, Image, Button, AudioSource, Animator, Camera, Rigidbody3D, Light, ParticleSystem3D, MeshRenderer, Canvas];
    const attached = new Set(types.map(type => type.name));
    const writes = [];
    let active;
    let resolveField;
    const object = Behaviour.__mengine_object(owner, {
        context() {
            if (!active) throw new ReferenceError("No active callback");
            return active;
        },
        components() { return []; },
    }, bind => { resolveField = bind; });
    const wrappers = types.map(type => resolveField(target, type.name));
    assert.throws(() => resolveField(target, "constructor"), /Unsupported component field type/);
    assert.throws(() => { wrappers[0].text = "inactive"; }, /No active callback/);
    assert.throws(() => new Text(object), /through getComponent/);
    function enter(callback) {
        active = {
            hasNativeComponent(entity, kind) { return entity === target && attached.has(kind); },
            setText(...args) { writes.push([callback, "text", ...args]); },
            setImageFillAmount(...args) { writes.push([callback, "fillAmount", ...args]); },
            setImageColor(...args) { writes.push([callback, "color", ...args]); },
            setButtonInteractable(...args) { writes.push([callback, "interactable", ...args]); },
        };
    }
    enter(1);
    for (const [index, type] of types.entries()) {
        const wrapper = wrappers[index];
        assert(wrapper instanceof type);
        assert.equal(wrapper.gameObject.entity, target);
        assert.equal(wrapper.gameObject.getComponent(type), wrapper);
        assert.deepEqual(wrapper.gameObject.getComponents(type), [wrapper]);
        assert.equal(wrapper.gameObject.getComponent(type, 0), null);
        assert.equal(object.getComponent(type), null);
    }
    wrappers[0].text = "Ready";
    enter(2);
    wrappers[1].fillAmount = 0.5;
    wrappers[1].color = [1, 0, 0, 1];
    wrappers[2].interactable = false;
    assert.deepEqual(writes, [[1, "text", target, "Ready"], [2, "fillAmount", target, 0.5], [2, "color", target, [1, 0, 0, 1]], [2, "interactable", target, false]]);
    attached.delete("Text");
    assert.equal(wrappers[0].gameObject.getComponent(Text), null);
    assert.deepEqual(wrappers[0].gameObject.getComponents(Text), []);
});
