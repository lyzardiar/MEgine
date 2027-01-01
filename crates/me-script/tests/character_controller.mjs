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

test("native_ui_component_wrappers_bind_fields_read_snapshots_and_use_the_active_callback", () => {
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
    assert.throws(() => wrappers[0].text, /No active callback/);
    assert.throws(() => new Text(object), /through getComponent/);
    function enter(callback) {
        active = {
            hasNativeComponent(entity, kind) { return entity === target && attached.has(kind); },
            getText(entity) { return entity === target && attached.has("Text") ? "" : null; },
            getImageFillAmount(entity) { return entity === target && attached.has("Image") ? 0 : null; },
            getImageColor(entity) { return entity === target && attached.has("Image") ? Object.freeze([1, 0, 0, 0.5]) : null; },
            getButtonInteractable(entity) { return entity === target && attached.has("Button") ? false : null; },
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
    assert.equal(wrappers[0].text, "");
    assert.equal(wrappers[1].fillAmount, 0);
    assert.deepEqual(wrappers[1].color, [1, 0, 0, 0.5]);
    assert(Object.isFrozen(wrappers[1].color));
    assert.equal(wrappers[2].interactable, false);
    wrappers[0].text = "Ready";
    enter(2);
    wrappers[1].fillAmount = 0.5;
    wrappers[1].color = [1, 0, 0, 1];
    wrappers[2].interactable = false;
    assert.deepEqual(writes, [[1, "text", target, "Ready"], [2, "fillAmount", target, 0.5], [2, "color", target, [1, 0, 0, 1]], [2, "interactable", target, false]]);
    attached.delete("Text");
    assert.equal(wrappers[0].gameObject.getComponent(Text), null);
    assert.deepEqual(wrappers[0].gameObject.getComponents(Text), []);
    assert.throws(() => wrappers[0].text, { name: "ReferenceError", message: "Text no longer exists" });
});

test("native component operations use the bound entity and the current callback", () => {
    const owner = Object.freeze({ lo: 1, hi: 0 });
    const target = Object.freeze({ lo: 2, hi: 0 });
    const types = [AudioSource, Animator, Camera, Rigidbody3D, Light, ParticleSystem3D, MeshRenderer, Canvas];
    const attached = new Set(types.map(type => type.name));
    const calls = [];
    let active;
    let resolveField;
    Behaviour.__mengine_object(owner, {
        context() {
            if (!active) throw new ReferenceError("No active callback");
            return active;
        },
        components() { return []; },
    }, bind => { resolveField = bind; });
    const [audio, animator, camera, body, light, particles, mesh, canvas] = types.map(type => resolveField(target, type.name));
    assert.throws(() => animator.setTrigger("jump"), /No active callback/);

    function enter(callback) {
        const operation = (name, result) => (entity, ...args) => {
            assert.equal(entity, target);
            calls.push([callback, name, ...args]);
            return result;
        };
        const writes = [
            "setAnimatorFloat", "setAnimatorInt", "setAnimatorBool", "fireAnimatorTrigger", "resetAnimatorTrigger", "setAnimatorOverrideWeight",
            "setAnimatorLayerWeight3D", "setLayerWeight", "setCameraFollowTarget", "snapCameraFollow", "setCameraFollowOffset", "setCameraFollowBounds",
            "setBodyVelocity3D", "addForce3D", "addImpulse3D", "setSpotLight", "setLightIntensity2D", "setLightOuterRadius2D", "setLightShadows2D",
            "setLightSpotAngles2D", "setLightShadowSoftness2D", "setLightHeight2D",
            "setMeshRendererEnabled", "setCanvasInputEnabled", "setCanvasModal", "setCanvasFocus",
        ];
        active = {
            hasNativeComponent(entity, name) { return entity === target && attached.has(name); },
            audio: {
                getSourceOutputGroup: operation("getSourceOutputGroup", callback === 1 ? null : "music-id"),
                setSourceOutputGroup: operation("setSourceOutputGroup", callback === 2),
                playOneShot2D: operation("playOneShot2D", true),
                ...(callback === 2 ? { getClipDuration2D: operation("getClipDuration2D", 2.5) } : {}),
            },
            getBodyVelocity3D: operation("getBodyVelocity3D", callback === 1 ? null : [1, 2, 3]),
            getCanvasSize: operation("getCanvasSize", callback === 1 ? null : [1280, 720]),
            getMeshRendererEnabled: entity => entity === target && attached.has("MeshRenderer") ? false : null,
            playParticles3D: operation("playParticles3D", callback === 1 ? "Queued" : "TargetMissing"),
            stopParticles3D: operation("stopParticles3D", "Inactive"),
            ...Object.fromEntries(writes.map(name => [name, operation(name)])),
        };
    }

    enter(1);
    assert.equal(audio.outputGroup, null);
    assert.equal(audio.clipDuration2D, null);
    assert.equal(audio.setOutputGroup("Music"), false);
    assert.equal(body.velocity, null);
    assert.equal(canvas.size, null);
    assert.equal(mesh.enabled, false);
    assert.equal(particles.play(), "Queued");
    assert.equal(particles.stop(), "Inactive");
    assert.deepEqual(calls.splice(0), [
        [1, "getSourceOutputGroup"], [1, "setSourceOutputGroup", "Music"], [1, "getBodyVelocity3D"], [1, "getCanvasSize"],
        [1, "playParticles3D"], [1, "stopParticles3D"],
    ]);

    enter(2);
    assert.equal(audio.outputGroup, "music-id");
    assert.equal(audio.clipDuration2D, 2.5);
    assert.equal(audio.setOutputGroup(null), true);
    assert.equal(audio.playOneShot2D(0.25), true);
    animator.setFloat("speed", 0.75);
    animator.setInteger("state", 3);
    animator.setBool("ready", true);
    animator.setTrigger("jump");
    animator.resetTrigger("jump");
    animator.setOverrideWeight2D(0.5);
    animator.setLayerWeight3D(0, 0.25);
    animator.setControllerLayerWeight(1, 0.75);
    camera.setFollowTarget(owner, "snap");
    camera.setFollowTarget(null);
    camera.snapFollow();
    camera.setFollowOffset([1, 2]);
    camera.setFollowBounds(null);
    const velocity = body.velocity, size = canvas.size;
    assert.deepEqual(velocity, [1, 2, 3]);
    assert.deepEqual(size, [1280, 720]);
    assert(Object.isFrozen(velocity) && Object.isFrozen(size));
    body.velocity = [2, 4, 6];
    body.addForce([0, 1, 0]);
    body.addImpulse([0, 0, 1]);
    const spot = { innerAngleDeg: 10, outerAngleDeg: 20, color: [1, 0.5, 0] };
    light.setSpot(spot);
    light.setIntensity2D(5);
    light.setOuterRadius2D(15);
    light.setShadows2D(true);
    light.setSpotAngles2D(15, 45);
    light.setShadowSoftness2D(0.5);
    light.setHeight2D(4);
    mesh.enabled = true;
    canvas.setInputEnabled(true);
    canvas.setModal(owner);
    canvas.setFocus(null);
    attached.delete("ParticleSystem3D");
    assert.equal(particles.play(), "TargetMissing");
    assert.deepEqual(calls, [
        [2, "getSourceOutputGroup"], [2, "getClipDuration2D"], [2, "setSourceOutputGroup", null], [2, "playOneShot2D", 0.25],
        [2, "setAnimatorFloat", "speed", 0.75], [2, "setAnimatorInt", "state", 3], [2, "setAnimatorBool", "ready", true],
        [2, "fireAnimatorTrigger", "jump"], [2, "resetAnimatorTrigger", "jump"], [2, "setAnimatorOverrideWeight", 0.5],
        [2, "setAnimatorLayerWeight3D", 0, 0.25], [2, "setLayerWeight", 1, 0.75], [2, "setCameraFollowTarget", owner, "snap"],
        [2, "setCameraFollowTarget", null, undefined], [2, "snapCameraFollow"], [2, "setCameraFollowOffset", [1, 2]], [2, "setCameraFollowBounds", null],
        [2, "getBodyVelocity3D"], [2, "getCanvasSize"], [2, "setBodyVelocity3D", [2, 4, 6]], [2, "addForce3D", [0, 1, 0]],
        [2, "addImpulse3D", [0, 0, 1]], [2, "setSpotLight", spot], [2, "setLightIntensity2D", 5], [2, "setLightOuterRadius2D", 15],
        [2, "setLightShadows2D", true], [2, "setLightSpotAngles2D", 15, 45], [2, "setLightShadowSoftness2D", 0.5], [2, "setLightHeight2D", 4],
        [2, "setMeshRendererEnabled", true], [2, "setCanvasInputEnabled", true],
        [2, "setCanvasModal", owner], [2, "setCanvasFocus", null], [2, "playParticles3D"],
    ]);

    attached.delete("Rigidbody3D");
    attached.delete("MeshRenderer");
    assert.throws(() => body.velocity, /Rigidbody3D no longer exists/);
    assert.throws(() => body.addForce([1, 0, 0]), /Rigidbody3D no longer exists/);
    assert.throws(() => mesh.enabled, /MeshRenderer no longer exists/);
    assert.throws(() => { mesh.enabled = true; }, /MeshRenderer no longer exists/);
    active = null;
    assert.throws(() => audio.playOneShot2D(), /No active callback/);
});

test("host_api exposes 2D lighting and reflection probe commands", async () => {
    const source = readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8");
    const factory = (0, eval)(source);
    const calls = [];
    const api = factory((token, op, target, value) => calls.push([token, op, target, value]), undefined, true);
    const owner = Object.freeze({ lo: 1, hi: 0 });
    const other = Object.freeze({ lo: 2, hi: 0 });
    const ctx = api.context(7, owner, 0, { dt: 0, fixedDt: 0, elapsed: 0, unscaledDt: 0, unscaledElapsed: 0, timeScale: 1, frame: 0 });

    api.global.setLightSpotAngles2D(other, 10, 40);
    api.global.setLightShadowSoftness2D(other, 1.2);
    api.global.setLightHeight2D(other, 8);
    api.global.requestReflectionProbeRender(other);
    ctx.setLightSpotAngles2D(other, 20, 60);
    ctx.setLightShadowSoftness2D(0.75);
    ctx.setLightHeight2D(3.5);
    ctx.requestReflectionProbeRender();
    ctx.requestReflectionProbeRender(other);

    assert.deepEqual(calls, [
        [0, "setLightSpotAngles2D", other, { innerAngleDeg: 10, outerAngleDeg: 40 }],
        [0, "setLightShadowSoftness2D", other, 1.2],
        [0, "setLightHeight2D", other, 8],
        [0, "requestReflectionProbeRender", other, true],
        [7, "setLightSpotAngles2D", other, { innerAngleDeg: 20, outerAngleDeg: 60 }],
        [7, "setLightShadowSoftness2D", owner, 0.75],
        [7, "setLightHeight2D", owner, 3.5],
        [7, "requestReflectionProbeRender", owner, true],
        [7, "requestReflectionProbeRender", other, true],
    ]);
});
