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

test('LoadingPage rotates once per five seconds through nested targetless actions until stopped', () => {
    const { tween, tick } = createTweens();
    const label = { string: 'initial' };
    let refreshes = 0;
    const tips = tween(label).repeatForever(tween().delay(5).call(target => {
        assert.equal(target, label);
        target.string = String(++refreshes);
    })).start();
    tick(4.75);
    assert.equal(label.string, 'initial');
    tick(.25);
    assert.equal(label.string, '1');
    tick(16);
    assert.equal(label.string, '4');
    tips.stop().stop();
    tick(100);
    assert.equal(refreshes, 4);
});

test('cloud motion and page slides follow cubic easing before delayed completion', () => {
    for (const [easing, quarter, threeQuarters] of [
        ['cubicOut', 37, 63], ['cubicIn', 1, 27], ['cubicInOut', 4, 60],
    ]) {
        const { tween, tick } = createTweens();
        const cloud = { worldPosition: new Vec(0, 2, 3) };
        const calls = [];
        tween(cloud).to(1, { worldPosition: new Vec(64, 2, 3) }, { easing })
            .delay(.5).call(() => calls.push('resolve')).call(() => calls.push('close')).start();
        tick(.25);
        assert.equal(cloud.worldPosition.x, quarter);
        tick(.5);
        assert.equal(cloud.worldPosition.x, threeQuarters);
        tick(.25);
        assert.deepEqual(calls, []);
        tick(.5);
        tick(5);
        assert.deepEqual(calls, ['resolve', 'close']);
    }
});

test('BlackFG fade interpolates public color channels and preserves the color class', () => {
    class Color {
        #alpha;
        constructor(alpha) { this.#alpha = alpha; }
        get a() { return this.#alpha; }
        set a(value) { this.#alpha = value; }
        clone() { return new Color(this.a); }
    }
    const { tween, tick } = createTweens();
    const sprite = { color: new Color(255) };
    let completions = 0;
    const end = new Color(200);
    tween(sprite).set({ color: new Color(0) }).to(1, { color: end }).call(() => completions++).start();
    tick(.25);
    assert.ok(sprite.color instanceof Color);
    assert.equal(sprite.color.a, 50);
    tick(.75);
    assert.equal(sprite.color.a, 200);
    assert.equal(completions, 1);
});

test('Studio opacity updates precede callbacks and a stopped fade never completes', () => {
    const { tween, tick } = createTweens();
    const target = { opacity: 0 };
    const events = [];
    const first = tween(target).to(1, { opacity: 255 }, {
        onUpdate(component, ratio) {
            events.push([component.opacity, ratio]);
            first.stop().stop();
        },
        onComplete: () => assert.fail('cancelled'),
    }).call(() => assert.fail('cancelled')).start();
    tick(.5);
    tween(target).to(.5, { opacity: 1 }).call(() => events.push(target.opacity)).start();
    tick(5);
    assert.deepEqual(events, [[127.5, .5], 1]);
});

test('completion or failure of a stale run cannot remove a restart from its callback', () => {
    for (const fail of [false, true]) {
        const { tween, tick } = createTweens();
        const events = [];
        const action = tween({}).call(() => {
            events.push('first');
            if (events.length === 1) {
                action.start();
                if (fail) throw new Error('restarted');
            }
        }).call(() => events.push('last')).start();
        if (fail) assert.throws(() => tick(.5), /restarted/);
        else tick(.5);
        assert.deepEqual(events, ['first']);
        tick(.5);
        tick(.5);
        assert.deepEqual(events, ['first', 'first', 'last']);
    }
});

test('a burst of shared and retargeted tweens skips stale actions already in the current tick', () => {
    const { tween, Tween, tick } = createTweens();
    const a = {}, b = {}, seen = [];
    tween(a).call(() => {
        for (const action of group) action.target(b).start();
        Tween.stopAllByTarget(a);
    }).start();
    const group = Array.from({ length: 448 }, (_, i) =>
        tween(a).call(target => { assert.equal(target, b); seen.push(i); }).start());
    tick(0);
    assert.deepEqual(seen, []);
    for (let i = 0; i < group.length; i += 2) group[i].stop();
    tick(0);
    assert.deepEqual(seen, Array.from({ length: 224 }, (_, i) => i * 2 + 1));
});
