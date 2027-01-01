import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const hostSource = readFileSync(new URL("../src/host_api.js", import.meta.url), "utf8");
const sdkSource = readFileSync(new URL("../src/behaviour_sdk.js", import.meta.url), "utf8");
const {
    GameObject,
    RectTransform,
    CanvasGroup,
    Slider,
    Toggle,
    InputField,
    ProgressBar,
    Dropdown,
    Text,
    Image,
} = await import(`data:text/javascript;base64,${Buffer.from(sdkSource).toString("base64")}`);

function makeHost(initial = {}) {
    const calls = [];
    const responses = {
        getAnchoredPosition: [10, 20],
        getRectSizeDelta: [200, 80],
        getRectAnchorMin: [0, 0],
        getRectAnchorMax: [1, 0.5],
        getRectPivot: [0.5, 0.5],
        getRectRotation: 15,
        getCanvasGroupAlpha: 0.75,
        getCanvasGroupInteractable: true,
        getCanvasGroupBlocksRaycasts: false,
        getCanvasGroupIgnoreParentGroups: true,
        getSliderValue: 0.4,
        getSliderMinValue: 0,
        getSliderMaxValue: 100,
        getSliderInteractable: true,
        getToggleOn: true,
        getToggleInteractable: false,
        getInputFieldText: "hello",
        getInputFieldReadOnly: false,
        getInputFieldInteractable: true,
        getProgressBarValue: 50,
        getProgressBarNormalizedValue: 0.5,
        getProgressBarMinValue: 0,
        getProgressBarMaxValue: 100,
        getDropdownValue: 2,
        getDropdownInteractable: true,
        getText: "Score",
        getTextFontSize: 24,
        getTextRichText: true,
        getTextColor: [0.1, 0.2, 0.3, 1.0],
        getTextCharacterSpacing: 1.5,
        getImageFillAmount: 0.8,
        getImageColor: [1, 0.5, 0.25, 1],
        getImageFlipX: true,
        getImageFlipY: false,
        getImageCornerRadius: 8,
        getImageRaycastTarget: true,
        ...initial,
    };
    const factory = (0, eval)(hostSource);
    const api = factory((token, op, target, value, extra) => {
        calls.push([token, op, target, value, extra]);
        return op in responses ? responses[op] : undefined;
    }, () => {}, true);
    const entity = { lo: 12, hi: 0 };
    const ctx = api.context(9, entity, 1, { dt: 1 / 60, fixedDt: 1 / 60, elapsed: 0, frame: 1 });
    return { api, ctx, entity, calls };
}

function makeGameObject(ctx, entity, attached) {
    const wrappedCtx = {
        ...ctx,
        hasNativeComponent(target, kind) { return target === entity && attached.has(kind); },
    };
    return new GameObject(entity, { context: () => wrappedCtx, components: () => [] });
}

test("RectTransform and CanvasGroup wrappers read frozen snapshots and forward writes", () => {
    const { ctx, entity, calls } = makeHost();
    const attached = new Set(["RectTransform", "CanvasGroup"]);
    const go = makeGameObject(ctx, entity, attached);

    const rect = go.getComponent(RectTransform);
    assert.ok(rect instanceof RectTransform);
    for (const [prop, expected] of [
        ["anchoredPosition", [10, 20]],
        ["sizeDelta", [200, 80]],
        ["anchorMin", [0, 0]],
        ["anchorMax", [1, 0.5]],
        ["pivot", [0.5, 0.5]],
    ]) {
        const val = rect[prop];
        assert.deepEqual(val, expected);
        assert.ok(Object.isFrozen(val), `${prop} should be frozen`);
    }
    assert.equal(rect.rotation, 15);
    rect.anchoredPosition = [30, 40];
    rect.sizeDelta = [300, 100];
    rect.anchorMin = [0.25, 0.25];
    rect.anchorMax = [0.75, 0.75];
    rect.pivot = [0, 1];
    rect.rotation = 90;

    const group = go.getComponent(CanvasGroup);
    assert.ok(group instanceof CanvasGroup);
    assert.equal(group.alpha, 0.75);
    assert.equal(group.interactable, true);
    assert.equal(group.blocksRaycasts, false);
    assert.equal(group.ignoreParentGroups, true);
    group.alpha = 0.25;
    group.interactable = false;
    group.blocksRaycasts = true;
    group.ignoreParentGroups = false;

    const writes = calls.filter(c => c[1].startsWith("set")).map(c => [c[1], c[3]]);
    assert.deepEqual(writes, [
        ["setAnchoredPosition", [30, 40]],
        ["setRectSizeDelta", [300, 100]],
        ["setRectAnchorMin", [0.25, 0.25]],
        ["setRectAnchorMax", [0.75, 0.75]],
        ["setRectPivot", [0, 1]],
        ["setRectRotation", 90],
        ["setCanvasGroupAlpha", 0.25],
        ["setCanvasGroupInteractable", false],
        ["setCanvasGroupBlocksRaycasts", true],
        ["setCanvasGroupIgnoreParentGroups", false],
    ]);

    attached.delete("RectTransform");
    assert.throws(() => { rect.sizeDelta = [1, 1]; }, /RectTransform no longer exists/);
});

test("Slider, Toggle, InputField, ProgressBar, and Dropdown wrappers read and write properties", () => {
    const { ctx, entity, calls } = makeHost();
    const attached = new Set(["Slider", "Toggle", "InputField", "ProgressBar", "Dropdown"]);
    const go = makeGameObject(ctx, entity, attached);

    const slider = go.getComponent(Slider);
    assert.equal(slider.value, 0.4);
    assert.equal(slider.minValue, 0);
    assert.equal(slider.maxValue, 100);
    assert.equal(slider.interactable, true);
    slider.value = 25;
    slider.interactable = false;

    const toggle = go.getComponent(Toggle);
    assert.equal(toggle.isOn, true);
    assert.equal(toggle.interactable, false);
    toggle.isOn = false;
    toggle.interactable = true;

    const input = go.getComponent(InputField);
    assert.equal(input.text, "hello");
    assert.equal(input.readOnly, false);
    assert.equal(input.interactable, true);
    input.text = "world";
    input.readOnly = true;
    input.interactable = false;

    const bar = go.getComponent(ProgressBar);
    assert.equal(bar.value, 50);
    assert.equal(bar.normalizedValue, 0.5);
    assert.equal(bar.minValue, 0);
    assert.equal(bar.maxValue, 100);
    bar.value = 75;
    bar.minValue = 10;
    bar.maxValue = 200;

    const dropdown = go.getComponent(Dropdown);
    assert.equal(dropdown.value, 2);
    assert.equal(dropdown.interactable, true);
    dropdown.value = 1;
    dropdown.interactable = false;

    const writes = calls.filter(c => c[1].startsWith("set")).map(c => [c[1], c[3], c[4]]);
    assert.deepEqual(writes, [
        ["setSliderValue", 25, true],
        ["setSliderInteractable", false, undefined],
        ["setToggleOn", false, true],
        ["setToggleInteractable", true, undefined],
        ["setInputFieldText", "world", undefined],
        ["setInputFieldReadOnly", true, undefined],
        ["setInputFieldInteractable", false, undefined],
        ["setProgressBarValue", 75, undefined],
        ["setProgressBarMinValue", 10, undefined],
        ["setProgressBarMaxValue", 200, undefined],
        ["setDropdownValue", 1, true],
        ["setDropdownInteractable", false, undefined],
    ]);
});

test("Extended Text and Image wrappers read and write new properties", () => {
    const { ctx, entity, calls } = makeHost();
    const attached = new Set(["Text", "Image"]);
    const go = makeGameObject(ctx, entity, attached);

    const text = go.getComponent(Text);
    assert.equal(text.text, "Score");
    assert.equal(text.fontSize, 24);
    assert.equal(text.richText, true);
    assert.deepEqual(text.color, [0.1, 0.2, 0.3, 1.0]);
    assert.ok(Object.isFrozen(text.color));
    assert.equal(text.characterSpacing, 1.5);
    text.fontSize = 32;
    text.richText = false;
    text.color = [1, 1, 0, 1];
    text.characterSpacing = 2.5;

    const image = go.getComponent(Image);
    assert.equal(image.flipX, true);
    assert.equal(image.flipY, false);
    assert.equal(image.cornerRadius, 8);
    assert.equal(image.raycastTarget, true);
    image.flipX = false;
    image.flipY = true;
    image.cornerRadius = 12;
    image.raycastTarget = false;

    const writes = calls.filter(c => c[1].startsWith("set")).map(c => [c[1], c[3]]);
    assert.deepEqual(writes, [
        ["setTextFontSize", 32],
        ["setTextRichText", false],
        ["setTextColor", [1, 1, 0, 1]],
        ["setTextCharacterSpacing", 2.5],
        ["setImageFlipX", false],
        ["setImageFlipY", true],
        ["setImageCornerRadius", 12],
        ["setImageRaycastTarget", false],
    ]);
});
