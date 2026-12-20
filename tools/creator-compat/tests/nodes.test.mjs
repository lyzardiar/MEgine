import test from 'node:test';
import assert from 'node:assert/strict';
import { createNodes } from '../runtime/nodes.mjs';
import { createTweens } from '../runtime/tween.mjs';

const id = (lo, hi = 7) => ({ lo, hi });
function fixture() {
    const infos = [
        { name: 'pair', active: true, children: [id(1), id(2)], parent: null },
        { name: 'mask', active: false, children: [id(3)], parent: id(0), hasImage: true },
        { name: 'name', active: true, children: [], parent: id(0), hasText: true },
        { name: 'head', active: true, children: [], parent: id(1), hasText: true, hasImage: true },
    ];
    const calls = [];
    const trs = { position: [10, 11, 12], rotation: [0, 0, 0.6, 0.8], scale: [4, 5, 6] };
    const makeHost = tag => ({
        getNodeInfo: e => { calls.push([tag, 'info', e.lo]); return infos[e.lo] ?? null; },
        getTransform: () => trs,
        getAnchoredPosition: e => e.lo === 0 ? [30, 31] : null,
        getRectRotation: e => e.lo === 0 ? infos[0].rectRotation ?? 0 : null,
        getText: () => 'authored',
        getCanvasGroupAlpha: e => infos[e.lo]?.groupAlpha ?? null,
        ...Object.fromEntries(['setTransform', 'setAnchoredPosition', 'setRectRotation', 'setText', 'setImageSprite', 'setActive', 'setCanvasGroupAlpha', 'setImageColor', 'setTextColor']
            .map(op => [op, (e, value) => calls.push([tag, op, e.lo, value])])),
    });
    let current = makeHost(1);
    const clock = Object.fromEntries(['schedule', 'unschedule', 'unscheduleAll']
        .map(op => [op, (...args) => calls.push([op, ...args])]));
    // Match the compiler's isolation boundary: no module-level state is available.
    const factory = Function('return (' + createNodes.toString() + ')')();
    const api = factory(() => current, clock);
    return { ...api, root: api.nodeFor(id(0)), infos, calls, trs, next() {
        current = makeHost(2);
        api.beginFrame();
    } };
}

test('hierarchy identity, depth-first traversal and frame snapshot lifetime', () => {
    const { root, nodeFor, cc, infos, calls, next } = fixture();
    const [mask, name] = root.children;
    const head = root.getChildByPath('/mask/head');
    assert.equal(head.parent, mask);
    assert.equal(mask.parent, root);
    assert.equal(head, nodeFor(id(3)));
    assert.notEqual(head.uuid, nodeFor(id(3, 8)).uuid);
    assert.equal(root.getChildByPath('mask/missing'), null);
    assert.equal(root.getComponentInChildren(cc.Label).node, head);
    assert.deepEqual(root.getComponentsInChildren('cc.Label').map(c => c.node), [head, name]);
    mask.Visible = true;
    assert.equal(mask.active, true);
    assert.equal(calls.filter(c => c[1] === 'info' && c[2] === 1).length, 1);
    infos[3].children = [id(0)];
    next();
    assert.equal(mask.Visible, false);
    assert.equal(root.getComponentInChildren('missing'), null);
    assert.deepEqual(root.getComponentsInChildren(cc.Sprite).map(c => c.node), [mask, head]);
    mask.active = true;
    assert.deepEqual(calls.at(-1), [2, 'setActive', 1, true]);
});

test('UI anchor and local transform preserve each other across staged writes', () => {
    const { root, cc, calls, trs, next } = fixture();
    assert.deepEqual(root.position, cc.v3(30, 31, 12));
    root.setPosition(cc.v2(3, 4));
    assert.deepEqual(calls.at(-1), [1, 'setAnchoredPosition', 0, [3, 4]]);
    root.scale = cc.v3(0, -1, 1);
    assert.deepEqual(calls.at(-1)[3], { ...trs, scale: [0, -1, 1] });
    root.setPosition(8, 9, 7);
    assert.deepEqual(calls.at(-1)[3], { ...trs, position: [10, 11, 7], scale: [0, -1, 1] });
    assert.deepEqual(root.position.clone(), cc.v3(8, 9, 7));
    assert.deepEqual(root.scale, cc.v3(0, -1, 1));
    trs.scale = [0, -1, 1];
    next();
    assert.deepEqual(root.scale, cc.v3(0, -1, 1));
    const child = root.children[0];
    child.position = cc.v3(-4, 2, 8);
    assert.deepEqual(child.position, cc.v3(-4, 2, 8));
    assert.deepEqual(calls.at(-1), [2, 'setTransform', 1, { ...trs, position: [-4, 2, 8] }]);
});

test('field decorators receive distinct primitive type descriptors with falsy defaults', () => {
    const { cc } = fixture();
    for (const [name, initial] of Object.entries({ Integer: 0, Float: 0, Boolean: false, String: '' })) {
        const type = cc['CC' + name];
        assert.equal(type.name, name);
        assert.equal(String(type), name);
        assert.equal(type.default, initial);
    }
    assert.notEqual(cc.CCInteger, cc.CCFloat);
});

test('effects can choose a random generator without changing another component graph', () => {
    const a = fixture().cc, b = fixture().cc;
    const original = Math.random;
    const draws = [0, 0.5, 0.125, 0.999999];
    a.setRandGenerator(() => draws.shift());
    b.setRandGenerator(() => 0.75);
    assert.equal(a.random(), 0);
    assert.equal(a.randomRange(-3, 3), 0);
    assert.equal(a.randomRangeInt(-3, 3), -3);
    assert.equal(b.randomRange(10, 14), 13);
    assert.equal(a.randomRangeInt(0, 4), 3);
    assert.equal(draws.length, 0);
    assert.throws(() => b.setRandGenerator(null), /generator/);
    assert.equal(b.random(), 0.75);
    assert.equal(Math.random, original);
});

test('local getters return snapshots and reuse caller-owned vectors across anchored writes', () => {
    const { root, cc } = fixture();
    const start = root.getPosition();
    const scale = root.getScale();
    const out = cc.v3();
    root.setPosition(1, 3, -8);
    root.setScale(-1, 2, 3);
    assert.equal(root.getPosition(out), out);
    assert.deepEqual(out, cc.v3(1, 3, -8));
    assert.equal(root.getScale(out), out);
    assert.deepEqual(out, cc.v3(-1, 2, 3));
    assert.deepEqual(start, cc.v3(30, 31, 12));
    assert.deepEqual(scale, cc.v3(4, 5, 6));
    root.setPosition(start);
    start.x = out.y = 99;
    assert.deepEqual(root.position, cc.v3(30, 31, 12));
    assert.deepEqual(root.scale, cc.v3(-1, 2, 3));
    assert.deepEqual(root.children[0].getPosition(), cc.v3(10, 11, 12));
});

test('Node.angle reads and writes Canvas degrees independently of local transform and anchor', () => {
    const { root, cc, infos, calls, trs, next } = fixture();
    infos[0].rectRotation = 25;
    trs.rotation = [0, 0, 0, 1];
    assert.equal(root.angle, 25);
    root.angle = -450;
    assert.equal(root.angle, -450);
    assert.deepEqual(calls, [[1, 'setRectRotation', 0, -450]]);
    assert.deepEqual(root.position, cc.v3(30, 31, 12));
    const child = root.children[0];
    const point = child.worldPosition;
    assert.ok(Math.abs(point.x - 85) < 1e-8 && Math.abs(point.y + 9) < 1e-8);
    assert.throws(() => { root.angle = Infinity; }, /finite/);
    assert.throws(() => { child.angle = 90; }, /RectTransform/);
    assert.throws(() => child.angle, /RectTransform/);
    infos[0].rectRotation = 0;
    next();
    assert.equal(root.angle, 0);
    assert.deepEqual(child.worldPosition, cc.v3(70, 86, 84));
});

test('text, markup and sprite frame write through current host', () => {
    const { root, cc, calls, next } = fixture();
    const node = root.getChildByPath('mask/head');
    const text = node.getComponent(cc.RichText);
    text.string = '<color=#ffaa22>玩家</color>';
    assert.equal(node.getComponent('Label').string, text.string);
    assert.deepEqual(calls.at(-1), [1, 'setText', 3, text.string]);
    next();
    assert.equal(node.getComponent(cc.RichText), text);
    assert.equal(text.string, 'authored');
    const sprite = node.getComponent(cc.Sprite);
    const native = { spritePath: 'head.png', spriteGuid: 'abc', spriteSliceId: 'head' };
    sprite.spriteFrame = new cc.SpriteFrame(native);
    assert.deepEqual(calls.at(-1), [2, 'setImageSprite', 3, native]);
    assert.equal(node.getComponent('cc.Sprite').spriteFrame, sprite.spriteFrame);
    sprite.spriteFrame = null;
    assert.deepEqual(calls.at(-1), [2, 'setImageSprite', 3, null]);
});

test('bound components preserve identity and schedule using their own receiver', () => {
    const { cc, root, bindComponent, calls, dispose, nodeFor } = fixture();
    class Skeleton extends cc.Component {}
    const owner = bindComponent(root, new Skeleton());
    assert.equal(owner.node, root);
    bindComponent(root, owner);
    assert.deepEqual(owner.getComponents(Skeleton), [owner]);
    assert.equal(root.getComponent('Skeleton'), owner);
    const fn = () => {};
    owner.schedule(fn, 1);
    owner.scheduleOnce(fn, 3);
    owner.unschedule(fn);
    owner.unscheduleAllCallbacks();
    assert.deepEqual(calls.slice(-4), [
        ['schedule', owner, fn, 1, Infinity, 0], ['schedule', owner, fn, 0, 0, 3],
        ['unschedule', owner, fn], ['unscheduleAll', owner],
    ]);
    dispose();
    assert.equal(nodeFor(id(0)), null);
    assert.throws(() => root.children, /disposed/);
});

test('StudioComponent opacity tweens share the imported CanvasGroup', () => {
    const { root, cc, infos, calls, next } = fixture();
    infos[0].groupAlpha = 0;
    const opacity = root.getComponent(cc.UIOpacity);
    assert.equal(root.addComponent(cc.UIOpacity), opacity);
    assert.deepEqual(root.getComponents(cc.Component), [opacity]);
    assert.equal(opacity.opacity, 0);
    opacity.opacity = 64;
    assert.deepEqual(calls.at(-1), [1, 'setCanvasGroupAlpha', 0, 64 / 255]);
    assert.equal(opacity.opacity, 64);
    opacity.opacity = 300;
    assert.equal(opacity.opacity, 255);
    infos[0].groupAlpha = 0.5;
    next();
    assert.equal(opacity.opacity, 127.5);
    const child = root.children[0];
    assert.equal(child.getComponent('cc.UIOpacity'), null);
    assert.throws(() => child.addComponent(cc.UIOpacity), /CanvasGroup/);
    assert.throws(() => root.addComponent(cc.Label), /Unsupported addComponent/);
});

test('BlackFG reads imported image alpha and writes normalized RGBA', () => {
    const { root, cc, infos, calls, next } = fixture();
    infos[1].imageColor = [0, 0.5, 0.75, 1];
    const sprite = root.children[0].getComponent(cc.Sprite);
    assert.deepEqual(sprite.color, cc.color(0, 128, 191, 255));
    sprite.color = cc.color(255, 255, 255, sprite.color.a > 200 ? 0 : 255);
    assert.deepEqual(calls.at(-1), [1, 'setImageColor', 1, [1, 1, 1, 0]]);
    assert.equal(sprite.color.clone().a, 0);
    sprite.color = new cc.Color(-1, 128, 400, 100.4);
    assert.deepEqual(calls.at(-1)[3], [0, 128 / 255, 1, 100 / 255]);
    infos[1].imageColor = [0, 0, 0, 0.25];
    next();
    assert.equal(sprite.color.a, 64);
    const tags = { battle: 'battle', guide: 'guide' };
    assert.equal(cc.Enum(tags), tags);
    const modes = cc.Enum({ First: -1, Second: -1, Fifth: 5 });
    assert.equal(modes.Second, 1);
    assert.equal(modes[5], 'Fifth');
    assert.equal(cc.clamp(101, 0, 99), 99);
});

test('Color.lerp supports in-place updates, output aliases and floating color-like objects', () => {
    const { cc } = fixture();
    const start = cc.color(0, 255, 2, 1);
    const end = cc.color(255, 255, 3, 0);
    const plain = {};
    assert.equal(cc.Color.lerp(plain, start, end, 0.5), plain);
    assert.deepEqual(plain, { r: 127.5, g: 255, b: 2.5, a: 0.5 });
    const receiver = start.clone();
    assert.equal(receiver.lerp(end, 0.5), receiver);
    assert.deepEqual(receiver, cc.color(128, 255, 2, 0));
    assert.equal(cc.Color.lerp(end, start, end, 2), end);
    assert.deepEqual(end, cc.color(255, 255, 4, 0));
    assert.deepEqual(start, cc.color(0, 255, 2, 1));
});

test('a looping button pulse writes sprite tints and stops on navigation', () => {
    const { cc, root, calls } = fixture();
    const { tween, Tween, tick } = createTweens();
    const arrow = root.getChildByName('mask').getComponent(cc.Sprite);
    const tint = new cc.Color(), green = cc.color(65, 255, 65);
    const blend = (a, b) => ({ onUpdate(target, ratio) {
        cc.Color.lerp(tint, a, b, ratio);
        target.color = tint;
    } });
    tween(arrow).to(.5, {}, blend(cc.Color.WHITE, green))
        .to(.5, {}, blend(green, cc.Color.WHITE)).union().repeatForever().start();
    for (const red of [160, 65, 160, 255, 160]) {
        tick(.25);
        assert.deepEqual(calls.at(-1), [1, 'setImageColor', 1, [red / 255, 1, red / 255, 1]]);
    }
    Tween.stopAllByTarget(arrow);
    const count = calls.length;
    tick(.5);
    assert.equal(calls.length, count);
});

test('graphic visibility preserves independent tint, children and text aliases across frames', () => {
    const { root, cc, infos, calls, next } = fixture();
    const node = root.getChildByPath('mask/head');
    infos[3].textColor = [1, .4, 0, .725];
    infos[3].imageColor = [.123, .45, .67, .89];
    const sprite = node.getComponent(cc.Sprite);
    const label = node.getComponent(cc.Label), rich = node.getComponent(cc.RichText);
    assert.ok(sprite.enabled && label.enabled && rich.enabled);
    sprite.enabled = false;
    assert.deepEqual(calls.at(-1), [1, 'setImageColor', 3, [.123, .45, .67, 0]]);
    assert.ok(label.enabled && !sprite.enabled && node.active);
    const count = calls.length;
    sprite.enabled = false;
    assert.equal(calls.length, count);
    rich.enabled = false;
    assert.deepEqual(calls.at(-1), [1, 'setTextColor', 3, [1, .4, 0, 0]]);
    assert.equal(label.enabled, false);
    infos[3].imageColor = [.123, .45, .67, 0];
    next();
    label.color = cc.color(2, 10, 77, 23);
    assert.deepEqual(rich.color, cc.color(2, 10, 77, 23));
    assert.equal(calls.filter(c => c[1] === 'setTextColor').length, 1);
    label.enabled = true;
    assert.deepEqual(calls.at(-1), [2, 'setTextColor', 3, [2/255, 10/255, 77/255, 23/255]]);
    assert.ok(rich.enabled && !sprite.enabled);
    sprite.enabled = true;
    assert.deepEqual(calls.at(-1), [2, 'setImageColor', 3, [.123, .45, .67, .89]]);
    assert.equal(calls.some(c => c[1] === 'setActive'), false);
});

test('countdown Label and RichText share native text tint without changing the image', () => {
    const { root, cc, infos, calls, next } = fixture();
    const node = root.getChildByPath('mask/head');
    infos[3].textColor = [1, 0.25, 0.5, 0.75];
    infos[3].imageColor = [0, 0, 0, 1];
    const label = node.getComponent(cc.Label), rich = node.getComponent(cc.RichText);
    assert.deepEqual(label.color, cc.color(255, 64, 128, 191));
    label.color = cc.Color.WHITE;
    assert.deepEqual(calls.at(-1), [1, 'setTextColor', 3, [1, 1, 1, 1]]);
    assert.deepEqual(rich.color, cc.Color.WHITE);
    rich.color = cc.color(0, 500, -20, 0);
    assert.deepEqual(calls.at(-1), [1, 'setTextColor', 3, [0, 1, 0, 0]]);
    assert.deepEqual(label.color, cc.color(0, 255, 0, 0));
    assert.deepEqual(node.getComponent(cc.Sprite).color, cc.Color.BLACK);
    infos[3].textColor = [0, 0, 0, 1];
    next();
    assert.deepEqual(label.color, cc.Color.BLACK);
    assert.throws(() => { label.color = cc.color(NaN, 0, 0); }, /finite/);
});

test('Cloud worldPosition follows translated and scaled UI ancestors with staged writes', () => {
    const { root, cc, trs, infos, next } = fixture();
    trs.rotation = [0, 0, 0, 1];
    root.setPosition(12, 10, 3);
    root.setScale(-2, 2, 1);
    const parent = root.children[0], child = parent.children[0];
    parent.position = cc.v3(2, 4, 1);
    parent.scale = cc.v3(3, 0.5, 2);
    child.position = cc.v3(1, -6, 4);
    const out = cc.v3();
    assert.equal(child.getWorldPosition(out), out);
    assert.deepEqual(out, cc.v3(2, 12, 12));
    child.worldPosition = cc.v3(20, 9, 16);
    assert.deepEqual(child.position, cc.v3(-2, -9, 6));
    child.setWorldPosition(2, 12);
    assert.deepEqual(child.worldPosition, cc.v3(2, 12, 16));
    parent.scale = cc.v3(0, 1, 1);
    assert.throws(() => child.setWorldPosition(1, 2, 3), /zero-scale/);
    trs.rotation = [0.6, 0, 0, 0.8];
    next();
    assert.throws(() => child.worldPosition, /planar rotation/);
    trs.rotation = [0, 0, 0, 1];
    infos[0].parent = child.entity;
    next();
    assert.throws(() => child.worldPosition, /Cycle/);
});

test('Canvas point conversions follow nested rotations, negative scale and staged pivot positions', () => {
    const { root, cc, trs } = fixture();
    const parent = root.children[0], child = parent.children[0];
    // Both representations can exist in the native file. Only the current
    // RectTransform is authoritative for Canvas nodes.
    trs.rotation = [0, 0, Math.SQRT1_2, Math.SQRT1_2];
    root.position = cc.v3(7, -4, -3);
    root.scale = cc.v3(2, -3, 2);
    root.angle = -90;
    parent.position = cc.v3(10, 11, 4);
    parent.scale = cc.v3(-2, 3, 2);
    child.position = cc.v3(-1, 3, 7);
    // Parent rotates +90 to (1,13,18). Root rotates -90 to (-32,-6,33).
    function near(actual, x, y, z) {
        assert.ok(Math.hypot(actual.x - x, actual.y - y, actual.z - z) < 1e-8, JSON.stringify(actual));
    }
    near(child.worldPosition, -32, -6, 33);
    const ui = new cc.UITransform();
    ui.node = parent;
    const local = cc.v3(-1, 3, 7);
    const result = cc.v3();
    assert.equal(ui.convertToWorldSpaceAR(local, result), result);
    near(result, -32, -6, 33);
    assert.equal(ui.convertToNodeSpaceAR(result, result), result);
    near(result, -1, 3, 7);
    near(local, -1, 3, 7);
    child.setWorldPosition(10, 11, 12);
    near(child.worldPosition, 10, 11, 12);
    child.setWorldPosition(15, 20);
    near(child.worldPosition, 15, 20, 12);
    root.angle = 0;
    near(ui.convertToWorldSpaceAR(local), 9, -43, 33);
    parent.scale = cc.v3(0, 1, 1);
    assert.throws(() => ui.convertToNodeSpaceAR(local), /zero-scale/);
    assert.throws(() => child.setWorldPosition(local), /zero-scale/);
});

test('async sprite callbacks can check node and component lifetime independently of active state', () => {
    const { cc, root, infos, beginFrame, bindComponent, dispose } = fixture();
    const mask = root.getChildByName('mask');
    const sprite = mask.getComponent(cc.Sprite);
    const component = bindComponent(mask, new cc.Component());
    assert.equal(mask.active, false);
    assert.ok(mask.isValid && sprite.isValid && cc.isValid(component));
    assert.equal(cc.isValid(null), false);
    infos[1].hasImage = false;
    beginFrame();
    assert.equal(cc.isValid(sprite), false);
    assert.ok(mask.isValid && component.isValid);
    infos[1] = null;
    beginFrame();
    assert.equal(mask.isValid, false);
    assert.equal(component.isValid, false);
    dispose();
    assert.equal(cc.isValid(root), false);
});

test('Vec2 supports projectile direction and zero-length vectors without modifying inputs', () => {
    const { v2, Vec2 } = createNodes(null, null).cc;
    const from = v2(1, 8), to = v2(4, 4);
    assert.equal(Vec2.distance(from, to), 5);
    const dir = to.clone().subtract(from);
    assert.equal(dir.lengthSqr(), 25);
    assert.equal(dir.normalize(), dir);
    assert.ok(Math.abs(dir.x - 0.6) < 1e-12);
    assert.equal(dir.y, -0.8);
    assert.ok(Vec2.distance(dir.multiplyScalar(5).add(from), to) < 1e-12);
    assert.deepEqual(from, v2(1, 8));
    assert.deepEqual(to, v2(4, 4));
    assert.deepEqual(v2().normalize(), v2(0, 0));
    assert.equal(v2().angle(to), 0);
    assert.equal(v2(0, 1).angle(v2(1, 0)), Math.PI / 2);
    assert.equal(v2(0, 1).cross(v2(1, 0)), -1);
});

function listLayout() {
    const sizes = [[200, 180, .5, 1], [40, 12, 0, .5], [20, 15, .5, .5], [16, 20, 1, 1]];
    const positions = [[0, 0], [7, 9], [7, 10], [7, 11]];
    const active = [true, true, true, true], writes = [];
    const host = {
        getNodeInfo: ({ lo }) => ({
            active: active[lo], children: lo ? [] : [id(1), id(2), id(3)],
            parent: lo ? id(0) : null, name: 'row-' + lo,
        }),
        getFixedRect: e => sizes[e.lo], setFixedRect: (e, size) => { sizes[e.lo] = size; writes.push(e.lo); },
        getAnchoredPosition: e => positions[e.lo],
        setAnchoredPosition: (e, pos) => { positions[e.lo] = pos; writes.push(e.lo); },
        getTransform: e => ({ position: [0, 0, 4], scale: e.lo === 1 ? [-2, 1, 1] : [1, 1, 1] }),
        setActive: (e, value) => { active[e.lo] = value; },
    };
    const api = createNodes(() => host, { unscheduleAll() {} });
    const root = api.nodeFor(id(0));
    const layout = root.addComponent(api.cc.Layout);
    assert.equal(root.getComponent('cc.Layout'), layout);
    assert.throws(() => root.addComponent('cc.Layout'), /Duplicate/);
    return { ...api, layout, root, sizes, positions, writes };
}

test('attached Layout sizes the container around active rows and preserves cross-axis positions', () => {
    const { root, layout, sizes, positions, writes, cc, flushLayouts, beginFrame } = listLayout();
    const { Layout } = cc;
    Object.assign(layout, { type: Layout.Type.VERTICAL, resizeMode: Layout.ResizeMode.CONTAINER,
        paddingTop: 4, paddingBottom: 8, spacingY: 3 });
    root.children[1].active = false;
    flushLayouts();
    assert.deepEqual(sizes[0], [200, 47, .5, 1]);
    assert.deepEqual(positions.slice(1), [[7, -10], [7, 10], [7, -19]]);
    writes.length = 0;
    beginFrame();
    flushLayouts();
    assert.deepEqual(writes, []);
    layout.enabled = false;
    root.children[1].active = true;
    flushLayouts();
    assert.deepEqual(writes, []);
    Object.assign(layout, { type: Layout.Type.HORIZONTAL, enabled: true, spacingX: 4,
        affectedByScale: true, horizontalDirection: Layout.HorizontalDirection.RIGHT_TO_LEFT });
    layout.updateLayout();
    assert.equal(sizes[0][0], 124);
    assert.deepEqual(positions.slice(1), [[62, -10], [-32, 10], [-46, -19]]);
});

test('fixed-column grids arrange native children, handle reversed flow and validate constraints', () => {
    const { layout, sizes, positions, cc: { Layout }, flushLayouts } = listLayout();
    Object.assign(layout, { type: Layout.Type.GRID, resizeMode: Layout.ResizeMode.CHILDREN,
        constraint: Layout.Constraint.FIXED_COL, constraintNum: 2, spacingX: 5, spacingY: 2,
        cellSize: { width: 30, height: 30 } });
    layout.updateLayout();
    assert.deepEqual(sizes.slice(1).map(s => s.slice(0, 2)), [[30, 30], [30, 30], [30, 30]]);
    assert.deepEqual(positions.slice(1), [[-100, -15], [-50, -15], [-70, -32]]);
    layout.resizeMode = Layout.ResizeMode.CONTAINER;
    layout.startAxis = Layout.AxisDirection.VERTICAL;
    layout.verticalDirection = Layout.VerticalDirection.BOTTOM_TO_TOP;
    flushLayouts();
    assert.equal(sizes[0][0], 65);
    assert.deepEqual(positions.slice(1), [[-32.5, -165], [-17.5, -133], [32.5, -150]]);
    layout.constraintNum = 0;
    assert.throws(() => flushLayouts(), /constraintNum/);
});

function fixedFixture() {
    const writes = [];
    let stored = Object.freeze([120, 60, 0.5, 0.5]);
    const host = {
        getNodeInfo: () => ({ name: 'unit', active: true, children: [] }),
        getFixedRect: which => which.lo === 0 ? stored : null,
        setFixedRect: (target, row) => writes.push([target.lo, ...row]),
        getAnchoredPosition: () => [100, 200],
        getRectRotation: () => 90,
        getTransform: () => ({ position: [0, 0, 0], rotation: [0, 0, 0, 1], scale: [-2, 1, 1] }),
    };
    const api = createNodes(() => host, { unscheduleAll() {} });
    return { ...api, writes, node: api.nodeFor(id(0)), commit(row) {
        stored = row;
        api.beginFrame();
    } };
}

test('fixed UITransform uses parent coordinates with rotation, signed scale and an off-center pivot', () => {
    const { cc, node, nodeFor, writes, commit } = fixedFixture();
    const rect = node.getComponent(cc.UITransform);
    assert.equal(rect, node.getComponent('cc.UITransform'));
    assert.equal(nodeFor(id(1)).getComponent(cc.UITransform), null);
    assert.deepEqual(rect.contentSize, cc.size(120, 60));
    rect.setContentSize(cc.size(100, 50));
    rect.setAnchorPoint(cc.v2(0.25, 1));
    assert.equal(rect.width, 100);
    assert.equal(rect.anchorY, 1);
    assert.deepEqual(rect.anchorPoint, cc.v2(0.25, 1));
    assert.deepEqual(writes, [[0, 100, 50, 0.5, 0.5], [0, 100, 50, 0.25, 1]]);
    const box = rect.getBoundingBox();
    for (const [actual, expected] of [[box.xMin, 100], [box.xMax, 150], [box.yMin, 50], [box.yMax, 250]]) {
        assert.ok(Math.abs(actual - expected) < 1e-6);
    }
    assert.ok(box.contains(box.center));
    rect.contentSize = cc.size(100, 50);
    assert.equal(writes.length, 2);
    commit([88, 66, 0.75, 0.25]);
    assert.equal(rect.height, 66);
    assert.equal(rect.anchorX, 0.75);
    assert.equal(cc.isValid(rect), true);
    commit(null);
    assert.equal(cc.isValid(rect), false);
    assert.throws(() => rect.setContentSize(10, 5), /fixed RectTransforms/);
});

test('UITransform rejects invalid sizes and anchors before staging and keeps its last valid snapshot', () => {
    const { cc, node, writes } = fixedFixture();
    const rect = node.getComponent(cc.UITransform);
    rect.width = 0;
    rect.anchorX = 0;
    assert.throws(() => { rect.width = -1; }, /Invalid/);
    assert.throws(() => rect.setContentSize(8, Infinity), /Invalid/);
    assert.throws(() => rect.setAnchorPoint(1.00000000001, 0), /Invalid/);
    assert.throws(() => { rect.anchorY = NaN; }, /Invalid/);
    assert.deepEqual(writes, [[0, 0, 60, 0.5, 0.5], [0, 0, 60, 0, 0.5]]);
    assert.deepEqual(rect.contentSize, cc.size(0, 60));
    assert.deepEqual(rect.anchorPoint, cc.v2(0, 0.5));
});

test('Canvas accepts local Z quaternions, copies values and rejects tilt before writing', () => {
    const { root, cc, calls } = fixture();
    const { Quat, quat, Vec3 } = cc;
    assert.deepEqual(root.rotation, new Quat(0, 0, 0, 1));
    const original = root.rotation.clone(), out = quat();
    assert.equal(Quat.fromEuler(out, 0, 0, -90), out);
    root.rotation = out;
    assert.equal(root.angle, -90);
    out.set(0, 0, 0, 1);
    assert.equal(root.getRotation(out), out);
    assert.ok(Math.abs(out.z + Math.SQRT1_2) < 1e-6);
    assert.ok(Math.abs(out.w - Math.SQRT1_2) < 1e-6);
    assert.deepEqual(root.eulerAngles, new Vec3(0, 0, -90));
    root.setRotation(0, 0, 2, 2);
    assert.equal(root.angle, 90);
    root.setRotationFromEuler(0, 0, 15);
    assert.equal(root.angle, 15);
    root.eulerAngles = new Vec3(0, 0, 35);
    assert.equal(root.angle, 35);
    root.setRotation(original);
    assert.equal(root.angle, 0);
    const before = calls.length;
    assert.throws(() => root.setRotation(Quat.fromEuler(quat(), 30, 0, 0)), /Canvas Z/);
    assert.throws(() => root.setRotationFromEuler(0, 45, 0), /Canvas Z/);
    assert.throws(() => root.setRotation(0, 0, 0, 0), /Canvas Z/);
    assert.throws(() => root.setRotation(0, 0, NaN, 1), /Canvas Z/);
    assert.equal(calls.length, before);
    assert.throws(() => root.children[0].setRotation(original), /RectTransform/);
});

test('combined translation and rotation tween can repeat, stop and restore an imported pose', () => {
    const { root, cc } = fixture();
    const { tick, tween } = createTweens();
    const rotate = degrees => cc.Quat.fromEuler(cc.quat(), 0, 0, degrees);
    root.angle = -14;
    const start = root.position.clone(), pose = root.rotation.clone();
    const motion = tween(root)
        .to(.1, { position: new cc.Vec3(36, 31, 12), rotation: rotate(6) })
        .to(.1, { position: start, rotation: rotate(-14) })
        .delay(.1).union().repeatForever().start();
    tick(.05);
    assert.equal(root.position.x, 33);
    assert.ok(Math.abs(root.angle + 4) < 1e-5);
    tick(.05);
    assert.equal(root.angle, 6);
    tick(.3);
    assert.equal(root.angle, 6);
    motion.stop();
    root.setRotation(pose);
    root.setPosition(start);
    tick(1);
    assert.equal(root.angle, -14);
    assert.deepEqual(root.position, start);
});

test('visible size uses the nearest Canvas, returns a value copy and tracks resize', () => {
    const sizes = [null, [400, 900], [800, 900]];
    let reads = 0;
    const context = {
        entity: id(0),
        getNodeInfo: e => ({ parent: e.lo === 2 ? null : id(e.lo + 1) }),
        getCanvasSize: e => { reads++; return sizes[e.lo]; },
    };
    const { cc, beginFrame } = createNodes(() => context, {});
    const result = cc.view.getVisibleSize();
    assert.deepEqual(result, cc.size(400, 900));
    result.width = 0;
    assert.equal(cc.view.getVisibleSize().width, 400);
    assert.equal(reads, 2);
    sizes[1] = null;
    sizes[2] = [1350.5, 720];
    beginFrame();
    assert.deepEqual(cc.view.getVisibleSize(), cc.size(1350.5, 720));
    sizes[2] = null;
    beginFrame();
    assert.throws(() => cc.view.getVisibleSize(), /resolved Canvas/);
});

test('visible size rejects invalid layouts and cyclic parents instead of inventing a viewport', () => {
    const context = { entity: id(1), getNodeInfo: () => ({ parent: id(1) }) };
    const { cc } = createNodes(() => context, {});
    assert.throws(() => cc.view.getVisibleSize(), /active Canvas/);
    context.getCanvasSize = () => [0, 600];
    assert.throws(() => cc.view.getVisibleSize(), /Invalid Canvas/);
    context.getCanvasSize = () => null;
    assert.throws(() => cc.view.getVisibleSize(), /Cycle/);
});

test('event targets deduplicate listeners and allow mutations and re-entry during dispatch', () => {
    const { root, cc, dispose } = fixture();
    const log = [], first = { id: 1 }, second = { id: 2 };
    function record(value) { log.push([this.id, value]); }
    const extra = value => log.push(['extra', value]);
    assert.ok(root instanceof cc.EventTarget);
    root.once('hit', function(value) {
        log.push(['once', value]);
        root.off('hit', record, second);
        root.on('hit', extra);
        root.emit('hit', 'inner');
    });
    assert.equal(root.on('hit', record, first), record);
    root.on('hit', record, first);
    root.on('hit', record, second);
    root.on('leave', record, first);
    root.emit('hit', 'outer');
    assert.deepEqual(log, [['once', 'outer'], [1, 'inner'], ['extra', 'inner'], [1, 'outer']]);
    assert.ok(root.hasEventListener('hit', record, first));
    root.targetOff(first);
    assert.ok(!root.hasEventListener('leave'));
    assert.ok(!root.hasEventListener('hit', record, first));
    assert.ok(root.hasEventListener('hit'));
    root.off('hit');
    assert.ok(!root.hasEventListener('hit'));
    const bus = new cc.EventTarget();
    bus.on('end', record, second);
    root.on('end', record, first);
    dispose();
    bus.emit('end', 3);
    root.emit('end', 4);
    assert.equal(log.length, 4);
    assert.ok(!root.hasEventListener('end'));
});

test('events skip destroyed Node targets and cancel pending callbacks on off(type)', () => {
    const { infos, root, nodeFor } = fixture();
    const log = [], removed = nodeFor(id(3));
    const listener = () => log.push('invalid');
    root.on('x', listener, removed);
    root.on('x', () => { log.push('stop'); root.off('x'); });
    root.on('x', () => log.push('late'));
    infos.pop();
    root.emit('x');
    assert.deepEqual(log, ['stop']);
    assert.ok(!root.hasEventListener('x'));
});
