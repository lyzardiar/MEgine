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
    { name: 'storage', active: false, children: [] },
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

test('recycling pools support out-of-order requests, reuse and a detached inactive parent', async () => {
  const { cc, parent, nodeFor, prefabPool, calls, infos, beginFrame, dispose } = fixture();
  const storage = nodeFor({ hi:1, lo:4 });
  const [a,b] = parent.children;
  const prefab = prefabPool(parent, { name:'impact', recycleHost:storage });
  assert.throws(() => parent.addChild(b), /issued/);
  const issued = await Promise.all([Promise.resolve(cc.instantiate(prefab)), Promise.resolve(cc.instantiate(prefab))]);
  assert.deepEqual(issued, [a,b]);
  assert.throws(() => cc.instantiate(prefab), /capacity/);
  assert.deepEqual(calls, []);
  assert.equal(a.parent, null);
  assert.equal(a.activeInHierarchy, false);
  parent.addChild(b);
  storage.addChild(a);
  assert.deepEqual(parent.children, [b]);
  assert.deepEqual(storage.children, [a]);
  assert.equal(a.parent, storage);
  assert.equal(a.active, true);
  assert.equal(infos[1].active, false);
  assert.equal(a.getChildByName('icon').activeInHierarchy, false);
  beginFrame();
  parent.addChild(a);
  assert.equal(a.parent, parent);
  assert.equal(a.getChildByName('icon').activeInHierarchy, true);
  assert.deepEqual(parent.children, [a,b]);
  for (let i=0; i<500; i++) {
    const node = (i % 2) ? a : b;
    storage.addChild(node);
    node.Visible = false;
    assert.equal(parent.children.length, 1);
    assert.equal(infos[node.entity.lo].active, false);
    node.Visible = true;
    assert.equal(node.activeInHierarchy, false);
    parent.addChild(node);
    assert.equal(node.activeInHierarchy, true);
    beginFrame();
  }
  assert.equal(storage.children.length, 0);
  assert.equal(calls.length, 1003);
  assert.throws(() => storage.active = true, /remain inactive/);
  assert.throws(() => storage.removeAllChildren(), /idle native/);
  assert.throws(() => parent.removeAllChildren(), /idle native/);
  assert.throws(() => storage.addChild(fixture().parent), /issued/);
  assert.throws(() => parent.addChild(a.children[0]), /issued/);
  assert.throws(() => prefabPool(storage), /unused/);
  dispose();
  assert.equal(parent.children.length, 0);
  assert.equal(storage.children.length, 0);
  assert.equal(prefab.isValid, false);
  assert.throws(() => parent.addChild(a), /issued/);
});

test('invalid recycling hosts never claim a list or expose unissued nodes', () => {
  const { parent, nodeFor, prefabPool, calls, infos, beginFrame } = fixture();
  const storage = nodeFor({ hi:1, lo:4 });
  const icon = parent.children[0].children[0];
  for (const bad of [parent, parent.children[1], icon, null]) {
    assert.throws(() => prefabPool(parent, { recycleHost:bad }), /inactive host/);
  }
  infos[3].active = false;
  beginFrame();
  assert.throws(() => prefabPool(parent, { recycleHost:icon }), /host hierarchy/);
  assert.throws(() => prefabPool(parent, { recycleHost:storage, attach() {} }), /list hooks/);
  assert.equal(parent.children.length, 2);
  assert.deepEqual(calls, []);
  assert.ok(prefabPool(parent, { recycleHost:storage }).isValid);
});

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
