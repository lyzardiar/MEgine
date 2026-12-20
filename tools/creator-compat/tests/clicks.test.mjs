import assert from 'node:assert/strict';
import { tmpdir } from 'node:os';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import ts from 'typescript';
import { prepareComponent, prepareRuntimeButtons } from '../compiler/project.mjs';

const uuid = '63306f21-f3b0-475f-8c73-b3ed2ee7324c';
const ref = __id__ => ({ __id__ });
const source = [
  { __type__: 'cc.Node', _components: [ref(1)] },
  { __type__: uuid, node: ref(0) },
  { __type__: 'cc.Node', _components: [ref(3)] },
  { __type__: 'cc.Button', node: ref(2), clickEvents: [ref(4)] },
  { __type__: 'cc.ClickEvent', target: ref(0), _componentId: uuid, handler: 'turn', customEventData: '3' },
  { __type__: 'cc.Node', _components: [ref(6)] },
  { __type__: 'cc.Button', node: ref(5), _clickEvents: [ref(7)] },
  { __type__: 'cc.ClickEvent', target: ref(0), _componentId: uuid, handler: 'show' },
];

function fixture(t) {
  const dir = mkdtempSync(path.join(tmpdir(), 'me-click-'));
  t.after(() => rmSync(dir, { force: true, recursive: true }));
  writeFileSync(path.join(dir, 'Page.ts.meta'), JSON.stringify({ uuid }));
  writeFileSync(path.join(dir, 'Page.ts'), [
    "import { _decorator, Component } from 'cc';",
    "@_decorator.ccclass('Page')",
    'export class Page extends Component {',
    '  page = 1;',
    '  turn(event, value) { this.page += Number(value); }',
    '  async show(event) { await Promise.resolve(); console.log(this.page, event.target.name, event.count); }',
    '  private hidden() {}',
    '}',
  ].join('\n'));
  return (objects = source, buttonComponents = [3,6]) => prepareComponent(ts, dir, {
    source: 'Page.ts', className: 'Page', script: 'scripts/Page.js', entry: 'Page.ts', buttonComponents,
  }, objects);
}

test('button relays dispatch on a single live component with serialized data in the receiver context', async t => {
  const { output, relays, settings } = fixture(t)();
  assert.deepEqual(settings.handlers, ['turn', 'show']);
  assert.equal(relays[0].clickEvent.dataField, 'creatorData');
  assert.deepEqual(relays[1].entityFields, [{ name:'creatorReceiver', target:{ reference:'node', sourceNode:0 } }]);
  const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
  const log = [];
  function install(lo, fields = {}) {
    const entity = { lo, hi: 0 };
    const ctx = { entity, getNodeInfo: e => ({ name: 'node' + e.lo, children:[] }),
      log: { info: msg => log.push([lo, msg]) } };
    const invoke = (hook, arg) => api[hook].call(fields, ctx, arg);
    for (const hook of ['onAwake','onEnable','onStart']) invoke(hook);
    return { invoke, entity };
  }
  const page = install(8);
  const a = install(9, { creatorReceiver:page.entity, creatorHandler:'turn', creatorData:'3' });
  const b = install(10, { creatorReceiver:page.entity, creatorHandler:'show' });
  const inactive = install(11);
  a.invoke('onCanvasClick', 1);
  b.invoke('onCanvasClick', 2);
  inactive.invoke('onUpdate', 0.1);
  assert.deepEqual(log, []);
  page.invoke('onUpdate', 0.1);
  assert.deepEqual(log, [[8, '[Page] 4 node10 2']]);
  b.invoke('onCanvasClick', 1);
  page.invoke('onDisable');
  b.invoke('onCanvasClick', 1);
  page.invoke('onEnable');
  page.invoke('onUpdate', 0.1);
  page.invoke('onDestroy');
  b.invoke('onCanvasClick', 1);
  assert.equal(log.length, 1);
  const bad = install(12, { creatorReceiver:inactive.entity, creatorHandler:'onDestroy' });
  assert.throws(() => bad.invoke('onCanvasClick'), /Unbound button/);
});

test('button preparation rejects wrong receivers, multiple actions and lifecycle or private methods', t => {
  const prepare = fixture(t);
  assert.throws(() => prepare(source, [3,3]), /duplicate button/);
  for (const patch of [{target:ref(2)}, {_componentId:'other'}, {customEventData:4},
    {handler:'onDestroy'}, {handler:'constructor'}, {handler:'hidden'}, {handler:'renamed'}]) {
    const input = structuredClone(source);
    Object.assign(input[4], patch);
    assert.throws(() => prepare(input), /button/);
  }
  const input = structuredClone(source);
  input[3].clickEvents.push(ref(7));
  assert.throws(() => prepare(input), /button/);
});

function mountedFixture(t, setup = 'bridge.mount(page.node.children[0], Button);') {
  const root = mkdtempSync(path.join(tmpdir(), 'me-mounted-click-'));
  t.after(() => rmSync(root, { force: true, recursive: true }));
  const childUuid = 'aff8650e-167f-4211-a535-9851512283bc';
  const objects = structuredClone(source);
  objects.push({ __type__: 'cc.Node', _components: [ref(9)] }, { __type__: childUuid, node: ref(8) });
  Object.assign(objects[7], { target: ref(8), _componentId: childUuid, handler: 'turn', customEventData: '7' });
  writeFileSync(path.join(root, 'Page.ts.meta'), JSON.stringify({ uuid }));
  writeFileSync(path.join(root, 'Child.ts.meta'), JSON.stringify({ uuid: childUuid }));
  writeFileSync(path.join(root, 'Page.ts'), [
    "import { _decorator, Component } from 'cc';",
    "import { Button } from './Child';",
    "@_decorator.ccclass('Page')",
    'export class Page extends Component {',
    '  turn(event, value) { console.log("root", this.node.name, value); }',
    '}',
    'export function setup(page, bridge) { ' + setup + ' }',
  ].join('\n'));
  writeFileSync(path.join(root, 'Child.ts'), [
    "import { _decorator, Component, Sprite } from 'cc';",
    "@_decorator.ccclass('Action')",
    'export class Button extends Component {',
    '  @_decorator.property([Sprite]) icons:Sprite[] = [];',
    '  async turn(event, value) { await Promise.resolve(); console.log("child", this.node.name, event.target.name, value, event.count); }',
    '  private hidden() {}',
    '}',
  ].join('\n'));
  const child = { source: 'Child.ts', className: 'Action', ownerComponent: 9, buttonComponents: [6], deferred: { icons: 'Sprite[]' } };
  const prepare = (children = [child], projections = {}) => prepareComponent(ts, root, {
    source: 'Page.ts', className: 'Page', script: 'scripts/Page.js', entry: 'Page.ts',
    buttonComponents: [3], mountedButtons: children, projections,
  }, objects);
  return { child, objects, prepare };
}

test('faulted update releases direct and mounted receivers even when native destroy is skipped', async t => {
  const { output } = mountedFixture(t, `
    bridge.mount(page.node.children[0], Button);
    page.update = () => { if (page.fail) throw Error('original fault'); };
    page.fail = true;
  `).prepare();
  const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
  const id = lo => ({ hi: 0, lo });
  const ctx = {
    entity: id(10),
    getNodeInfo: e => ({ name: 'node' + e.lo, active: true, children: e.lo === 10 ? [id(11)] : [] }),
  };
  function start() {
    const receiver = {};
    for (const hook of ['onAwake', 'onEnable', 'onStart']) api[hook].call(receiver, ctx);
    return receiver;
  }
  const failed = start();
  assert.throws(() => api.onUpdate.call(failed, ctx, 0.016), /original fault/);
  // Native script slots in the faulted state receive no teardown callback.
  const next = start();
  api.onDestroy.call(failed, ctx);
  assert.throws(() => start(), /Ambiguous button receiver/);
  api.onDestroy.call(next, ctx);
  api.onDestroy.call(start(), ctx);
});

test('mounted callbacks dispatch to the serialized target', async t => {
  await exerciseReceivers(mountedFixture(t).prepare());
});

test('projected mounted callbacks dispatch to the original ccclass alias', async t => {
  const fixture = mountedFixture(t);
  await exerciseReceivers(fixture.prepare([fixture.child], {
    'Child.ts': { mode:'namedClass', className:'Button', members:['turn'], heritage:true, ccclass:'Action' },
  }));
});

async function exerciseReceivers({ output, relays, settings }) {
  assert.deepEqual(settings.mountedHandlers[0].handlers, ['turn']);
  assert.equal(relays[1].ownerComponent, 9);
  assert.deepEqual(relays[1].entityFields[0].target, { reference: 'node', sourceNode: 8 });
  const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
  const id = lo => ({ hi:0, lo });
  const log = [];
  const inactive = new Set();
  function install(lo, fields = {}) {
    const ctx = { entity: id(lo), log: { info: line => log.push([lo, line]) },
      getNodeInfo: e => ({ name: 'node' + e.lo, active: !inactive.has(e.lo),
        children: [10,20].includes(e.lo) ? [id(e.lo + 1)] : [] }) };
    const invoke = (hook, value) => api[hook].call(fields, ctx, value);
    for (const hook of ['onAwake','onEnable','onStart']) invoke(hook);
    return invoke;
  }
  const a = install(10), b = install(20);
  const root = install(12, { creatorReceiver:id(10), creatorHandler:'turn', creatorData:'3' });
  const child = install(13, { creatorReceiver:id(11), creatorHandler:'turn', creatorData:'7' });
  root('onCanvasClick', 1);
  child('onCanvasClick', 2);
  b('onUpdate', 0.1);
  assert.equal(log.length, 0);
  a('onUpdate', 0.1);
  assert.deepEqual(log, [[10,'[Page] root node10 3'], [10,'[Page] child node11 node13 7 2']]);
  inactive.add(11);
  child('onCanvasClick', 1);
  a('onUpdate', 0.1);
  inactive.clear();
  child('onCanvasClick', 1);
  a('onDisable');
  a('onEnable');
  a('onUpdate', 0.1);
  a('onDestroy');
  const fresh = install(10);
  fresh('onUpdate', 0.1);
  assert.equal(log.length, 2);
  child('onCanvasClick', 1);
  fresh('onUpdate', 0.1);
  assert.equal(log.length, 3);
}

test('declared receivers fail at setup if missing or ambiguous', async t => {
  for (const [setup, error] of [
    ['console.log(Button.name);', /Missing mounted button receiver/],
    ['for (let i=0; i<2; ++i) bridge.mount(page.node.children[0], Button);', /Ambiguous button receiver/],
  ]) {
    const { output } = mountedFixture(t, setup).prepare();
    const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
    const ctx = { entity:{ lo:10, hi:0 }, log:{ info() {} },
      getNodeInfo: () => ({ active:true, children:[{ lo:11, hi:0 }] }) };
    assert.throws(() => api.onAwake.call({}, ctx), error);
    // A failed setup must not leave the primary method registered.
    assert.throws(() => api.onAwake.call({}, ctx), error);
  }
});

test('mounted buttons verify receiver metadata, links, deferred fields and public methods', t => {
  const { child, objects, prepare } = mountedFixture(t);
  assert.throws(() => prepare([child, child]), /uplicate mounted button/);
  assert.throws(() => prepare([{ ...child, ownerComponent: 1 }]), /mismatched owner/);
  assert.throws(() => prepare([{ ...child, deferred:{} }]), /array|unsupported/i);
  objects[9]._enabled = false;
  assert.throws(() => prepare(), /Disabled mounted/);
  objects[9]._enabled = true;
  objects[7].target = ref(0);
  assert.throws(() => prepare(), /ambiguous serialized/);
  objects[7].target = ref(8);
  for (const method of ['hidden', 'onDestroy', 'constructor', 'renamed']) {
    objects[7].handler = method;
    assert.throws(() => prepare(), /button method/);
  }
});

const dialogUuid = '01aac300-2222-4444-8888-0fdfecaf0000';
function dynamicFixture(t, handlers = ['accept', 'cancel'], listeners = []) {
  const dir = mkdtempSync(path.join(tmpdir(), 'me-rebound-'));
  t.after(() => rmSync(dir, { force:true, recursive:true }));
  writeFileSync(path.join(dir, 'Page.ts.meta'), JSON.stringify({ uuid }));
  writeFileSync(path.join(dir, 'Page.ts'), [
    "import { Component, Button, _decorator } from 'cc';",
    "import { Window } from './Window';",
    "@_decorator.ccclass('Page') export class Page extends Component {}",
    "export function setup(page, bridge) {",
    "  const [panel, button] = page.node.children;",
    "  bridge.mount(button, Button);",
    "  bridge.mount(panel, Window, { button });",
    "}",
  ].join('\n'));
  writeFileSync(path.join(dir, 'Window.ts'), [
    "import { Component, Button, EventHandler, _decorator } from 'cc';",
    "@_decorator.ccclass('Dialog') export class Window extends Component {",
    "  onLoad() {",
    "    const ev = new EventHandler();",
    "    ev.component='Dialog'; ev.target=this.node; ev.handler='accept'; ev.customEventData='7';",
    "    this.button.getComponent(Button).clickEvents=[ev];",
    "  }",
    ...listeners,
    "  accept(button, value) {",
    "    console.log('accept',button.node.name,value);",
    "    const ev = new Component.EventHandler();",
    "    ev.component='Dialog'; ev.target=this.node; ev.handler='cancel';",
    "    button.clickEvents=[ev];",
    "  }",
    "  cancel(button, value='empty') { console.log('cancel',value); button.interactable=false; }",
    "  private hidden() {}",
    "}",
  ].join('\n'));
  writeFileSync(path.join(dir, 'Window.ts.meta'), JSON.stringify({ uuid: dialogUuid }));
  const prepared = prepareComponent(ts, dir, {
    source: 'Page.ts', className:'Page', script:'scripts/Page.js', entry:'Page.ts',
    dynamicHandlers:[{ source:'Window.ts', className:'Dialog', handlers }],
  }, source);
  return { ...prepared, dir };
}

test('runtime Button clicks use current EventHandlers, optional custom data and the live owner context', async t => {
  const { output } = dynamicFixture(t);
  const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
  const id = lo => ({lo,hi:0});
  const log = [];
  let hidden = false;
  const install = (lo, fields = {}) => {
    const ctx = { entity:id(lo), log:{ info:s => log.push([lo, s]) },
      getNodeInfo:e => ({ name:'node'+e.lo, active: !hidden || e.lo !== 5, children:e.lo === 4 ? [id(5),id(6)] : [] }) };
    const call = (hook, arg) => api[hook].call(fields, ctx, arg);
    for (const hook of ['onAwake','onEnable','onStart']) call(hook);
    return call;
  };
  const tick = install(4);
  const click = install(6, { creatorButton:id(6) });
  const wrong = install(9, { creatorButton:id(6) });
  assert.throws(() => wrong('onCanvasClick', 1), /Invalid native button/);
  hidden = true;
  click('onCanvasClick', 1);
  tick('onUpdate', .1);
  hidden = false;
  click('onCanvasClick', 1);
  assert.equal(log.length, 0);
  tick('onUpdate', .1);
  click('onCanvasClick', 1);
  tick('onUpdate', .1);
  click('onCanvasClick', 1);
  tick('onUpdate', .1);
  assert.deepEqual(log, [[4, '[Page] accept node6 7'], [4, '[Page] cancel empty']]);
  tick('onDestroy');
  const restored = install(4);
  click('onCanvasClick', 1);
  restored('onUpdate', .1);
  assert.deepEqual(log.at(-1), [4, '[Page] accept node6 7']);
});

test('dynamic Button declarations only grant explicitly selected public methods', async t => {
  for (const name of ['onLoad','constructor','hidden','removed']) {
    assert.throws(() => dynamicFixture(t, [name]), /button method/);
  }
  const { output } = dynamicFixture(t, ['cancel']);
  const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
  const id = lo => ({lo,hi:0}), page = {}, relay = { creatorButton:id(6) };
  const ctx = { entity:id(4), getNodeInfo:e=>({ active:true, children:e.lo===4?[id(5),id(6)]:[] }) };
  const button = { entity:id(6) };
  for (const hook of ['onAwake','onEnable','onStart']) {
    api[hook].call(page, ctx);
    api[hook].call(relay, button);
  }
  api.onCanvasClick.call(relay, button, 1);
  assert.throws(() => api.onUpdate.call(page, ctx, .1), /Unbound runtime button method Dialog.accept/);
});

test('native clicks emit after callbacks so the component can debounce and restore its own bindings', async t => {
  const { output } = dynamicFixture(t, undefined, [
    "  start() {",
    "    this.button.on(Button.EventType.CLICK, function(b) {",
    "      console.log('node', b.node.name, b.clickEvents[0]?.handler || '-');",
    "      if (!b.clickEvents.length) return;",
    "      const prev = b.clickEvents;",
    "      b.clickEvents = [];",
    "      this.scheduleOnce(() => b.clickEvents = prev, .3);",
    "    }, this);",
    "  }",
  ]);
  const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
  const id = lo => ({lo,hi:0}), page = {}, relay = { creatorButton:id(6) }, log = [];
  const ctx = { entity:id(4), log:{info:s => log.push(s)},
    getNodeInfo:e=>({ name:'node'+e.lo, active:true, children:e.lo===4?[id(5),id(6)]:[] }) };
  const button = { entity:id(6) };
  for (const hook of ['onAwake','onEnable','onStart']) {
    api[hook].call(page, ctx);
    api[hook].call(relay, button);
  }
  const click = () => api.onCanvasClick.call(relay, button, 1);
  click();
  click();
  api.onUpdate.call(page, ctx, .01);
  assert.deepEqual(log, ['[Page] accept node6 7', '[Page] node node6 cancel', '[Page] node node6 -']);
  for (let i = 0; i < 5; ++i) api.onUpdate.call(page, ctx, .1);
  click();
  api.onUpdate.call(page, ctx, .01);
  assert.deepEqual(log.slice(3), ['[Page] cancel empty', '[Page] node node6 cancel']);
});

test('overlay relays attach only to validated Buttons in the declared component subtree', t => {
  const prepared = dynamicFixture(t);
  const root = { __type__: 'cc.Node', _children: [ref(2)], _components: [ref(1)] };
  const objects = [
    root, { __type__: dialogUuid, node: ref(0) },
    { __type__: 'cc.Node', _parent: ref(0), _children: [ref(4)], _components: [ref(3)] },
    { __type__: 'cc.Button', node: ref(2), clickEvents: [ref(6)] },
    { __type__: 'cc.Node', _parent: ref(2), _components: [ref(5)] },
    { __type__: 'cc.Button', node: ref(4) },
    { __type__: 'cc.ClickEvent', target: ref(99), handler: 'oldPage' },
  ];
  const prepare = (overrides = {}) => prepareRuntimeButtons(ts, prepared.dir, prepared, objects,
    { className: 'Dialog', buttonComponents: [5, 3], ...overrides });
  const relays = prepare();
  assert.deepEqual(relays.map(r => r.ownerComponent), [5,3]);
  assert.deepEqual(relays[0].entityFields, [{name:'creatorButton',target:{reference:'node',sourceNode:4}}]);
  assert.ok(relays.every(r => !r.clickEvent && r.guidBytes === prepared.behaviour.guidBytes && r.script === 'scripts/Page.js'));
  assert.throws(() => prepare({ className:'Unknown' }), /Undeclared/);
  assert.throws(() => prepare({ ownerComponent:3 }), /mismatched owner/);
  assert.throws(() => prepare({ buttonComponents:[3,3] }), /duplicate/);
  assert.throws(() => prepare({ buttonComponents:[6] }), /ambiguous/);
  objects[1]._enabled = false;
  assert.throws(() => prepare(), /Disabled runtime/);
  objects[1]._enabled = true;
  objects[3]._enabled = false;
  assert.throws(() => prepare(), /ambiguous/);
  objects[3]._enabled = true;
  root._components.push(ref(5));
  assert.throws(() => prepare(), /ambiguous/);
  root._components.pop();
  root._children = [];
  assert.throws(() => prepare(), /outside receiver/);
  objects[2]._parent = ref(4);
  objects[4]._children = [ref(2)];
  assert.throws(() => prepare(), /outside receiver/);
});
