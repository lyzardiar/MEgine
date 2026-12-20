import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createNodes } from '../runtime/nodes.mjs';

function fixture() {
  const id = lo => ({ hi: 1, lo });
  const infos = [
    { name: 'list', active: true, children: [id(1), id(2)] },
    { name: 'item', active: false, children: [id(3)], parent: id(0) },
    { name: 'item', active: false, children: [], parent: id(0) },
    { name: 'icon', active: true, hasImage: true, parent: id(1) },
  ];
  const calls = [];
  const host = {
    getNodeInfo: e => infos[e.lo],
    setActive(e, active) { calls.push([e.lo, active]); infos[e.lo].active = active; },
  };
  const create = Function('return (' + createNodes.toString() + ')')();
  const nodes = create(() => host, { unscheduleAll() {} });
  return { ...nodes, calls, infos, parent: nodes.nodeFor(id(0)) };
}

test('prefab slots stay hidden during async work and publish their mounted components in order', async () => {
  const { parent, prefabPool, cc, calls, bindComponent, beginFrame } = fixture();
  class Icon extends cc.Component {}
  const [first, second] = parent.children;
  const icon = bindComponent(first, new Icon());
  const hooks = [];
  const prefab = prefabPool(parent, {
    name: 'reward',
    prepare(item, i) { hooks.push(['prepare', item.name, i]); },
    attach(item, i) { hooks.push(['attach', item.name, i]); },
  });
  assert.ok(prefab instanceof cc.Prefab);
  assert.ok(prefab instanceof cc.Asset);
  assert.equal(prefab.addRef().refCount, 1);
  assert.equal(prefab.decRef().refCount, 0);
  assert.equal(prefab.name, 'reward');
  assert.deepEqual(parent.children, []);
  assert.equal(parent.getComponentInChildren(Icon), null);
  const item = cc.instantiate(prefab);
  assert.equal(item, first);
  assert.equal(item.getComponent(Icon), icon);
  assert.equal(item.parent, null);
  assert.ok(item.active);
  item.Visible = false;
  item.Visible = true;
  assert.equal(item.getChildByName('icon').activeInHierarchy, false);
  await Promise.resolve();
  beginFrame();
  assert.deepEqual(calls, []);
  assert.throws(() => cc.instantiate(prefab), /previous/);
  assert.throws(() => parent.removeAllChildren(), /idle/);
  assert.throws(() => second.addChild(item), /pending/);
  parent.addChild(item);
  assert.equal(item.parent, parent);
  assert.deepEqual(parent.children, [first]);
  assert.equal(parent.getComponentInChildren(Icon), icon);
  assert.equal(item.getChildByName('icon').activeInHierarchy, true);
  const another = cc.instantiate(prefab);
  another.active = false;
  parent.addChild(another);
  assert.equal(another.active, false);
  assert.deepEqual(parent.children, [first, second]);
  assert.throws(() => cc.instantiate(prefab), /capacity/);
  assert.throws(() => parent.addChild(first), /pending/);
  assert.deepEqual(hooks.map(([step, , i]) => [step, i]),
    [['prepare', 0], ['attach', 0], ['prepare', 1], ['attach', 1]]);
  parent.removeAllChildren();
  assert.deepEqual(parent.children, []);
  assert.equal(item.parent, null);
  assert.deepEqual(calls, [[1, true], [2, false], [2, false], [1, false]]);
  assert.equal(cc.instantiate(prefab), first);
});

test('unregistered, invalid or cross-session prefab operations cannot modify arbitrary native nodes', () => {
  const { cc, parent, prefabPool, dispose, calls, infos } = fixture();
  assert.throws(() => parent.removeAllChildren(), /idle/);
  assert.throws(() => cc.instantiate(parent), /registered/);
  assert.throws(() => cc.instantiate(new cc.Prefab()), /registered/);
  infos[1].active = true;
  assert.throws(() => prefabPool(parent), /inactive/);
  infos[1].active = false;
  const prefab = prefabPool(parent);
  assert.throws(() => prefabPool(parent), /unused/);
  assert.throws(() => fixture().cc.instantiate(prefab), /registered/);
  assert.ok(cc.isValid(prefab));
  dispose();
  assert.equal(cc.isValid(prefab), false);
  assert.throws(() => cc.instantiate(prefab), /registered/);
  assert.deepEqual(calls, []);
});

test('refresh failures and cancelled pending nodes leave the next slot usable', () => {
  const { cc, parent, prefabPool, cancelPrefab, calls } = fixture();
  let fail = 0;
  const prefab = prefabPool(parent, {
    prepare() { if (++fail === 1) throw new Error('reset'); },
    attach() { if (fail === 2) throw new Error('bind'); },
  });
  assert.throws(() => cc.instantiate(prefab), /reset/);
  assert.throws(() => parent.addChild(cc.instantiate(prefab)), /bind/);
  const item = cc.instantiate(prefab);
  assert.equal(cancelPrefab(item), true);
  assert.equal(cancelPrefab(item), false);
  assert.throws(() => parent.addChild(item), /pending/);
  assert.deepEqual(calls, []);
  parent.addChild(cc.instantiate(prefab));
  assert.equal(cancelPrefab(item), false);
  assert.deepEqual(calls, [[1, true]]);
});
