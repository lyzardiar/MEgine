import test from 'node:test';
import assert from 'node:assert/strict';
import { createNodes } from '../runtime/nodes.mjs';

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
        getText: () => 'authored',
        ...Object.fromEntries(['setTransform', 'setAnchoredPosition', 'setText', 'setImageSprite', 'setActive']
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
    assert.deepEqual(calls.at(-1)[3], { ...trs, scale: [0.002, -1, 1] });
    root.setPosition(8, 9, 7);
    assert.deepEqual(calls.at(-1)[3], { ...trs, position: [10, 11, 7], scale: [0.002, -1, 1] });
    assert.deepEqual(root.position.clone(), cc.v3(8, 9, 7));
    assert.deepEqual(root.scale, cc.v3(0, -1, 1));
    trs.scale = [Math.fround(0.002), -1, 1];
    next();
    assert.deepEqual(root.scale, cc.v3(0, -1, 1));
    const child = root.children[0];
    child.position = cc.v3(-4, 2, 8);
    assert.deepEqual(child.position, cc.v3(-4, 2, 8));
    assert.deepEqual(calls.at(-1), [2, 'setTransform', 1, { ...trs, position: [-4, 2, 8] }]);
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
