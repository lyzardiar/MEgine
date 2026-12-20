import test from 'node:test';
import assert from 'node:assert/strict';
import { createTweens } from '../runtime/tween.mjs';

class Vec {
    constructor(x, y, z) { Object.assign(this, { x, y, z }); }
    clone() { return new Vec(this.x, this.y, this.z); }
}

test('PairPage card flip updates vector setters and resolves once after a delayed fade', async () => {
    const { tween, tick } = (0, eval)('(' + createTweens.toString() + ')')();
    const node = { scale: new Vec(1, 1, 1) };
    let calls = 0;
    const end = new Promise(resolve => {
        tween(node).delay(1).to(2, { scale: new Vec(0, 1, 1) }, { easing: 'fade' })
            .call(() => { calls++; resolve(); }).start();
    });
    tick(1.5);
    assert.deepEqual(node.scale, new Vec(0.896484375, 1, 1));
    tick(2);
    await end;
    tick(5);
    assert.equal(calls, 1);
    assert.deepEqual(node.scale, new Vec(0, 1, 1));
});

test('PairPage label loop consumes overshoot and can be stopped by target', () => {
    const { tween, Tween, tick } = createTweens();
    const node = { y: 0 };
    tween(node).to(.25, { y: 20 }).to(.25, { y: 0 }).delay(3.5).union().repeatForever().start();
    tick(8.125);
    assert.equal(node.y, 10);
    Tween.stopAllByTarget(node);
    tick(1);
    assert.equal(node.y, 10);
});

test('parallel, relative repeats, instant sets and callbacks share one timeline', () => {
    const { tween, tick } = createTweens();
    const node = { x: 0, y: 0 };
    tween(node).set({ x: 1 }).parallel(tween().by(1, { x: 2 }).repeat(2), tween().to(3, { y: 3 }))
        .then(tween().by(1, { x: 4 })).start();
    tick(3.5);
    assert.deepEqual(node, { x: 7, y: 3 });
    tick(.5);
    assert.equal(node.x, 9);
});

test('instant forever yields and stopping inside a callback skips remaining work', () => {
    const { tween, Tween, tick, dispose } = createTweens();
    const node = {};
    let calls = 0;
    tween(node).call(() => calls++).repeatForever().start();
    tween(node).call(() => Tween.stopAllByTarget(node)).call(() => assert.fail()).start();
    tick(0);
    tick(5);
    assert.equal(calls, 1);
    tween(node).call(() => calls++).repeat(3).start();
    tick(0);
    assert.equal(calls, 4);
    tween(node).call(() => assert.fail()).start();
    dispose();
    tick(1);
});
