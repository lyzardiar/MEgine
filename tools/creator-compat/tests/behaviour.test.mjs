import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, readdirSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { tmpdir } from 'node:os';
import ts from 'typescript';
import { bundle } from '../compiler/bundle.mjs';
import { auditProject, compileProject, prepareComponent, verifyProject } from '../compiler/project.mjs';

const uuid = '1435c4ec-1896-4399-8cf1-49b75c26ea54';
const source = `import { _decorator, Component, Label, Sprite, SpriteFrame, resources, tween, sp } from 'cc';
import {record} from './log';
const { ccclass, property } = _decorator;
@ccclass('Greeting')
export class Greeting extends Component {
  @property(Label) title: Label = null;
  @property(Sprite) icon: Sprite = null;
  @property({ type: sp.Skeleton }) fx: sp.Skeleton = null;
  onLoad() { this.title.string = 'ready'; }
  onEnable() { record('enabled'); }
  start() { record('started'); }
  async show() {
    this.title.string = Message;
    this.scheduleOnce(() => this.title.string += '!', 0.1);
    await Promise.all([
      new Promise(done => tween(this.node).delay(0.2).call(done).start()),
      new Promise((done, fail) => resources.load("a/spriteFrame", SpriteFrame, (err, frame) => {
        if (err) fail(err);
        else { this.icon.spriteFrame = frame; done(null); }
      }))
    ]);
    this.fx.setAnimation(0, 'Go', false);
    this.fx.setCompleteListener(entry => {
      record(entry.animation.name);
      this.fx.clearAnimation();
    });
  }
  onDisable() { record('disabled'); }
  onDestroy() { record('destroyed'); }
}`;
const prefab = [
  { __type__: 'cc.Node', _components: [1,2,3,4].map(__id__ => ({__id__})) },
  { __type__: uuid, node: {__id__:0}, title:{__id__:2}, icon:{__id__:3}, fx:{__id__:4} },
  ...['cc.Label','cc.Sprite','sp.Skeleton'].map(__type__ => ({__type__, node:{__id__:0}})),
];
const ref = { spriteGuid: uuid, spritePath: 'assets/a.png', spriteSliceId: 0 };
const options = {
  source: 'Greeting.ts', className: 'Greeting', script: 'scripts/demo/Greeting.js',
  entry: 'main.ts', globals: ['Message'], shortcuts: { M: 'menu' },
  clips: { fx: { animation: 'Go', loop: false, seconds: 0.2 } },
};
function fixture(t) {
  const project = mkdtempSync(path.join(tmpdir(), 'me-兼容-'));
  t.after(() => rmSync(project, { recursive: true, force: true }));
  const root = path.join(project, 'CreatorScripts');
  const write = (name, value) => {
    const file = path.join(project, name);
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, typeof value === 'string' ? value : JSON.stringify(value));
  };
  write('CreatorScripts/Greeting.ts', source);
  write('CreatorScripts/Greeting.ts.meta', { uuid });
  write('CreatorScripts/main.ts', "export {Greeting} from './Greeting'; export const globals = {Message:'你好'};" +
    'export function launch(component) {return component.show()}');
  write('CreatorScripts/log.ts', 'let count=0; export function record(v){ console.log(++count, v); }');
  const result = prepareComponent(ts, root, options, prefab);
  write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1, components: [result.settings] });
  write('Migration/script-resources.json', { 'a/spriteFrame': ref });
  write('ProjectSettings/ScriptSprites.json', { schemaVersion: 1, sprites: [ref] });
  const output = 'assets/' + options.script;
  write(output, result.output);
  write(output + '.meta', result.sidecar);
  const read = () => readFileSync(path.join(project, output), 'utf8');
  return { project, root, write, read, ...result, output };
}

async function evaluate(raw) {
  // Only synthetic test modules are executed by Node. The compiler never does this.
  return (await import('data:text/javascript;base64,' + Buffer.from(raw).toString('base64'))).default;
}
function instance() {
  const entity = { lo: 2, hi: 8 };
  const receiver = { title: entity, fx: entity, icon: entity, menu: 'Menu' };
  const calls = [];
  let current, text = '';
  const animation = { run: null, finished: false };
  function context(keysPressed = []) {
    const guard = fn => (...args) => { assert.equal(current, ctx); return fn(...args); };
    const ctx = {
      entity, log: { info: guard(msg => calls.push(msg)) },
      getInput: guard(() => ({ keysPressed })), scene: { load: guard(path => calls.push(path)) },
      getNodeInfo: guard(() => ({ hasImage:true, hasText:true, children:[], animation })),
      getText: guard(() => text), setText: guard((_, v) => { text = v; calls.push(v); }),
      setImageSprite: guard((_, v) => calls.push(v.spritePath)),
      setAnimationPaused: guard((_, paused) => calls.push(paused)),
      replayAnimationTracked: guard(() => { animation.run = '42'; calls.push('play'); return animation.run; }),
    };
    current = ctx;
    return ctx;
  }
  return { receiver, context, calls, animation };
}

test('Creator storage globals borrow each callback and match the native platform', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    import { sys } from 'cc';
    import { NATIVE, WEB } from 'cc/env';
    export { Greeting } from './Greeting';
    export const globals = { Message: 'ok' };
    const saved = sys.localStorage;
    export function launch(component) {
      if (sys.platform !== sys.Platform.WIN32 || sys.os !== sys.OS.WINDOWS || !sys.isNative ||
          sys.isMobile || WEB || !NATIVE || saved !== localStorage || globalThis.localStorage !== saved ||
          globalThis.globalThis !== globalThis) throw Error('host not connected');
      saved.setItem('speed', 20);
      saved.setItem('__proto__', null);
      component.scheduleOnce(() => {
        if (localStorage.length !== 2 || saved.key(0) !== 'speed' || saved.key(2) !== null ||
            saved.getItem('__proto__') !== 'null') throw Error('bad storage');
        component.title.string = saved.getItem('speed');
        localStorage.removeItem('speed');
        if (saved.getItem('speed') !== null) throw Error('not removed');
        try { saved.setItem('denied', 4); } catch (e) {
          if (e.name !== 'QuotaExceededError') throw e;
          saved.clear();
        }
      }, 0.1);
    }`);
  compileProject(ts, f.project);
  const api = await evaluate(f.read());
  const a = instance(), values = new Map();
  let generation = 0;
  function ctx() {
    const id = ++generation;
    const guard = fn => (...args) => { assert.equal(id, generation); return fn(...args); };
    return Object.assign(a.context(), { getPlatform: guard(() => 'windows'), storage: {
      getItem: guard(k => values.get(k) ?? null),
      setItem: guard((k,v) => {
        if (k === 'denied') return false;
        if (v === null) values.delete(k); else values.set(k, v);
        return true;
      }),
      keys: guard(() => [...values.keys()]), clear: guard(() => { values.clear(); return true; }),
    } });
  }
  for (const hook of ['onAwake', 'onEnable', 'onStart']) api[hook].call(a.receiver, ctx());
  assert.equal(values.get('speed'), '20');
  api.onUpdate.call(a.receiver, ctx(), 0.15);
  assert.equal(a.calls.at(-1), '20');
  assert.equal(values.size, 0);
  api.onDestroy.call(a.receiver, ctx());
});

test('native fields, callbacks and Promise continuations stay per instance and use current frame', async t => {
  const f = fixture(t);
  assert.deepEqual(f.behaviour.entityFields[2], { name:'fx', target: {reference:'fx', sourceNode:0} });
  assert.equal(compileProject(ts, f.project).changed, 1);
  const api = await evaluate(f.read());
  assert.deepEqual(Object.keys(api.fields), ['title', 'icon', 'fx', 'menu']);
  const a = instance(), b = instance();
  for (const { receiver, context } of [a, b]) {
    for (const hook of ['onAwake', 'onEnable', 'onStart']) assert.equal(api[hook].call(receiver, context()), undefined);
  }
  for (let i = 0; i < 12; ++i) api.onUpdate.call(a.receiver, a.context(), 0.05);
  // 0.6 s exceeds the authored clip length. A paused native playhead still owns its ticket.
  assert.equal(a.calls.at(-1), 'play');
  a.animation.finished = true;
  api.onUpdate.call(a.receiver, a.context(), 0.05);
  api.onUpdate.call(a.receiver, a.context(), 0.05);
  api.onUpdate.call(a.receiver, a.context(['M']), 0.1);
  for (const hook of ['onDisable','onDestroy']) api[hook].call(a.receiver, a.context());
  const initial = ['ready', '[Greeting] 1 enabled', '[Greeting] 2 started', '你好'];
  assert.deepEqual(a.calls, [...initial, 'assets/a.png', '你好!', 'play', '[Greeting] 3 Go', true,
    'Menu', '[Greeting] 4 disabled','[Greeting] 5 destroyed']);
  assert.deepEqual(b.calls, initial);
  api.onUpdate.call(b.receiver, b.context(), 0.25);
  assert.equal(b.calls.at(-1), 'play');
  b.animation.run = 'superseded';
  b.animation.finished = true;
  api.onUpdate.call(b.receiver, b.context(), 1);
  assert.equal(b.calls.at(-1), 'play');
  api.onDestroy.call(b.receiver, b.context());
});

test('a component cannot silently continue with missing references or missing SpriteFrames', async t => {
  const f = fixture(t);
  const api = await evaluate(f.read());
  const a = instance();
  assert.throws(() => api.onAwake.call({...a.receiver,title:null}, a.context()), /Missing Label/);
  for (const hook of ['onAwake','onEnable','onStart']) api[hook].call(a.receiver, a.context());
  assert.throws(() => api.onUpdate.call(a.receiver, a.context(), 0.25), /No imported SpriteFrame/);
});

test('edit recompiles once, preserves sidecar and refuses stale or hand-edited targets', t => {
  const f = fixture(t);
  compileProject(ts, f.project);
  const old = f.read();
  assert.equal(compileProject(ts, f.project).changed, 0);
  f.write('CreatorScripts/Greeting.ts', source.replace("'ready'", "'edited'"));
  assert.equal(compileProject(ts, f.project).changed, 1);
  assert.notEqual(old, f.read());
  const generated = f.read();
  assert.equal(readFileSync(path.join(f.project, f.output + '.meta'), 'utf8'), f.sidecar);
  f.write('CreatorScripts/Greeting.ts', source.replace('title: Label','changed: Label'));
  assert.throws(() => compileProject(ts, f.project), /Rebind the component/);
  assert.equal(f.read(), generated);
  f.write('CreatorScripts/Greeting.ts', source + '\nfunction broken() {');
  assert.throws(() => compileProject(ts, f.project), /Greeting/);
  assert.equal(f.read(), generated);
  f.write(f.output, generated + '// custom');
  assert.throws(() => compileProject(ts, f.project), /Refusing to replace/);
  assert.equal(f.read(), generated + '// custom');
});

test('compiler rejects project traversal, invalid globals and colliding fields', t => {
  const f = fixture(t);
  const plan = { ...f.settings, script: 'scripts/../outside.js' };
  f.write('ProjectSettings/CreatorScripts.json', {schemaVersion:1,components:[plan]});
  assert.throws(() => compileProject(ts, f.project), /Expected scripts/);
  for (const key of ['Promise','x = eval(1)','let','scope','require','constructor','Object']) {
    assert.throws(() => bundle(ts, f.root, {...f.settings,globals:[key]}));
  }
  assert.throws(() => bundle(ts, f.root, {...f.settings,shortcuts:{ E: 'title' }}), /shortcut/);
});

test('nested components share one module instance, bridge metadata, teardown and frame hook', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', [
    "import {Component,_decorator} from 'cc'; import {record} from './log';",
    "export {Greeting} from './Greeting'; export const globals={Message:'hello'};",
    "@_decorator.ccclass('Sibling') @_decorator.menu('Samples/Sibling') @_decorator.disallowMultiple(true)",
    "class Sibling extends Component {",
    "  key='empty'; onLoad() { record(this.key); }",
    "  onEnable() { record('child enabled'); } onDestroy() { record('child destroyed'); }",
    "}",
    "export function setup(c, api) {",
    "  api.mount(c.node, Sibling, {key:'sibling'});",
    "  try { api.mount(c.node, Sibling); } catch(e) { if(!String(e).includes('Duplicate component')) throw e; return; }",
    "  throw Error('expected duplicate guard');",
    "}",
    "export function frame(c,dt,host) { record('dt=' + dt); host().log.info('host'); }",
  ].join('\n'));
  compileProject(ts, f.project);
  const api = await evaluate(f.read());
  const { receiver, context, calls } = instance();
  for (const hook of ['onAwake','onEnable','onStart','onUpdate','onDisable','onDestroy']) {
    api[hook].call(receiver, context(), 0.5);
  }
  assert.deepEqual(calls, ['[Greeting] 1 sibling', 'ready', '[Greeting] 2 child enabled',
    '[Greeting] 3 enabled', '[Greeting] 4 started', '[Greeting] 5 dt=0.5', 'host',
    '[Greeting] 6 disabled', '[Greeting] 7 destroyed', '[Greeting] 8 child destroyed']);
});

test('Play and Build skip compiler startup on a verified hit, not on changed bytes or a lost map', t => {
  const f = fixture(t);
  let imports = 0;
  const run = () => compileProject(() => { imports++; return ts; }, f.project);
  assert.equal(run().reused, 0);
  const generated = path.join(f.project, f.output);
  const modified = statSync(generated).mtimeMs;
  assert.equal(run().reused, 1);
  assert.equal(statSync(generated).mtimeMs, modified);
  assert.equal(imports, 1);
  const original = path.join(f.root, 'Greeting.ts');
  const times = statSync(original);
  f.write('CreatorScripts/Greeting.ts', source.replace("'ready'", "'later'"));
  utimesSync(original, times.atime, times.mtime);
  assert.equal(run().changed, 1);
  assert.equal(imports, 2);
  assert.equal(readdirSync(path.join(f.project, 'Library/CreatorSourceMaps')).length, 2);
  assert.match(f.read(), /'later'/);
  f.write('Library/CreatorSourceMaps/stamp.json', 'broken');
  assert.equal(run().reused, 0);
  const stamp = JSON.parse(readFileSync(path.join(f.project, 'Library/CreatorSourceMaps/stamp.json')));
  f.write('Library/CreatorSourceMaps/' + stamp.outputs[f.output].js + '.json', 'invalid map');
  assert.equal(run().reused, 0);
  assert.equal(imports, 4);
  f.write(f.output + '.meta', f.sidecar + '\n');
  assert.equal(run().reused, 0);
  f.write(f.output, f.read().replaceAll('\n', '\r\n'));
  assert.equal(run().changed, 1);
  assert.equal(run().reused, 1);
  f.write(f.output, f.read() + '// changed by hand');
  assert.throws(run, /Refusing to replace/);
});

test('a saved change during compilation cancels publication', t => {
  const f = fixture(t);
  const initial = f.read();
  const load = () => {
    f.write('CreatorScripts/Greeting.ts', source.replace("'ready'", "'newer'"));
    return ts;
  };
  assert.throws(() => compileProject(load, f.project), /inputs changed/);
  assert.equal(f.read(), initial);
  assert.equal(compileProject(ts, f.project).changed, 1);
  assert.match(f.read(), /'newer'/);
});

test('explicitly deferred properties and supplemental controls revalidate before Play', t => {
  const f = fixture(t);
  const extended = source.replace('  onLoad()', '  @property(Prefab) reward: Prefab = null;\n  onLoad()');
  f.write('CreatorScripts/Greeting.ts', extended);
  const control = { name: 'detail', type: 'Label', target: { generatedBy: 1, key: 2 } };
  const configured = { ...options, deferred: { reward: 'Prefab' }, controls: [control] };
  const result = prepareComponent(ts, f.root, configured, prefab);
  assert.deepEqual(result.behaviour.entityFields.at(-1), { name: 'detail', target: control.target });
  f.write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1, components: [result.settings] });
  compileProject(ts, f.project);
  for (const [key, value] of [['name','reward'], ['name','title'], ['target',{ key: -1 }]]) {
    assert.throws(() => prepareComponent(ts, f.root, { ...configured, controls: [{ ...control, [key]: value }] }, prefab),
      /Duplicate binding|Invalid generated/);
  }
  f.write('CreatorScripts/Greeting.ts', source);
  assert.throws(() => compileProject(ts, f.project), /deferred field reward/);
});

test('cached projects reject missing and mismatched package sprite references', t => {
  const f = fixture(t);
  compileProject(ts, f.project);
  const before = f.read();
  const file = 'ProjectSettings/ScriptSprites.json';
  const run = () => compileProject(() => { throw Error('unexpected compilation'); }, f.project);
  rmSync(path.join(f.project, file));
  assert.throws(run, /ScriptSprites\.json/);
  for (const override of [{ spriteSliceId: 1 }, { spritePath: 'assets/b.png' }, { spriteGuid: 'different' }]) {
    f.write(file, { schemaVersion: 1, sprites: [{ ...ref, ...override }] });
    assert.throws(run, /a\/spriteFrame.*ScriptSprites\.json/);
  }
  assert.equal(f.read(), before);
  f.write(file, { schemaVersion: 1, sprites: [ref] });
  assert.equal(run().reused, 1);
});

test('project settings own resource bindings without the legacy migration folder', t => {
  const f = fixture(t);
  f.write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1,
    components: [{ ...f.settings, resourceRoots: ['a'] }] });
  compileProject(ts, f.project);
  const old = f.read();
  const updated = { ...ref, spritePath: 'assets/new.png' };
  f.write('ProjectSettings/CreatorResources.json', { 'a/spriteFrame': updated });
  f.write('ProjectSettings/ScriptSprites.json', { schemaVersion: 1, sprites: [ref, updated] });
  assert.equal(compileProject(ts, f.project).changed, 1);
  assert.match(f.read(), /assets\/new\.png/);
  assert.notEqual(f.read(), old);
  f.write('ProjectSettings/CreatorResources.json', {});
  assert.throws(() => compileProject(ts, f.project), /Missing resource root.*CreatorResources/);
  rmSync(path.join(f.project, 'Migration/script-resources.json'));
  f.write('ProjectSettings/CreatorResources.json', { 'a/spriteFrame': ref });
  compileProject(ts, f.project);
  assert.equal(f.read(), old);
});

test('missing resource maps and partial roots stop cached Play before replacing scripts', t => {
  const f = fixture(t);
  f.write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1,
    components: [{ ...f.settings, resourceRoots: ['a', 'a/spriteFrame'] }] });
  compileProject(ts, f.project);
  assert.equal(compileProject(ts, f.project).reused, 1);
  const before = f.read();
  rmSync(path.join(f.project, 'Migration/script-resources.json'));
  const run = () => compileProject(() => { throw Error('unexpected compilation'); }, f.project);
  assert.throws(run, /Missing resource root "a".*Greeting.*script-resources\.json/);
  f.write('Migration/script-resources.json', { 'ab/spriteFrame': ref, 'a/other/spriteFrame': ref });
  assert.throws(run, /Missing resource root "a\/spriteFrame"/);
  assert.equal(f.read(), before);
  f.write('Migration/script-resources.json', { 'a/spriteFrame': ref });
  assert.equal(run().reused, 1);
});

test('console timers use the component clock, keep labels local and borrow each logger', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    export {Greeting} from './Greeting';
    export const globals = {Message:'ok'};
    export function launch(c) {
      console.time('sprite');
      console.time();
      c.scheduleOnce(() => {
        console.timeLog('sprite', 'waiting');
        console.time('sprite');
        console.timeEnd();
      }, 0.1);
      c.scheduleOnce(() => {
        globalThis.console.timeEnd('sprite');
        console.timeEnd('sprite');
      }, 0.2);
    }`);
  compileProject(ts, f.project);
  const api = await evaluate(f.read());
  const instances = [instance(), instance()];
  function context(a) {
    const ctx = a.context();
    ctx.log.warn = ctx.log.info;
    return ctx;
  }
  for (const a of instances) {
    for (const hook of ['onAwake','onEnable','onStart']) api[hook].call(a.receiver, context(a));
  }
  for (let i = 0; i < 2; ++i) {
    for (const a of instances) api.onUpdate.call(a.receiver, context(a), 0.125);
  }
  for (const a of instances) assert.deepEqual(a.calls.slice(-5), [
    '[Greeting] sprite: 125.000 ms waiting', '[Greeting] Timer already exists: sprite',
    '[Greeting] default: 125.000 ms', '[Greeting] sprite: 250.000 ms', '[Greeting] Unknown timer: sprite',
  ]);
});

test('late script components use their registered name and release cached assets on teardown', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    import {Component, Sprite, SpriteFrame, _decorator, resources} from 'cc';
    export {Greeting} from './Greeting';
    export const globals = {Message:'ok'};
    @_decorator.ccclass('Owner') @_decorator.disallowMultiple()
    class Holder extends Component {
      items = [];
      add(asset) { this.items.push(asset.addRef()); }
      onLoad() { console.log('load'); }
      onEnable() { console.log('enable'); }
      start() { console.log('start'); }
      update() { console.log('tick', this.items[0].refCount); }
      onDisable() { console.log('disable'); }
      onDestroy() {
        for (const asset of this.items) asset.decRef();
        console.log('destroy', this.items[0].refCount);
      }
    }
    @_decorator.ccclass
    class Failing extends Component { onLoad() { throw Error('cannot attach'); } }
    class Unknown extends Component {}
    export function launch(c) {
      resources.load('a/spriteFrame', SpriteFrame, (error, frame) => {
        if (error) throw error;
        const h = c.icon.addComponent(Holder);
        if (h !== c.node.getComponent('Owner') || c.getComponent(Holder) !== h || !h.isValid)
          throw Error('wrong component');
        h.add(frame);
        h.add(resources.get('a/spriteFrame'));
        for (const type of ['Owner', Unknown, Sprite, Failing]) {
          let failed = false;
          try { c.node.addComponent(type); } catch { failed = true; }
          if (!failed) throw Error('bad attachment');
        }
        if (c.node.getComponent(Failing) || c.node.getComponents(Holder).length !== 1)
          throw Error('leaked child');
      });
    }`);
  compileProject(ts, f.project);
  const api = await evaluate(f.read());
  const a = instance();
  let active = true;
  function invoke(hook) {
    const ctx = a.context(), info = ctx.getNodeInfo;
    ctx.getNodeInfo = e => ({ ...info(e), active });
    api[hook].call(a.receiver, ctx, 0.125);
  }
  for (const hook of ['onAwake','onEnable','onStart','onUpdate']) invoke(hook);
  active = false;
  invoke('onUpdate');
  active = true;
  for (const hook of ['onUpdate','onDisable','onEnable','onUpdate','onDisable','onDestroy']) invoke(hook);
  assert.deepEqual(a.calls.filter(s => /^\[Greeting\] [a-z]/.test(s)), [
    'load', 'enable', 'start', 'tick 2', 'disable', 'enable', 'tick 2', 'disable',
    'enable', 'tick 2', 'disable', 'destroy 0',
  ].map(s => '[Greeting] ' + s));
});

test('native window aliases are isolated and explicit error reports allow cleanup', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    import { sys } from 'cc';
    export { Greeting } from './Greeting';
    export const globals = { Message: 'ok' };
    const saved = window;
    export function launch(c) {
      if (saved !== globalThis || saved.window !== saved || saved.localStorage !== sys.localStorage ||
          saved.console !== console || saved.setTimeout !== setTimeout || sys.isBrowser || saved.marker)
        throw Error('wrong window');
      saved.marker = 1;
      if (window.onerror("missing clip", "sound/test", 106, 0, Error("not found")) !== false)
        throw Error('wrong default handler');
      c.title.string = 'released';
      globalThis.onerror = message => c.title.string = message;
      c.scheduleOnce(() => saved.onerror('custom'), 0.1);
    }`);
  compileProject(ts, f.project);
  const api = await evaluate(f.read());
  const runners = [instance(), instance()];
  for (const a of runners) {
    for (const hook of ['onAwake', 'onEnable', 'onStart']) {
      const ctx = a.context();
      ctx.log.warn = ctx.log.info;
      api[hook].call(a.receiver, ctx);
    }
    assert.equal(a.calls.filter(line => line.includes('missing clip sound/test 106 0')).length, 1);
    assert.equal(a.calls.at(-1), 'released');
  }
  for (const a of runners) {
    api.onUpdate.call(a.receiver, a.context(), 0.15);
    assert.equal(a.calls.at(-1), 'custom');
    api.onDestroy.call(a.receiver, a.context());
  }
});

test('an entry can still supply its own window binding', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    export { Greeting } from './Greeting';
    export const globals = { Message: 'ok', window: { marker: 'explicit' } };
    export function launch(c) { c.title.string = window.marker; }`);
  const compiled = bundle(ts, f.root, { ...f.settings, globals: ['Message', 'window'] });
  const api = await evaluate(compiled.output);
  const a = instance();
  for (const hook of ['onAwake', 'onEnable', 'onStart']) api[hook].call(a.receiver, a.context());
  assert.equal(a.calls.at(-1), 'explicit');
  api.onDestroy.call(a.receiver, a.context());
});

test('layoutFields and direct cc.Layout properties restore validated prefab settings before onLoad', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/Greeting.ts', `
    import { Component, Node, Layout, _decorator } from 'cc';
    const { ccclass, property } = _decorator;
    @ccclass('Greeting')
    export class Greeting extends Component {
      @property(Node) list: Node;
      @property(Layout) grid: Layout;
      onLoad() {
        const column = this.list.getComponent(Layout);
        if (column.type !== Layout.Type.VERTICAL || column.spacingY !== 20 ||
            column.paddingTop !== 15 || column.horizontalDirection !== 1 ||
            this.grid.constraint !== Layout.Constraint.FIXED_COL || this.grid.constraintNum !== 6 ||
            this.grid.cellSize.width !== 42 || this.grid.enabled !== false) throw Error('layout mismatch');
        console.log('attached');
      }
    }`);
  f.write('CreatorScripts/main.ts', "export {Greeting} from './Greeting'; export const globals={Message:'ok'};");
  const ref = __id__ => ({ __id__ });
  const objects = [
    { __type__: 'cc.Node', _components: [ref(1)] },
    { __type__: uuid, node: ref(0), list: ref(2), grid: ref(5) },
    { __type__: 'cc.Node', _components: [ref(3)] },
    { __type__: 'cc.Layout', node: ref(2), _layoutType: 2, _spacingY: 20, _paddingTop: 15, _horizontalDirection: 1 },
    { __type__: 'cc.Node', _components: [ref(5)] },
    { __type__: 'cc.Layout', node: ref(4), _layoutType: 3, _constraint: 2, _constraintNum: 6,
      _enabled: false, _cellSize: { __type__: 'cc.Size', width: 42, height: 18 } },
  ];
  const opts = { ...options, layoutFields: ['list'], clips: {} };
  const compile = () => prepareComponent(ts, f.root, opts, objects);
  const result = compile();
  const api = await evaluate(result.output);
  const a = instance(), ctx = a.context();
  ctx.getFixedRect = () => [120, 50, .5, .5];
  Object.assign(a.receiver, { list: { lo: 4, hi: 8 }, grid: { lo: 6, hi: 8 } });
  api.onAwake.call(a.receiver, ctx);
  assert.deepEqual(a.calls, ['[Greeting] attached']);
  api.onDestroy.call(a.receiver, ctx);
  const layout = result.settings.bindings[0].layout;
  for (const invalid of [{ enabled: 1 }, { type: -1 }, { spacingX: Infinity }, { constraintNum: 0 },
    { cellSize: { width: -1, height: 1 } }, { updateLayout: 5 }]) {
    result.settings.bindings[0].layout = { ...layout, ...invalid };
    assert.throws(() => bundle(ts, f.root, result.settings), /Invalid cc.Layout/);
  }
  for (const layoutFields of [['noSuch'], ['list', 'list'], ['grid']]) {
    assert.throws(() => prepareComponent(ts, f.root, { ...opts, layoutFields }, objects), /layoutFields/);
  }
  objects[3].node = ref(0);
  assert.throws(compile, /backlink/);
  objects[2]._components = [];
  assert.throws(compile, /Missing or ambiguous cc.Layout/);
});

test('resources.load snapshots batches, preserves order and caches by asset type', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    import { Asset, resources, SpriteAtlas, SpriteFrame } from 'cc';
    export {Greeting} from './Greeting';
    export const globals = {Message:'ok'};
    export function launch(c) {
      const key = 'a/spriteFrame';
      if (resources.get(key) !== null) throw Error('eager load');
      const paths = [key, 'a', key];
      resources.load(paths, (err, values) => {
        if (err) throw err;
        const [first, atlas, last] = values;
        if (values.length !== 3 || first !== last || !(first instanceof SpriteFrame) ||
            !(atlas instanceof SpriteAtlas) || resources.get(key) !== first ||
            resources.get(key, SpriteAtlas) !== null || resources.get('a') !== atlas ||
            resources.get('a/icon', SpriteFrame) !== atlas.getSpriteFrame('icon')) throw Error('bad batch');
        if (!(first instanceof Asset) || !(atlas instanceof Asset) || first.addRef() !== first ||
            last.addRef().refCount !== 2 || atlas.refCount !== 0 || first.decRef(false) !== first ||
            last.refCount !== 1 || last.decRef().decRef().refCount !== 0 ||
            resources.get(key) !== first) throw Error('invalid shared reference count');
        c.title.string = 'mixed';
      });
      paths.length = 0;
      resources.load([key, key], SpriteFrame, (err, values) => {
        if (err || values.length !== 2 || values.some(v => v !== resources.get(key))) throw Error('typed batch');
        c.title.string = 'typed';
      });
      resources.load([], (err, values) => {
        if (err || !Array.isArray(values) || values.length) throw Error('bad empty batch');
        c.title.string = 'empty';
      });
      for (const bad of ['missing', 42]) {
        resources.load([key, bad, 'a'], SpriteFrame, (err, values) => {
          if (!err || values !== null) throw Error('partial result');
          c.title.string = err.message;
        });
      }
      c.title.string = 'requested';
    }`);
  f.write('Migration/script-resources.json', {
    'a/spriteFrame': ref, 'a/icon': { ...ref, atlas: true, atlasRoot: 'a' },
  });
  compileProject(ts, f.project);
  const api = await evaluate(f.read());
  const a = instance();
  for (const hook of ['onAwake','onEnable','onStart']) api[hook].call(a.receiver, a.context());
  assert.equal(a.calls.at(-1), 'requested');
  const start = a.calls.length;
  for (let tick = 0; tick < 2; ++tick) api.onUpdate.call(a.receiver, a.context(), 0.125);
  assert.deepEqual(a.calls.slice(start), [
    'mixed', 'typed', 'empty', 'No imported SpriteFrame for missing', 'Expected a resource path',
  ]);
});

test('atlas frame loading preserves identity, path boundaries and strict native references', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    import { Asset, resources, SpriteAtlas, SpriteFrame } from 'cc';
    export {Greeting} from './Greeting';
    export const globals = {Message:'ok'};
    export function launch(c) {
      resources.load('art/units', SpriteAtlas, (err, atlas) => {
        if (err) throw err;
        const f = atlas.getSpriteFrame('stand/move_00');
        if (!f || f.name !== 'stand/move_00' || atlas.getSpriteFrame('x') !== null ||
            atlas.getSpriteFrames().length !== 1 || Object.hasOwn(f.nativeRef, 'atlas')) throw Error('bad atlas');
        resources.load('art/units/stand/move_00', SpriteFrame, (e, frame) => {
          if (e || f !== frame || !(frame instanceof Asset)) throw Error('unstable frame');
          c.icon.spriteFrame = frame;
        });
        resources.load('art/units2', SpriteAtlas, (e, other) => {
          if (!e || other) throw Error('unexpected atlas');
          c.title.string = String(performance.now());
        });
      });
    }`);
  f.write('ProjectSettings/ScriptSprites.json', { schemaVersion: 1,
    sprites: [ref, { ...ref, spritePath: 'assets/hidden.png' }] });
  f.write('Migration/script-resources.json', {
    'art/units/stand/move_00': { ...ref, atlas: true, atlasRoot: 'art/units' },
    'art/units2/hidden': { ...ref, spritePath: 'assets/hidden.png', atlas: true },
    'art/units/spriteFrame': ref,
  });
  f.write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1,
    components: [{ ...f.settings, resourceRoots: ['art/units'] }] });
  compileProject(ts, f.project);
  assert.doesNotMatch(f.read(), /assets\/hidden/);
  const api = await evaluate(f.read());
  const a = instance();
  for (const hook of ['onAwake','onEnable','onStart']) api[hook].call(a.receiver, a.context());
  assert.equal(a.calls.includes('assets/a.png'), false);
  for (let i = 0; i < 2; ++i) api.onUpdate.call(a.receiver, a.context(), 0.125);
  assert.deepEqual(a.calls.slice(-2), ['assets/a.png', '250']);
  api.onDestroy.call(a.receiver, a.context());
});

test('unmarked or unsafe atlas keys and sprite paths fail before publication', t => {
  const f = fixture(t);
  const original = f.read();
  for (const [key, row] of [['atlas/name', ref], ['../abc/x', { ...ref, atlas: true }],
    ['a/b/c', { ...ref, atlas: 1 }], ['a/spriteFrame', { ...ref, spritePath: 'assets/../bad.png' }]]) {
    f.write('Migration/script-resources.json', { [key]: row });
    assert.throws(() => compileProject(ts, f.project), /Invalid SpriteFrame/);
    assert.equal(f.read(), original);
  }
  f.write('Migration/script-resources.json', { 'a/b/x': { ...ref, atlas: true, atlasRoot: 'a/bogus' } });
  assert.throws(() => compileProject(ts, f.project), /Invalid atlas root/);
  f.write('Migration/script-resources.json', {});
  f.write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1,
    components: [{ ...f.settings, resourceRoots: ['../art'] }] });
  assert.throws(() => compileProject(ts, f.project), /resource roots/);
});

function sheetResources() {
  const rows = {};
  function clip(path, loop, ids) {
    for (const [index, spriteSliceId] of ids.entries()) {
      rows[path + '/' + String(index).padStart(3, '0')] =
        { ...ref, atlas: true, spriteSliceId, spine: { fps: 4, duration: 1.1, loop } };
    }
  }
  clip('art/model/rest', true, [1, 2, 3, 4]);
  clip('art/model/hop', false, [5, 6, 7, 8, 9]);
  clip('art/model2/rest', true, [10, 11, 12, 13]);
  return Object.fromEntries(Object.entries(rows).reverse());
}

test('Spine frame names, timing and complete atlas membership are validated before publication', t => {
  const f = fixture(t);
  const key = 'art/model/rest/001';
  for (const change of [
    rows => { delete rows[key]; },
    rows => { rows[key + '0'] = rows[key]; delete rows[key]; },
    rows => { rows[key].spine.duration = 1; },
    rows => { rows[key].spine.fps = 61; },
    rows => { rows[key].spine.loop = 1; },
    rows => { rows[key].spine = null; },
    rows => { rows['art/model/rest/misc'] = { ...ref, atlas: true }; },
    rows => { for (const row of Object.values(rows)) row.spine.duration = .5; },
  ]) {
    const rows = sheetResources();
    change(rows);
    assert.throws(() => bundle(ts, f.root, f.settings, rows), /Spine/);
  }
});

async function sheets(t) {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    import { resources, SpriteAtlas, Sprite, sp, isValid } from 'cc';
    export {Greeting} from './Greeting';
    export const globals = {Message:'ok'};
    export function setup(c, bridge, host) {
      const child = c.node.children[0];
      c.sheet = child.addComponent(sp.Skeleton);
      if (child.getComponent('sp.Skeleton') !== c.sheet || child.getComponent(sp.Skeleton) !== c.sheet)
        throw Error('unstable skeleton');
      resources.load('art/model', sp.SkeletonData, (err, data) => {
        if (err || !(data instanceof sp.SkeletonData) || data.name !== 'model') throw Error('missing data');
        c.sheet.skeletonData = data.addRef();
        c.sheet.setSkin('default');
        c.track = c.sheet.setAnimation(0, 'rest', true);
        c.sheet.setCompleteListener(entry => host().complete(c, entry));
      });
      resources.load('art/model', sp.SkeletonData, (err, data) => {
        if (err || c.sheet.skeletonData !== data || data.refCount !== 1) throw Error('unstable data');
      });
      resources.load('art/model/rest', SpriteAtlas, (err, atlas) => {
        const first = atlas.getSpriteFrame('000');
        if (err || first !== child.getComponent(Sprite).spriteFrame) throw Error('unstable pose');
        c.replacement = atlas.getSpriteFrame('003');
      });
      resources.load('art/model2', sp.SkeletonData, (err, data) => {
        if (!err || data) throw Error('out of bounds asset');
      });
    }
    export function frame(c, dt, host) { host().frame(c, sp, isValid); }
  `);
  const { output } = bundle(ts, f.root, { ...f.settings, resourceRoots: ['art/model'] }, sheetResources());
  const api = await evaluate(output);
  const a = instance(), child = { lo: 3, hi: 8 }, poses = [], completed = [];
  const parent = { hasImage: true, hasText: true, active: true, children: [child] };
  const image = { hasImage: true, active: true, parent: a.receiver.fx };
  const state = { parent, image, poses, completed, complete: (c, entry) => completed.push(entry) };
  function invoke(hook, dt, action) {
    const ctx = a.context();
    ctx.getNodeInfo = entity => entity.lo === child.lo ? state.image : parent;
    ctx.setImageSprite = (entity, row) => {
      assert.deepEqual(entity, child);
      if (row) assert.deepEqual(row, { ...ref, spriteSliceId: row.spriteSliceId });
      poses.push(row?.spriteSliceId ?? null);
    };
    ctx.complete = state.complete;
    ctx.frame = (c, sp, valid) => action?.(c, sp, valid);
    api[hook].call(a.receiver, ctx, dt);
  }
  for (const hook of ['onAwake','onEnable','onStart']) invoke(hook);
  assert.deepEqual(poses, []);
  state.invoke = invoke;
  state.step = (dt, action) => invoke('onUpdate', dt, action);
  state.step(3);
  assert.deepEqual(poses, [1]);
  return state;
}

test('dynamic Spine uses sampled duration, skips unchanged poses and freezes inactive subtrees', async t => {
  const s = await sheets(t);
  s.step(.26);
  assert.deepEqual(s.poses, [1]);
  s.step(.015, c => { c.sheet.paused = true; });
  s.step(10, c => { c.sheet.paused = false; c.sheet.enabled = false; });
  s.step(10, c => { c.sheet.enabled = true; });
  s.parent.active = false;
  s.step(10);
  s.parent.active = true;
  s.image.active = false;
  s.step(10);
  s.image.active = true;
  s.invoke('onDisable');
  s.step(10);
  s.invoke('onEnable');
  assert.deepEqual(s.poses, [1, 2]);
  assert.deepEqual(s.completed, []);
  s.step(.275);
  s.step(2.75, c => {
    assert.deepEqual(s.completed, [c.track]);
    assert.notEqual(c.sheet.setAnimation(0, 'rest', true), c.track);
    c.sheet.setCompleteListener(null);
  });
  assert.deepEqual(s.poses, [1, 2, 3, 1]);
  s.step(1.1, c => c.sheet.clearTracks());
  s.step(10);
  assert.equal(s.completed.length, 1);
  assert.deepEqual(s.poses, [1, 2, 3, 1]);
  s.invoke('onDestroy');
});

test('Spine addAnimation queues the idle loop after a one-shot, retaining phase and delay', async t => {
  const s = await sheets(t);
  let intro, idle;
  s.step(0, c => {
    intro = c.sheet.setAnimation(0, 'hop', false);
    idle = c.sheet.addAnimation(0, 'rest', true, .2);
    assert.equal(c.sheet.track, intro);
    assert.throws(() => c.sheet.addAnimation(1, 'rest', true), /track 0/);
    assert.throws(() => c.sheet.addAnimation(0, 'bad', false), /missing|bad/);
    for (const delay of [-.01, NaN, Infinity]) {
      assert.throws(() => c.sheet.addAnimation(0, 'rest', true, delay), /delay/);
    }
  });
  s.step(1.15);
  assert.deepEqual(s.completed, [intro]);
  assert.deepEqual(s.poses, [1, 5, 9]);
  s.image.active = false;
  s.step(2);
  s.image.active = true;
  s.step(.15, c => assert.equal(c.sheet.track, idle));
  s.step(.28);
  assert.deepEqual(s.poses, [1, 5, 9, 1, 2]);
  s.step(.82);
  assert.deepEqual(s.completed, [intro, idle]);
  assert.equal(s.poses.at(-1), 1);
  s.invoke('onDestroy');
});

test('Spine queued playback survives a long frame but stops on replacement, clear or callback cancellation', async t => {
  const s = await sheets(t);
  let first, second, last;
  s.step(0, c => {
    c.sheet.clearTracks();
    first = c.sheet.addAnimation(0, 'hop', false);
    second = c.sheet.addAnimation(0, 'hop', false);
    last = c.sheet.addAnimation(0, 'rest', true);
  });
  s.step(2.49, c => {
    assert.deepEqual(s.completed, [first, second]);
    assert.equal(c.sheet.track, last);
    assert.equal(s.poses.at(-1), 2);
    c.sheet.addAnimation(0, 'hop', false);
    c.sheet.setAnimation(0, 'rest', false);
  });
  s.step(2.5, c => {
    assert.equal(c.sheet.track.animation.name, 'rest');
    first = c.sheet.setAnimation(0, 'hop', false);
    c.sheet.addAnimation(0, 'rest', true);
  });
  s.complete = (c, entry) => {
    assert.equal(entry, first);
    c.sheet.clearTracks();
  };
  s.step(2.5);
  s.step(2, c => assert.equal(c.sheet.track, null));
  assert.equal(s.poses.at(-1), 9);
  s.invoke('onDestroy');
});

test('Spine completion can switch tracks, replay a one-shot and detach data during the callback', async t => {
  const s = await sheets(t);
  s.complete = (c, entry) => {
    assert.equal(entry, c.track);
    s.completed.push(entry.animation.name);
    if (s.completed.length < 3) c.track = c.sheet.setAnimation(0, 'hop', false);
    else {
      assert.equal(c.sheet.skeletonData.decRef().refCount, 0);
      c.sheet.skeletonData = null;
    }
  };
  s.step(1.1);
  s.step(.275);
  s.step(2);
  s.step(1.1);
  s.step(3);
  assert.deepEqual(s.poses, [1, 5, 6, 9, 5, 9, null]);
  assert.deepEqual(s.completed, ['rest', 'hop', 'hop']);
  s.invoke('onDestroy');
});

test('Spine callback destruction cancels playback and preserves a replacement sprite', async t => {
  const s = await sheets(t);
  s.complete = (c, entry) => {
    s.completed.push(entry);
    c.sheet.node.getComponent('cc.Sprite').spriteFrame = c.replacement;
    c.sheet.destroy();
  };
  s.step(1.375, (c, sp, valid) => {
    assert.equal(valid(c.sheet), false);
    assert.equal(c.sheet.node.getComponent(sp.Skeleton), null);
  });
  s.step(3);
  assert.deepEqual(s.poses, [1, 2, 4]);
  assert.equal(s.completed.length, 1);
  s.invoke('onDestroy');
});

test('dynamic Spine validates destinations, detaches destroyed components and retires invalid images', async t => {
  const s = await sheets(t);
  s.step(0, (c, sp, valid) => {
    const actor = c.sheet, node = actor.node, data = actor.skeletonData;
    assert.equal(valid(actor), true);
    assert.throws(() => node.addComponent(sp.Skeleton), /Duplicate/);
    assert.throws(() => c.node.addComponent(sp.Skeleton), /Duplicate/);
    assert.throws(() => actor.setAnimation(1, 'rest', true), /track 0/);
    assert.throws(() => actor.setAnimation(0, 'missing', true), /missing/);
    assert.throws(() => actor.setSkin('missing'), /skin/);
    assert.throws(() => { actor.skeletonData = {}; }, /SkeletonData/);
    assert.equal(actor.destroy(), true);
    assert.deepEqual(s.poses, [1, null]);
    assert.equal(actor.destroy(), false);
    assert.equal(valid(actor), false);
    assert.equal(node.getComponent(sp.Skeleton), null);
    const replacement = c.sheet = node.addComponent(sp.Skeleton);
    replacement.skeletonData = data;
    replacement.setCompleteListener(() => { throw Error('stale callback'); });
    replacement.setAnimation(0, 'rest', true);
  });
  s.image.hasImage = false;
  s.step(10, (c, sp, valid) => {
    assert.equal(valid(c.sheet), false);
    assert.throws(() => c.sheet.node.addComponent(sp.Skeleton), /UiImage/);
  });
  s.image.hasImage = true;
  s.step(10, (c, sp, valid) => assert.equal(valid(c.sheet), false));
  assert.deepEqual(s.completed, []);
  s.invoke('onDestroy');
});

test('source comparison checks actual TypeScript and sidecar bytes only for reachable asset modules', t => {
  const f = fixture(t);
  const source = path.join(f.project, 'Original');
  const text = 'export class Helper { run() {} }';
  f.write('CreatorScripts/main.ts', 'import "./assets/a"; import "./assets/b"; import "./assets/c"; import "./assets/d";');
  for (const name of ['a', 'b', 'c', 'd']) {
    f.write('CreatorScripts/assets/' + name + '.ts', text);
    if (name !== 'd') f.write('Original/assets/' + name + '.ts', name === 'b' ? '\uFEFF' + text : text);
  }
  for (const prefix of ['CreatorScripts', 'Original']) f.write(prefix + '/assets/a.ts.meta', { uuid });
  f.write('Original/assets/b.ts.meta', { uuid });
  f.write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1, components: [
    { className: 'Root', entry: 'main.ts', projections: {
      'assets/a.ts': { className: 'Helper', mode: 'namedClass', members: ['run'] },
    } },
  ] });
  const plain = auditProject(ts, f.project);
  assert.equal(plain.comparison, undefined);
  const result = auditProject(ts, f.project, { source });
  assert.deepEqual(result.comparison, {
    compared: 4, same: 2, changed: 1, missing: 1, metaSame: 1, pairsSame: 1,
    whole: 1, projectedOnly: 1, outsideAssets: 1,
  });
  assert.deepEqual(result.sources.map(({ comparison }) => comparison), [
    { script: 'same', meta: 'same' },
    { script: 'changed', meta: 'missing-local' },
    { script: 'same', meta: 'missing-both' },
    { script: 'missing-original', meta: 'missing-both' },
    undefined,
  ]);
  assert.deepEqual(readdirSync(path.join(source, 'assets')).sort(), ['a.ts', 'a.ts.meta', 'b.ts', 'b.ts.meta', 'c.ts']);
  f.write('Original/assets/d.ts', text);
  mkdirSync(path.join(source, 'assets/d.ts.meta'));
  assert.throws(() => auditProject(ts, f.project, { source }), /invalid input/);
});

test('project audit groups mixed selections by file and reports unused redirects per entry', t => {
  const f = fixture(t);
  f.write('CreatorScripts/shared.ts', 'export class Helper { run() {} }');
  f.write('CreatorScripts/start.ts', 'import {Helper} from "./dep"; export const make = () => new Helper();');
  const redirects = { 'dep.ts': 'shared.ts', 'never.ts': 'shared.ts' };
  f.write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1, components: [
    { entry: 'start.ts', className: 'One', redirects, projections: {
      'shared.ts': { className: 'Helper', mode: 'namedClass', members: ['run'] },
    } },
    { entry: 'shared.ts', className: 'Two', redirects },
  ] });
  const result = auditProject(ts, f.project);
  assert.deepEqual(result.sources, [
    { file: 'shared.ts', whole: ['Two'], projected: ['One'] },
    { file: 'start.ts', whole: ['One'], projected: [] },
  ]);
  assert.deepEqual(result.entries[0].redirects, [
    { from: 'dep.ts', to: 'shared.ts', applied: true },
    { from: 'never.ts', to: 'shared.ts', applied: false },
  ]);
  assert.ok(result.entries[1].redirects.every(entry => !entry.applied));
});

test('verify recomputes JS from source even if the editor and Player agree on stale code', t => {
  const f = fixture(t);
  compileProject(ts, f.project);
  const player = path.join(f.project, 'Player');
  f.write('Player/build-manifest.ron', '()');
  const current = f.read();
  f.write('Player/' + f.output, current);
  f.write('Player/' + f.output + '.meta', f.sidecar);
  const verify = () => verifyProject(ts, f.project, { player });
  assert.equal(verify().mismatches, 0);
  const old = path.join(f.project, f.output);
  const before = statSync(old).mtimeMs;
  f.write('CreatorScripts/Greeting.ts', source.replace("'ready'", "'changed'"));
  const result = verify();
  assert.equal(result.mismatches, 1);
  const [row] = result.entries;
  assert.equal(row.className, 'Greeting');
  assert.equal(row.editor, row.player);
  assert.equal(row.metaMatches, true);
  assert.equal(row.editorMatches, false);
  assert.equal(row.playerMatches, false);
  assert.notEqual(row.expected, row.editor);
  assert.equal(f.read(), current);
  assert.equal(statSync(old).mtimeMs, before);
  assert.equal(compileProject(ts, f.project).changed, 1);
  assert.equal(verifyProject(ts, f.project).mismatches, 0);
  const [updated] = verify().entries;
  assert.equal(updated.editor, row.expected);
  assert.equal(updated.playerMatches, false);
  assert.equal(readFileSync(path.join(player, f.output), 'utf8'), current);
  f.write('Player/' + f.output, f.read());
  assert.equal(verify().mismatches, 0);
  f.write('Player/' + f.output + '.meta', 'changed');
  assert.equal(verify().entries[0].metaMatches, false);
  assert.equal(verify().mismatches, 1);
});

test('verification reports absent or modified bundles without running modules or creating caches', t => {
  const f = fixture(t);
  const player = path.join(f.project, 'Player');
  f.write('Player/build-manifest.ron', '()');
  f.write('CreatorScripts/log.ts', "throw Error('run'); export function record(v){}");
  f.write(f.output, 'edited');
  const [row] = verifyProject(ts, f.project, { player }).entries;
  assert.equal(row.player, null);
  assert.equal(row.playerMatches, false);
  assert.equal(row.metaMatches, false);
  assert.equal(row.editorMatches, false);
  assert.equal(f.read(), 'edited');
  rmSync(path.join(f.project, f.output));
  assert.equal(verifyProject(ts, f.project).entries[0].editor, null);
  assert.throws(() => f.read(), { code: 'ENOENT' });
  assert.ok(!readdirSync(f.project).includes('Library'));
  assert.throws(() => verifyProject(ts, f.project, { player: f.root }), /build-manifest/);
  f.write('ProjectSettings/CreatorScripts.json', { schemaVersion: 1,
    components: [{ ...f.settings, script: 'scripts/../foo.js' }] });
  assert.throws(() => verifyProject(ts, f.project), /Expected scripts/);
});

test('read-only project audit locates calls omitted by each component without evaluating modules', t => {
  const f = fixture(t);
  const readSettings = JSON.parse(readFileSync(path.join(f.project, 'ProjectSettings/CreatorScripts.json')));
  f.write('CreatorScripts/helper.ts', [
    'throw Error("never evaluate game code");',
    'export class Helper {',
    '  go() { this.engage(); }',
    '  engage() { this.end(); }',
    '  end() { finish(); }',
    '}',
    'function finish() {}',
  ].join('\n'));
  f.write('CreatorScripts/main.ts', [
    'import { Helper } from "./helper";',
    'export const run = () => new Helper().end();',
  ].join('\n'));
  const projection = { className: 'Helper', mode: 'namedClass', members: ['go'] };
  const component = readSettings.components[0];
  component.projections = { 'helper.ts': projection };
  f.write('ProjectSettings/CreatorScripts.json', readSettings);
  const files = () => readdirSync(f.project, { recursive: true }).sort()
    .map(name => [name, statSync(path.join(f.project, name)).mtimeMs]);
  const before = files();
  const result = auditProject(ts, f.project);
  assert.equal(result.modules, 2);
  assert.equal(result.omittedCalls, 1);
  assert.equal(result.omittedInstances, 1);
  assert.equal(result.omittedLocals, 0);
  assert.deepEqual(result.entries[0].instances, [
    { location: 'main.ts:2:39', file: 'helper.ts', className: 'Helper', method: 'end' },
  ]);
  assert.deepEqual(result.entries[0].classes[0], {
    file: 'helper.ts', className: 'Helper', requested: 1, members: ['go'], added: [],
    omittedCalls: [{ caller: 'go', method: 'engage', line: 3, column: 15 }],
  });
  assert.deepEqual(files(), before);
  projection.followThisCalls = true;
  f.write('ProjectSettings/CreatorScripts.json', readSettings);
  const complete = auditProject(ts, f.project);
  assert.equal(complete.omittedCalls, 0);
  assert.equal(complete.omittedInstances, 0);
  assert.equal(complete.omittedLocals, 1);
  assert.deepEqual(complete.entries[0].locals, [
    { name: 'finish', file: 'helper.ts', location: 'helper.ts:5:11', declaration: 'helper.ts:7:10' },
  ]);
  projection.declarations = ['finish'];
  f.write('ProjectSettings/CreatorScripts.json', readSettings);
  assert.equal(auditProject(ts, f.project).omittedLocals, 0);
  assert.deepEqual(complete.entries[0].classes[0].added, ['engage', 'end']);
  component.entry = '../outside.ts';
  f.write('ProjectSettings/CreatorScripts.json', readSettings);
  assert.throws(() => auditProject(ts, f.project), /Invalid project path/);
});

test('an explicit import retry discards the old module cache and queued work before setup', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/data.ts', "export const value = localStorage.getItem('value');");
  f.write('CreatorScripts/main.ts', `
    import { RetryableImportError } from '@mengine/creator';
    import { value } from './data';
    export { Greeting } from './Greeting';
    export const globals = { Message:'test' };
    if (value !== 'ready') {
      setTimeout(() => { throw Error('leaked timer'); }, 1);
      throw new RetryableImportError('incomplete import');
    }
    export function setup(c) { c.title.string = 'started once'; }
  `);
  const api = await evaluate(prepareComponent(ts, f.root, options, prefab).output);
  const a = instance();
  const ctx = a.context();
  let reads = 0;
  const warnings = [];
  ctx.storage = { getItem: () => ++reads === 1 ? 'pending' : 'ready' };
  ctx.log.warn = line => warnings.push(line);
  api.onAwake.call(a.receiver, ctx);
  api.onUpdate.call(a.receiver, ctx, 0.25);
  assert.equal(reads, 2);
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /incomplete import/);
  assert.equal(a.calls.filter(x => x === 'started once').length, 1);
});

test('only explicit import failures can retry, never after storage writes or during setup', async t => {
  for (const [operation, attempts, writes] of [
    ["throw new RetryableImportError('invalid')", 3, 0],
    ["throw new Error('invalid')", 1, 0],
    ["localStorage.setItem('x','1'); throw new RetryableImportError('invalid')", 1, 1],
    ["localStorage.removeItem('x'); throw new RetryableImportError('invalid')", 1, 1],
    ["localStorage.clear(); throw new RetryableImportError('invalid')", 1, 1],
    ["export function setup() { throw new RetryableImportError('invalid'); }", 1, 0],
    ["export function setup(c) { c.onLoad = () => { throw new RetryableImportError('invalid'); }; }", 1, 0],
  ]) {
    const f = fixture(t);
    f.write('CreatorScripts/main.ts', `
      import { RetryableImportError } from '@mengine/creator';
      export { Greeting } from './Greeting';
      export const globals = { Message:'test' };
      localStorage.getItem('x');
      ${operation}
    `);
    const api = await evaluate(prepareComponent(ts, f.root, options, prefab).output);
    const a = instance();
    const ctx = a.context();
    let read = 0, wrote = 0;
    const save = () => { ++wrote; return true; };
    ctx.storage = { getItem: () => ++read, setItem: save, clear: save };
    assert.throws(() => api.onAwake.call(a.receiver, ctx), /invalid/, operation);
    assert.equal(read, attempts, operation);
    assert.equal(wrote, writes, operation);
  }
});

test('serialized sprite arrays resolve before onLoad and share the resource cache without partial bindings', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    import { resources, SpriteFrame, Component } from 'cc';
    export { Greeting } from './Greeting';
    export const globals = { Message:'test' };
    class Stage extends Component {
      onLoad() {
        if (this.frames[0] !== resources.get('a/spriteFrame', SpriteFrame) ||
            this.frames[1] !== null || this.frames[2] !== this.frames[0] ||
            !(this.frames[0] instanceof SpriteFrame)) throw Error('lost reference or order');
        this.image.spriteFrame = this.frames[0];
      }
    }
    export function setup(c, bridge) {
      for (const invalid of [null, Array(4097), ['a/spriteFrame', 'b/spriteFrame'], ['__proto__'], Array(1)]) {
        let caught = false;
        try { bridge.spriteFrames(invalid); } catch { caught = true; }
        if (!caught || resources.get('a/spriteFrame', SpriteFrame)) throw Error('partial load');
      }
      const frames = bridge.spriteFrames(['a/spriteFrame', null, 'a/spriteFrame']);
      bridge.mount(c.node, Stage, { frames, image: c.icon });
    }
  `);
  compileProject(ts, f.project);
  const api = await evaluate(f.read());
  const a = instance();
  api.onAwake.call(a.receiver, a.context());
  assert.ok(a.calls.includes('assets/a.png'));
});

test('imported fixed steps keep unspent work on the component between updates', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    export { Greeting } from './Greeting';
    export const globals = { Message:'test' };
    export function setup(c, bridge) { c.steps = bridge.runSteps; c.left = 3; }
    export function frame(c) {
      const n = c.steps({maxSteps: c.left, budgetMs: 5}, () => { c.left--; return false; });
      c.title.string = n + '/' + c.left;
    }
  `);
  const api = await evaluate(prepareComponent(ts, f.root, options, prefab).output);
  const a = instance();
  for (const hook of ['onAwake','onEnable','onStart']) api[hook].call(a.receiver, a.context());
  for (let i = 0; i < 4; i++) api.onUpdate.call(a.receiver, a.context(), 0.016);
  assert.deepEqual(a.calls.slice(-4), ['1/2', '1/1', '1/0', '0/0']);
});

test('frame queue dispatch belongs to the current update and never leaks across scenes', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    export { Greeting } from './Greeting';
    export const globals = { Message:'test' };
    export function setup(c, bridge, host) {
      const queue = bridge.frameQueue({ capacity: 4, perFrame: 1 });
      for (const id of [1, 2, 3]) queue.enqueue(() => host().scene.getSessionValue('fx') + id)
        .then(text => { c.title.string = text; });
    }
  `);
  const api = await evaluate(prepareComponent(ts, f.root, options, prefab).output);
  const a = instance();
  function run(hook, key) {
    const ctx = a.context();
    ctx.scene.getSessionValue = () => key;
    api[hook].call(a.receiver, ctx, .016);
  }
  for (const hook of ['onAwake', 'onEnable', 'onStart']) run(hook, 'start:');
  run('onUpdate', 'first:');
  run('onUpdate', 'second:');
  run('onDisable', 'disabled:');
  run('onDestroy', 'destroyed:');
  assert.deepEqual(a.calls.filter(v => typeof v === 'string' && /:\d$/.test(v)), ['first:1', 'second:2']);
});

test('startup can hydrate scene state and use an imported scene field without a shortcut', async t => {
  const f = fixture(t);
  const route = {name: 'destination', document: 'assets/Fight.prefab'};
  f.write('CreatorScripts/main.ts', `
    export { Greeting } from './Greeting';
    export const globals = {Message:'test'};
    export function setup(c,bridge,host){
      c.hydrated = host().scene.getSessionValue('stage');
      c.enter = () => bridge.loadScene('destination');
    }
    export function launch(c){ c.title.string=c.hydrated; c.enter(); }
  `);
  const result = prepareComponent(ts, f.root, { ...options, sceneFields: [route] }, prefab);
  assert.deepEqual(result.behaviour.sceneFields, [route]);
  const api = await evaluate(result.output);
  assert.equal(api.fields.destination.type, 'string');
  const a = instance();
  const ctx = () => {
    const value = a.context();
    value.scene.getSessionValue = key => key === 'stage' ? '10' : 'other';
    return value;
  };
  a.receiver.destination = 'assets/scenes/Fight.mscene.ron';
  for (const hook of ['onAwake','onEnable','onStart']) api[hook].call(a.receiver, ctx());
  assert.deepEqual(a.calls.slice(-2), ['10', a.receiver.destination]);
  assert.throws(() => prepareComponent(ts, f.root, { ...options, sceneFields: [route,route] }, prefab), /unique scene/);
  assert.throws(() => prepareComponent(ts, f.root,
    { ...options, sceneFields: [{ ...route, name: 'icon' }] }, prefab), /Duplicate scene/);
  f.write('CreatorScripts/main.ts', `
    export { Greeting } from './Greeting';
    export const globals = {Message:'test'};
    export function setup(c,bridge){bridge.loadScene('constructor')}
  `);
  const invalid = await evaluate(prepareComponent(ts, f.root, options, prefab).output);
  assert.throws(() => invalid.onAwake.call(a.receiver,ctx()), /Unknown scene field/);
});

test('a sampled rig can animate a child image and keep rotation and lookup on its owner', async t => {
  const f = fixture(t);
  f.write('CreatorScripts/main.ts', `
    import { sp, resources, Color } from 'cc';
    export { Greeting } from './Greeting';
    export const globals = { Message: 'ok' };
    export function setup(c, bridge, host) {
      c.parent = c.node.children[0];
      c.display = c.parent.children[0];
      c.rig = bridge.mountSkeleton(c.parent, c.display);
      c.mount = bridge.mountSkeleton;
      resources.load('art/model', sp.SkeletonData, (err, data) => {
        if (err) throw err;
        c.rig.skeletonData = data;
        c.rig.color = new Color(128, 255, 0, 255);
        c.rig.setAnimation(0, 'rest', true);
      });
    }
    export function frame(c, dt, host) { host().frame(c, sp); }
  `);
  const { output } = bundle(ts, f.root, { ...f.settings, resourceRoots: ['art/model'] }, sheetResources());
  const api = await evaluate(output);
  const a = instance(), frames = [], colors = [];
  const owner = { lo: 4, hi: 8 }, image = { lo: 5, hi: 8 };
  const infos = {
    2: { hasImage: true, hasText: true, active: true, children: [owner] },
    4: { active: true, parent: a.receiver.fx, children: [image] },
    5: { active: true, hasImage: true, parent: owner, children: [] },
  };
  function invoke(name, dt, action) {
    const ctx = a.context();
    ctx.getNodeInfo = e => infos[e.lo];
    ctx.setImageSprite = (e, value) => { assert.deepEqual(e, image); frames.push(value?.spriteSliceId ?? null); };
    ctx.setImageColor = (e, value) => { assert.deepEqual(e, image); colors.push(value); };
    ctx.frame = (c, sp) => action?.(c, sp);
    api[name].call(a.receiver, ctx, dt);
  }
  for (const name of ['onAwake', 'onEnable', 'onStart']) invoke(name);
  invoke('onUpdate', .1, (c, sp) => {
    assert.equal(c.parent.getComponent(sp.Skeleton), c.rig);
    assert.equal(c.rig.node, c.parent);
    assert.equal(c.rig.color.r, 128);
    assert.equal(c.display.getComponent(sp.Skeleton), null);
    assert.throws(() => c.display.addComponent(sp.Skeleton), /Duplicate/);
    assert.throws(() => c.mount(c.parent, c.display), /Duplicate/);
    assert.throws(() => c.mount(c.parent, c.node), /descendant/);
  });
  assert.deepEqual(colors, [[128 / 255, 1, 0, 1]]);
  assert.deepEqual(frames, [1]);
  infos[5].active = false;
  invoke('onUpdate', .4);
  assert.deepEqual(frames, [1]);
  infos[5].active = true;
  invoke('onUpdate', .3, (c, sp) => {
    assert.deepEqual(frames, [1, 2]);
    assert.ok(c.rig.destroy());
    assert.throws(() => { c.rig.color = {}; }, /live UiImage/);
    assert.ok(c.display.addComponent(sp.Skeleton));
  });
  assert.deepEqual(frames, [1, 2, null]);
  invoke('onDestroy');
});
