import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';
import { compileGraph } from '../compiler/graph.mjs';

const artifacts = fileURLToPath(new URL('../../../tmp/docs-artifacts/E539/', import.meta.url));

function project(t, files) {
  mkdirSync(artifacts, { recursive: true });
  const root = mkdtempSync(path.join(artifacts, 'graph-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  for (const [id, contents] of Object.entries(files)) {
    const file = path.join(root, id);
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, contents);
  }
  return { root, entry: 'assets/main.ts' };
}

test('redirect audit follows chained and bare aliases, excluding erased and unreachable imports', t => {
  const p = project(t, {
    'assets/main.ts': [
      'import type { Only } from "./typeOnly";',
      'import { run } from "./dep";',
      'import data from "game-json";',
      'export const go = (unused: Only) => run(data);',
    ].join('\n'),
    'bridge/run.ts': 'export function run(v) { return v; }',
    'bridge/data.json': '42',
  });
  const redirects = {
    'assets/dep.ts': 'redirect.ts', 'redirect.ts': 'bridge/run.ts',
    'game-json': 'bridge/data.json', 'assets/typeOnly.ts': 'absent.ts', 'unread.ts': 'bridge/run.ts',
  };
  const rows = [];
  const graph = compileGraph(ts, { ...p, redirects, inspectRedirect: row => rows.push(row) });
  assert.deepEqual(graph, compileGraph(ts, { ...p, redirects }));
  assert.deepEqual(rows, Object.entries(redirects).map(([from, to], i) => ({ from, to, applied: i < 3 })));
  assert.deepEqual(graph.files, ['assets/main.ts', 'bridge/run.ts', 'bridge/data.json']);
});

test('audit locates omitted initializers and accessors without selecting or executing them', t => {
  const p = project(t, {
    'assets/main.ts': [
      'import { Unit } from "./unit";',
      'const unit = new Unit();',
      'unit.kept();',
      'unit["score"] += Unit.increment;',
      'unit.external = 3;',
      'const other = { score: 4 }; other.score++;',
    ].join('\n'),
    'assets/unit.ts': [
      'export class Unit {',
      '  static increment = shouldNeverExecute();',
      '  external: number;',
      '  start = 5;',
      '  spare = 2;',
      '  get score() { return this.spare; }',
      '  set score(x: number) { this.spare = x; }',
      '  kept() { return this.start; }',
      '}',
    ].join('\n'),
  });
  const settings = { mode: 'namedClass', className: 'Unit', members: ['kept'] };
  const options = { ...p, projections: { 'assets/unit.ts': settings } };
  const state = [];
  const graph = compileGraph(ts, { ...options, inspectState: item => state.push(item) });
  assert.deepEqual(graph, compileGraph(ts, options));
  assert.doesNotMatch(graph.modules['assets/unit.ts'].code, /shouldNeverExecute/);
  assert.deepEqual(state.map(x => [x.location, x.field, x.kind]), [
    ['assets/main.ts:4:6', 'score', 'accessor'],
    ['assets/main.ts:4:23', 'increment', 'initializer'],
    ['assets/unit.ts:8:24', 'start', 'initializer'],
  ]);
});

test('read-only audit resolves unselected functions, enums and destructured state at authored locations', t => {
  const p = project(t, {
    'assets/main.ts': [
      'const { seed: selected } = failIfEvaluated();',
      'function missing() { return 8; }',
      'enum Rank { High = 7 }',
      'declare const hosted: number;',
      'export class Page {',
      '  value!: typeof missing;',
      '  omitted() { return missing(); }',
      '  go() {',
      '    const nested = (missing: Function) => missing();',
      '    const unrelated = { missing: true };',
      '    return [missing(), {selected}, Rank.High, hosted, unrelated.missing];',
      '  }',
      '}',
    ].join('\n'),
  });
  const options = { ...p, projections: {
    'assets/main.ts': { mode: 'namedClass', className: 'Page', members: ['value', 'go'] },
  } };
  const locals = [];
  const graph = compileGraph(ts, { ...options, inspectLocal: item => locals.push(item) });
  assert.deepEqual(graph, compileGraph(ts, options));
  assert.deepEqual(locals.map(r => [r.name, r.location, r.declaration]), [
    ['missing', 'assets/main.ts:11:13', 'assets/main.ts:2:10'],
    ['selected', 'assets/main.ts:11:25', 'assets/main.ts:1:15'],
    ['Rank', 'assets/main.ts:11:36', 'assets/main.ts:3:6'],
  ]);
});

test('a projected default instance still provides the named singleton binding', t => {
  const p = project(t, {
    'assets/main.ts': [
      'class Reader { read() { return reader; } }',
      'const reader = new Reader();',
      'export default reader;',
    ].join('\n'),
  });
  const projections = { 'assets/main.ts': {
    mode: 'defaultInstance', className: 'Reader', instanceName: 'reader', members: ['read'],
  } };
  const locals = [];
  compileGraph(ts, { ...p, projections, inspectLocal: item => locals.push(item) });
  assert.deepEqual(locals, []);
});

test('instance audit follows a typed receiver through an erased import and ignores masked code', t => {
  const p = project(t, {
    'assets/main.ts': [
      'import { Unit } from "./unit";',
      'import { Rules } from "./rules";',
      'export const current = new Unit();',
      'Rules.attach();',
    ].join('\n'),
    'assets/unit.ts': 'export class Unit { score(){return 5;} kept(){} missing(){} }',
    'assets/rules.ts': [
      'import type { Unit as Hero } from "db://assets/unit";',
      'import type { Unread } from "./unread";',
      'type Owner = { unit?: Hero };',
      'export class Rules {',
      '  static attach() {',
      '    const effects = new Map<number, (list:Owner[])=>number>();',
      '    effects.set(1, list => {',
      '      const src = list[0].unit;',
      '      if (!src) return 0;',
      '      src.kept();',
      '      ({score(){}}).score();',
      '      return src.score() + src["score"]();',
      '    });',
      '  }',
      '  static omitted(unit: Hero) { unit.missing(); }',
      '}',
    ].join('\n'),
    'assets/unread.ts': '!!! invalid TypeScript',
  });
  const projections = {
    'assets/unit.ts': { mode: 'namedClass', className: 'Unit', members: ['kept'] },
    'assets/rules.ts': { mode: 'namedClass', className: 'Rules', members: ['attach'] },
  };
  const report = [];
  const options = { ...p, projections, maxModules: 3 };
  const graph = compileGraph(ts, { ...options, inspectInstance: item => report.push(item) });
  assert.deepEqual(graph, compileGraph(ts, options));
  assert.deepEqual(report, [18, 32].map(column => ({
    location: 'assets/rules.ts:12:' + column, file: 'assets/unit.ts', className: 'Unit', method: 'score',
  })));
});

test('audit identifies direct calls to omitted imported methods with the original location', t => {
  const p = project(t, {
    'assets/main.ts': [
      'import { Panel as UI } from "./ui";',
      'import counter from "./stats";',
      'UI.open();',
      'counter["refresh"]();',
      'const button = UI.open;',
      'UI.show(); counter.total();',
      'UI.refresh(); counter.open();',
      'counter[choose()]();'
    ].join('\n'),
    'assets/ui.ts': 'export class Panel { static show() {} static open() {} refresh() {} }',
    'assets/stats.ts': 'class Stats { total() {} static open() {} refresh() {} } export default new Stats();',
  });
  const projections = {
    'assets/ui.ts': { mode: 'namedClass', className: 'Panel', members: ['show'] },
    'assets/stats.ts': { mode: 'defaultInstance', className: 'Stats', members: ['total'] },
  };
  const items = [];
  const options = { ...p, projections, sourceMap: true };
  const audit = compileGraph(ts, { ...options, inspectImport: found => items.push(found) });
  assert.deepEqual(items.map(x => [x.file, x.name, x.method]), [
    ['assets/ui.ts', 'Panel', 'open'], ['assets/stats.ts', 'default', 'refresh'],
  ]);
  assert.match(items[0].location, /assets\/main\.ts:3:/);
  assert.match(items[1].location, /assets\/main\.ts:4:/);
  assert.deepEqual(audit, compileGraph(ts, options));
});

test('a static use of an excluded named export or table entry fails at its importing TS line', t => {
  const p = project(t, {
    'assets/main.ts': [
      'import { Sound as S, Source, Unused } from "./fixture";',
      'const hidden = (): Unused => undefined;',
      'export function later() {',
      '  return new Source().play(S["rare"]);',
      '}',
    ].join('\n'),
    'assets/sound.ts': [
      'export class Source { play(path: string) { return path; } }',
      'const paths = { normal: "a", rare: "b" }; export { paths as Sound };',
      'export interface Unused {}',
    ].join('\n'),
  });
  const config = { className: 'Source', members: ['play'], mode: 'namedClass' };
  const graph = () => compileGraph(ts, { ...p, strictProjectionImports: true, projections: { 'assets/sound.ts': config },
    redirects: { 'assets/fixture.ts': 'assets/sound.ts' }, sourceMap: true });
  assert.throws(graph, /assets\/main\.ts:4:\d+ reads missing export Sound .*assets\/sound\.ts/);
  config.declarations = ['paths'];
  config.objectKeys = { paths: ['normal'] };
  assert.throws(graph, /assets\/main\.ts:4:\d+ reads excluded key Sound\.rare/);
  config.objectKeys.paths.push('rare');
  assert.equal(graph().files.length, 2);
});

test('projection preflight leaves dynamic access, unused names and shadowed locals alone', t => {
  const p = project(t, {
    'assets/main.ts': [
      'import * as Lib from "./data";',
      'export function lookup(k: string) { return Lib.paths[k]; }',
      'export function local(Lib: any) { return Lib.absent; }',
    ].join('\n'),
    'assets/data.ts': 'export const paths = { a: "x", b: "y" };',
  });
  const projections = { 'assets/data.ts': { mode: 'declarations', declarations: ['paths'], objectKeys: { paths: ['a'] } } };
  assert.equal(compileGraph(ts, { ...p, projections, strictProjectionImports: true }).files.length, 2);
  writeFileSync(path.join(p.root, 'assets/main.ts'), 'import * as Lib from "./data"; export const b = Lib.paths.b;');
  assert.throws(() => compileGraph(ts, { ...p, projections, strictProjectionImports: true }), /emitted JS.*excluded key paths\.b/);
  assert.throws(() => compileGraph(ts, { ...p, projections, strictProjectionImports: 'false' }), /boolean/);
  assert.equal(compileGraph(ts, { ...p, projections }).files.length, 2);
});

test('emits intact decorated classes, elides type imports and never runs the module', t => {
  const source = `
    import { _decorator, Component } from "cc";
    import { DEBUG } from "cc/env";
    import type { Item } from "./missing";
    import { Other } from "./also-missing";
    @_decorator.ccclass("Demo")
    export class Demo extends Component {
      @_decorator.property score = 0;
      async load(item: Item): Promise<Other> {
        if (DEBUG) this.score += await item.score();
        return item.other;
      }
    }
    throw new Error("must not execute");
  `;
  const options = project(t, { 'assets/main.ts': source, 'assets/unreachable.ts': 'const = ;' });
  const graph = compileGraph(ts, options);
  assert.equal(graph.entry, options.entry);
  assert.deepEqual(graph.files, [options.entry]);
  const { code, deps } = graph.modules[options.entry];
  assert.deepEqual(deps, { cc: 'cc', 'cc/env': 'cc/env' });
  assert.match(code, /__decorate\(/);
  assert.match(code, /this\.score = 0/);
  assert.match(code, /load\(item\)/);
  assert.match(code, /__awaiter/);
  assert.match(code, /P = Promise/);
  assert.match(code, /must not execute/);
  assert.equal(readFileSync(path.join(options.root, options.entry), 'utf8'), source);
});

test('canonicalizes asset aliases and relative paths, handles cycles, JS, JSON and index imports', t => {
  const options = project(t, {
    'assets/main.ts': `
      import "./feature";
      import "./feature/";
      import "db://assets/feature/index";
      import "assets/feature/index.ts";
      import "./data.json";
      // require("does-not-exist")
      obj.require("method");
      console.log("require('ignore')");
    `,
    'assets/feature/index.ts': 'import "."; export * from "../lib.js";',
    'assets/lib.js': 'exports.main = require("./main");',
    'assets/data.json': '\uFEFF{"中文":1,"__proto__":2}',
  });
  const { files, modules } = compileGraph(ts, { ...options, entry: './assets/main', maxModules: 4 });
  assert.deepEqual(files, ['assets/main.ts', 'assets/feature/index.ts', 'assets/data.json', 'assets/lib.js']);
  assert.deepEqual(modules[options.entry].deps, {
    './feature': 'assets/feature/index.ts',
    './feature/': 'assets/feature/index.ts',
    'db://assets/feature/index': 'assets/feature/index.ts',
    'assets/feature/index.ts': 'assets/feature/index.ts',
    './data.json': 'assets/data.json',
  });
  assert.equal(modules['assets/feature/index.ts'].deps['.'], 'assets/feature/index.ts');
  assert.deepEqual(modules['assets/lib.js'].deps, { './main': options.entry });
  assert.match(modules['assets/data.json'].code, /module\.exports = JSON\.parse/);
});

test('redirects missing canonical paths, existing files and explicit bare names without loading npm', t => {
  const options = project(t, {
    'assets/main.ts': 'import "./missing"; import "db://assets/existing"; import "@game/service";',
    'assets/existing.ts': 'const = ;',
    'bridge/replacement.ts': 'export const n = 1;',
  });
  const target = 'bridge/replacement.ts';
  const redirects = {
    'assets/missing.ts': target,
    'assets/existing.ts': target,
    '@game/service': target,
  };
  const graph = compileGraph(ts, { ...options, redirects });
  assert.deepEqual(graph.files, [options.entry, target]);
  assert.deepEqual(graph.modules[options.entry].deps, {
    './missing': target, 'db://assets/existing': target, '@game/service': target,
  });
  redirects[target] = 'assets/missing.ts';
  assert.throws(() => compileGraph(ts, { ...options, redirects }), /Circular redirect/);
});

test('reports original syntax errors and emitted JS dependency locations', t => {
  const options = project(t, {
    'assets/main.ts': '\nconst bad: = 1;',
    'assets/broken.ts': 'import "./unknown";',
    'assets/broken.json': '{',
  });
  assert.throws(() => compileGraph(ts, options), /assets\/main\.ts:2:\d+ TS\d+/);
  assert.throws(() => compileGraph(ts, { ...options, entry: 'assets/broken.ts' }),
    /assets\/broken\.ts:\d+:\d+ .*require\("\.\/unknown"\).*Cannot resolve/);
  assert.throws(() => compileGraph(ts, { ...options, entry: 'assets/broken.json' }), /assets\/broken\.json/);
});

test('rejects unsafe paths, unknown externals and dynamic or indirect imports', t => {
  const options = project(t, { 'assets/main.ts': '' });
  for (const spec of ['fs', 'node:fs', 'file:///tmp/a', 'https://host/file', 'C:/foo', '/foo',
    '..\\outside', '../../outside', 'db://assets/../outside', './node_modules/pkg',
    '__proto__', 'constructor', 'prototype', 'assets/aux.ts', './a\0b', './NODE_MODULES/pkg']) {
    writeFileSync(path.join(options.root, options.entry), 'require(' + JSON.stringify(spec) + ');');
    assert.throws(() => compileGraph(ts, options), /Unsafe module|Unsupported bare|Invalid project path/, spec);
  }
  for (const statement of ['require(path)', 'require("a" + b)', 'import(path)', 'const r = require; r(x)',
    'const r = { require }; r.require(x)']) {
    writeFileSync(path.join(options.root, options.entry), statement);
    assert.throws(() => compileGraph(ts, options), /Dynamic or indirect require/, statement);
  }
  assert.throws(() => compileGraph(ts, { ...options, redirects: { bad: '../escape.ts' } }), /Invalid project/);
});

test('blocks a directory symlink or Windows junction before following imports', t => {
  const options = project(t, { 'assets/main.ts': 'import "./link/target";', 'actual/target.ts': '' });
  symlinkSync(path.join(options.root, 'actual'), path.join(options.root, 'assets/link'),
    process.platform === 'win32' ? 'junction' : 'dir');
  assert.throws(() => compileGraph(ts, options), /Symlink or junction/);
  assert.throws(() => compileGraph(ts, { root: path.join(options.root, 'assets/link/'), entry: 'target.ts' }),
    /without symlinks/);
});

test('uses a single canonical file ID on case-insensitive Windows directories',
  { skip: process.platform !== 'win32' }, t => {
    const options = project(t, { 'assets/main.ts': 'import "./Main";' });
    const graph = compileGraph(ts, { ...options, maxModules: 1 });
    assert.deepEqual(graph.files, [options.entry]);
    assert.deepEqual(graph.modules[options.entry].deps, { './Main': options.entry });
  });

test('limits source bytes and modules, counting each reachable file once', t => {
  const source = 'import "./b"; import "./b.ts";';
  const second = '// 中文';
  const options = project(t, { 'assets/main.ts': source, 'assets/b.ts': second });
  const maxBytes = Buffer.byteLength(source + second);
  assert.equal(compileGraph(ts, { ...options, maxBytes, maxModules: 2 }).files.length, 2);
  assert.throws(() => compileGraph(ts, { ...options, maxBytes: maxBytes - 1 }), /maxBytes/);
  assert.throws(() => compileGraph(ts, { ...options, maxModules: 1 }), /maxModules/);
});

test('selected original methods reload with their own imports and source paths', t => {
  const original = [
    'import { coins } from "./rewards";',
    'import service from "./unavailable";',
    'class Model extends UnavailableBase {',
    '  displayed() { return coins + 1; }',
    '  request() { return service.post(); }',
    '}', 'throw new Error("not an entry point");',
  ].join('\r\n');
  const p = project(t, {
    'assets/main.ts': "export {default} from './logic/model';",
    'assets/logic/model.ts': original,
    'assets/logic/rewards.ts': 'export const coins = 10;',
  });
  const key = 'assets/logic/model.ts';
  const selection = { className:'Model', members:['displayed'], mode:'defaultInstance' };
  const graph = (projections = { [key]: selection }) => compileGraph(ts, { ...p, projections, sourceMap:true });
  const module = graph().modules[key];
  assert.match(module.code, /coins \+ 1/);
  assert.doesNotMatch(module.code, /unavailable|request|entry point/);
  assert.deepEqual(module.map.sources, ['CreatorScripts/' + key]);
  assert.deepEqual(module.deps, { './rewards':'assets/logic/rewards.ts' });
  writeFileSync(path.join(p.root, key), original.replace('coins + 1', 'coins + 2'));
  assert.match(graph().modules[key].code, /coins \+ 2/);
  assert.throws(() => graph({ [key]:selection, 'missing.ts':selection }), /Unreachable/);
  assert.throws(() => graph({ '../missing.ts':selection }), /project path/);
  writeFileSync(path.join(p.root, key), original.replace('displayed', 'renamed'));
  assert.throws(() => graph(), /Missing projection member/);
});
