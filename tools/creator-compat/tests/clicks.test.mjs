import assert from 'node:assert/strict';
import { tmpdir } from 'node:os';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import ts from 'typescript';
import { prepareComponent } from '../compiler/project.mjs';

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
