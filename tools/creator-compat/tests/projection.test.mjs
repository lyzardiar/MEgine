import assert from 'node:assert/strict';
import { SourceMap } from 'node:module';
import { test } from 'node:test';
import ts from 'typescript';
import { projectClass } from '../compiler/projection.mjs';

const id = 'assets/script/app/Example.ts';
const selection = { className: 'Example', members: ['run'], mode: 'namedClass' };
const project = (source, overrides) => projectClass(ts, id, source, { ...selection, ...overrides });

test('an explicit host step leaves transitive game logic intact and the omitted call auditable', () => {
  const source = `class Example {
    run() { this.prepare(); }
    prepare() { this.send('ok'); }
    send(value) { this.remote(value); }
    remote(value) { throw Error('not configured'); }
  }`;
  const options = { ...selection, followThisCalls: true, hostMethods: ['send'] };
  let report;
  const text = projectClass(ts, id, source, options, undefined, r => { report = r; });
  assert.match(text, /prepare\(\) \{ this\.send/);
  assert.doesNotMatch(text, /send\(value|remote/);
  assert.deepEqual(report.added, ['prepare']);
  assert.deepEqual(report.omittedCalls, [
    { caller: 'prepare', method: 'send', line: 3, column: 22, hostProvided: true },
  ]);
  assert.match(project(source, { followThisCalls: true }), /remote\(value\)/);
});

test('host steps reject conflicts, typos and invalid call sites', () => {
  const code = 'class Example { run() { this.send(); } send() {} other() {} }';
  for (const hostMethods of ['send', ['send', 'send'], ['run'], ['constructor'], ['__proto__']]) {
    assert.throws(() => project(code, { followThisCalls: true, hostMethods }), /hostMethods/);
  }
  assert.throws(() => project(code, { hostMethods: ['send'] }), /followThisCalls/);
  for (const name of ['other', 'missing']) {
    assert.throws(() => project(code, { followThisCalls: true, hostMethods: [name] }), /no selected direct call/);
  }
});

test('projected fields keep defaults and source positions without evaluating Creator metadata', () => {
  const source = [
    'import { _decorator as deco, Node } from "cc";',
    'import * as api from "cc";',
    'const {property, property: exposed} = deco;',
    'class Example {',
    '  @property({displayName:"初始值", type: missing()}) run = 7;',
    '  @exposed active = true;',
    '  @deco.property(Node) actor = null;',
    '  @api._decorator.property get size() { return this.run; }',
    '}',
  ].join('\r\n');
  const text = project(source, { members: ['run', 'active', 'actor', 'size'] });
  assert.doesNotMatch(text, /@|missing\(/);
  for (const key of ['run = 7', 'active = true', 'actor = null', 'get size()']) {
    assert.equal(text.indexOf(key), source.indexOf(key));
  }
  transpile(text);
});

test('custom decorators with the same spelling remain executable', () => {
  const source = [
    'import {property} from "./custom";',
    'import { _decorator } from "cc";',
    'class Example { @property() @_decorator.property({}) run = 2; }',
  ].join('\n');
  const text = project(source);
  assert.match(text, /@property\(\)/);
  assert.doesNotMatch(text, /@_decorator/);
  assert.equal(text.indexOf('run = 2'), source.indexOf('run = 2'));
});

test('opt-in direct calls include nested helpers once and preserve positions and explicit defaults', () => {
  const source = `class Example {
    finish() { this.run(); }
    private detail() { this['finish']?.(); }
    run(arg = this.seed()) { return () => (this as Example).detail!(); }
    seed() { return 5; }
    unused() { this.finish(); }
  }`;
  assert.doesNotMatch(project(source), /private detail/);
  const selected = project(source, { followThisCalls: true });
  assert.equal(selected.indexOf('private detail'), source.indexOf('private detail'));
  assert.equal(selected.indexOf('finish() {'), source.indexOf('finish() {'));
  assert.equal(selected.indexOf('seed() {'), source.indexOf('seed() {'));
  assert.doesNotMatch(selected, /unused/);
  transpile(selected);
});

test('calls respect lexical this, static context and dynamic lookup boundaries', () => {
  const source = `class Example {
    run() {
      function nested() { this.other(); }
      const child = { callback() { this.other(); } };
      class Inner { method() { this.other(); } }
      this[key](); this.staticHelper();
    }
    static shared() { this.staticHelper(); this.other(); }
    static staticHelper() { return 'class'; }
    other() { return 'instance'; }
    task = () => this.other();
  }`;
  const select = (...members) => project(source, { members, followThisCalls: true });
  assert.doesNotMatch(select('run'), /return '(instance|class)'/);
  assert.match(select('shared'), /return 'class'/);
  assert.doesNotMatch(select('shared'), /return 'instance'/);
  assert.match(select('task'), /return 'instance'/);
});

test('implicit methods receive the same projection checks as explicit members', () => {
  const opts = { followThisCalls: true };
  assert.throws(() => project('class Example { run() {} }', { followThisCalls: 1 }), /boolean/);
  assert.throws(() => project('class Example extends Base { run() { this.f(); } f() { super.f(); } }', opts), /heritage/);
  assert.throws(() => project('class Example { run() { this.__proto__(); } __proto__() {} }', opts), /Invalid referenced/);
  assert.throws(() => project('class Example { run() { this.f(); } f(): void; f() {} }', opts), /concrete|Duplicate/);
});

test('selected class registration is explicit and checked against the source decorator', () => {
  const source = [
    "import { Component } from 'cc';",
    "@sideEffect()",
    "@ccclass('Panel')",
    "export class Example extends Component { run() { return 3; } }",
  ].join('\n');
  const options = { heritage:true, ccclass:'Panel' };
  assert.doesNotMatch(project(source, { heritage:true }), /_decorator|sideEffect|Panel/);
  const selected = project(source, options);
  assert.doesNotMatch(selected, /sideEffect/);
  assert.match(selected, /_decorator\.ccclass\("Panel"\)\(Example\)/);
  assert.equal(selected.indexOf('run()'), source.indexOf('run()'));
  transpile(selected);
  assert.throws(() => project(source, { ccclass:'Panel' }), /requires a class export/);
  assert.throws(() => project(source, { ...options, mode:'defaultInstance' }), /requires a class export/);
  assert.throws(() => project(source, { ...options, ccclass:'Example' }), /literal @ccclass/);
  for (const replacement of ['chooseName()', "'Panel', 42"]) {
    assert.throws(() => project(source.replace("'Panel'", replacement), options), /literal @ccclass/);
  }
  for (const replacement of ['', "@ccclass('Panel') @ccclass('Panel')"]) {
    assert.throws(() => project(source.replace("@ccclass('Panel')", replacement), options), /single @ccclass/);
  }
  assert.match(project(source.replace("@ccclass('Panel')", '@ccclass'), { heritage:true, ccclass:'Example' }),
    /_decorator\.ccclass\("Example"\)\(Example\)/);
});

function transpile(source) {
  const result = ts.transpileModule(source, {
    fileName: id,
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2016,
      experimentalDecorators: true,
      useDefineForClassFields: false,
      esModuleInterop: true,
      sourceMap: true,
    },
    reportDiagnostics: true,
  });
  assert.deepEqual(result.diagnostics, []);
  return { code: result.outputText, map: new SourceMap(JSON.parse(result.sourceMapText)) };
}

test('preserves selected members and elides imports needed only by discarded code', () => {
  const source = [
    'import "./side-effect";',
    'import {} from "./empty";',
    'import { Base, install } from "./other";',
    'import { value } from "./kept";',
    'import type { Item } from "./types";',
    'import unused = require("./require");',
    'install();',
    '@install() export default class Example extends Base {',
    '  static { install(); }',
    '  constructor() { super(); install(); }',
    '  private static readonly KEY = "kept";',
    '  private last = "";',
    '  drop() { install(); }',
    '  private async run<T>(item: Item) {',
    '    this.last = await value(Example.KEY, item);',
    '  }',
    '}',
    'export default new Example();',
  ].join('\n');
  const projected = project(source, { members: ['run', 'KEY', 'last'] });
  assert.ok(projected.includes('import { Base, install } from "./other";'));
  assert.doesNotMatch(projected, /side-effect|empty|extends|@install|drop\(|constructor|\.\/require/);
  for (const line of [10, 11, 13, 14, 15]) {
    assert.equal(projected.split('\n')[line], source.split('\n')[line]);
  }
  const { code } = transpile(projected);
  assert.doesNotMatch(code, /install|side-effect|\.\/other|\.\/types|\.\/empty|\.\/require/);
  assert.deepEqual(code.match(/require\([^)]+\)/g), ['require("./kept")']);
  assert.match(code, /exports.Example = Example/);
  assert.match(code, /Example.KEY = "kept"/);
  assert.match(code, /__awaiter/);
});

test('honors BOM, CRLF, supplementary characters and original source map coordinates', () => {
  const method = 'run() { return "中文🦖" + probe(); }';
  const source = '\uFEFFconst previous = "🐈";\r\n// comment\u2028class Example { drop = "中文🦖"; ' +
    method + ' }\r\n';
  const projected = project(source);
  assert.equal(projected.indexOf(method), source.indexOf(method));
  assert.equal(projected[0], '\uFEFF');
  assert.deepEqual(projected.slice(0, source.length).match(/\r\n|\u2028/g), ['\r\n', '\u2028', '\r\n']);
  const { code, map } = transpile(projected);
  const lines = code.split('\n');
  const row = lines.findIndex(line => line.includes('probe()'));
  const original = map.findEntry(row, lines[row].indexOf('probe()'));
  assert.equal(original.originalLine, 2);
  assert.equal(original.originalColumn, source.split('\u2028')[1].indexOf('probe()'));
});

test('exports the class or a single named or anonymous instance without the old initializer', () => {
  const source = 'class Example { run() { return cfgReader.data; } } const cfgReader = init();';
  const klass = transpile(project(source, { mode: 'defaultClass' })).code;
  assert.match(klass, /exports.default = Example;/);
  assert.doesNotMatch(klass, /new Example|init\(/);
  const named = transpile(project(source, { mode: 'defaultInstance', instanceName: 'cfgReader' })).code;
  assert.match(named, /const cfgReader = new Example\(\);\s+exports.default = cfgReader;/);
  assert.match(named, /return cfgReader.data/);
  assert.doesNotMatch(named, /init\(/);
  const anonymous = transpile(project('class Example { run() {} }', { mode: 'defaultInstance' })).code;
  assert.match(anonymous, /exports.default = new Example\(\);/);
});

test('rejects ambiguous or unimplementable selections and reports syntax errors at the original location', () => {
  for (const source of [
    'class Other { run() {} }', 'class Example {}', 'class Example {} class Example {}',
    'abstract class Example { abstract run(): void; }', 'declare class Example { run(): void; }',
    'class Example { run(): void; run() {} }', 'class Example { run() {} run() {} }',
    'class Example { get run() { return 7; } get run() { return 8; } }', 'class Example { [compute()]() {} }',
    'class Example { run() {} [compute()]() {} }', 'class Example { declare run: string; }',
  ]) {
    assert.throws(() => project(source), /Example\.ts:/, source);
  }
  assert.throws(() => project('class Example {\n  run() { const x = ; }\n}'), /Example\.ts:2:\d+ TS\d+/);
});

test('rejects invalid export names, import conflicts, duplicates and unsafe member names', () => {
  const source = 'import { existing } from "./other"; class Example { run() {} }';
  for (const config of [
    { mode: 'unknown' }, { className: 'Example; install()' }, { members: [] }, { members: 'run' },
    { members: ['run', 'run'] }, { members: ['constructor'] }, { members: ['__proto__'] },
    { instanceName: 'cfgReader' },
    ...['Example', 'existing', 'foo(); install()', 'eval', 'require', 'exports', 'default', ''].map(
      instanceName => ({ mode: 'defaultInstance', instanceName })),
  ]) {
    assert.throws(() => project(source, config), /Example\.ts:/);
  }
});

test('retains selected declarations, concrete inheritance and accessors at source offsets', () => {
  const source = [
    'import Base from "./base";',
    'export enum Kind { A = 3 }',
    'const multiplier = 2;',
    'export let scale = 1;',
    'function factor(x: number) { return x * multiplier * scale; }',
    'const dropped = sideEffect();',
    'abstract class Example extends Base implements A {',
    '  constructor(value: number) { super(factor(value)); }',
    '  get code() { return Kind.A + this.value; }',
    '  set code(value: number) { this.value = value; }',
    '  abstract omitted(): void;',
    '  run() { return super.run() + this.code; }',
    '}',
  ].join('\n');
  const projected = project(source, { members: ['run', 'code', 'constructor'], heritage: true,
    declarations: ['factor', 'Kind', 'multiplier', 'scale'] });
  assert.doesNotMatch(projected, /omitted|implements|sideEffect/);
  for (const name of ['super(factor', 'enum Kind', 'const multiplier', 'export let scale', 'get code', 'set code', 'extends Base']) {
    assert.equal(projected.indexOf(name), source.indexOf(name));
  }
  const { code } = transpile(projected);
  assert.match(code, /require\("\.\/base"\)/);
  assert.match(code, /super\(factor\(value\)\)/);
  assert.match(code, /get code\(\)/);
  assert.match(code, /set code\(value\)/);
  assert.match(code, /super\.run\(\) \+ this\.code/);
  assert.match(code, /exports\.Kind/);
  assert.throws(() => project(source), /super requires heritage/);
  assert.throws(() => project(source, { mode: 'defaultInstance' }), /abstract class/);
});

test('fails on incomplete or ambiguous constructor, accessor and top-level selections', () => {
  const cls = 'class Example { run() {} }';
  for (const extra of [
    'const k = 1, unrelated = start();', 'let k:number;', 'var k = 1;', 'export default function k() {}',
    'import {k} from "./dep";', 'declare const k:number;', 'const k=1;const k=2;', 'const other=42;',
  ]) {
    assert.throws(() => project(extra + cls, { declarations: ['k'] }), /Example\.ts:/);
  }
  for (const values of [{ heritage: 1 }, { heritage: true }, { declarations: ['k', 'k'] },
    { declarations: ['Example'] }, { declarations: 'k' }, { declarations: ['k()'] }]) {
    assert.throws(() => project(cls, values), /Example\.ts:/);
  }
  for (const members of ['constructor(a:number); constructor() {}', 'constructor() {} constructor() {}']) {
    assert.throws(() => project('class Example { ' + members + ' }', { members: ['constructor'] }), /Example\.ts:/);
  }
  assert.throws(() => project('class Example { get run(){return 1} static set run(a:number){} }'), /Duplicate/);
  assert.throws(() => project('class Example { get run(){return 1} set run(a:number){} run(){} }'), /Duplicate/);
});

test('declarations alone retain original enums, shared state and function locations without starting an SDK', () => {
  const source = [
    'import "boot";',
    'import { install } from "./sdk";',
    'install();',
    'const scale = 3;',
    'export enum Mode { Before = 7, After }',
    'export const records = new Map<number, number>();',
    'export function remember(id: number) { records.set(id, Mode.After * scale); }',
    'export class Page { static boot = install(); }',
  ].join('\r\n');
  const projected = projectClass(ts, id, source, {
    mode: 'declarations', declarations: ['scale', 'Mode', 'records', 'remember'],
  });
  assert.equal(projected.indexOf('function remember'), source.indexOf('function remember'));
  const { code, map } = transpile(projected);
  assert.doesNotMatch(code, /sdk|install|boot|Page|require\s*\(/);
  const exports = {};
  Function('exports', code)(exports);
  assert.equal(exports.Mode.After, 8);
  exports.remember(4);
  assert.equal(exports.records.get(4), 24);
  const line = code.split('\n').findIndex(line => line.includes('records.set'));
  assert.equal(map.findEntry(line, code.split('\n')[line].indexOf('records.set')).originalLine, 6);
});

test('declaration selection rejects ambiguous, missing and non-executable exports', () => {
  const select = (source, options = {}) => projectClass(ts, id, source, {
    mode: 'declarations', declarations: ['Key'], ...options,
  });
  assert.throws(() => select('export enum Key {}', { members: ['run'] }), /only mode/);
  assert.throws(() => select('export enum Key {}', { declarations: [] }), /nonempty/);
  assert.throws(() => select('export enum Key {}', { declarations: ['Key', 'Key'] }), /unique/);
  assert.throws(() => select('export const Key = 1, Boot = start();'), /one initialized/);
  assert.throws(() => select('export declare enum Key {}'), /one initialized/);
  assert.throws(() => select('export class Key {}'), /one initialized/);
  assert.throws(() => select('const Key = 4; export type { Key };'), /exported value/);
  assert.throws(() => select('const Key = 4; export { type Key };'), /exported value/);
  assert.throws(() => select('const Key = 4; export { Key } from "./side";'), /exported value/);
  assert.throws(() => select('export const Key = 4; export { Key };'), /duplicate projected export/);
  assert.throws(() => select('const Key = 4; export { Key as __proto__ };'), /Invalid/);
  assert.throws(() => select('export const Other = 3;'), /Missing/);
});

test('keeps local named and aliased exports of selected values without adjacent side effects', () => {
  const source = [
    'import {start} from "./side";',
    'const ignored = start(); const first = 3; const second = 5;',
    'export { ignored, first /* , */, ignored as other, second as visible };',
    'export {first as notLocal} from "./side";',
  ].join('\n');
  const selected = projectClass(ts, id, source, { mode: 'declarations', declarations: ['first', 'second'] });
  assert.equal(selected.indexOf('second as visible'), source.indexOf('second as visible'));
  const out = {};
  Function('exports', transpile(selected).code)(out);
  assert.deepEqual(out, { first: 3, visible: 5 });
});

test('an original class and a separately exported lookup share one selected module', () => {
  const source = 'const Paths = {attack: "sound/a", unused: startSDK()};\n' +
    'class Example { run() { return Paths.attack; } }\n' +
    'Paths.other = startSDK();\nexport { Paths };';
  const selected = project(source, { declarations: ['Paths'], objectKeys: { Paths: ['attack'] } });
  const out = {};
  Function('exports', transpile(selected).code)(out);
  assert.equal(new out.Example().run(), 'sound/a');
  assert.deepEqual(out.Paths, { attack: 'sound/a' });
  assert.throws(() => project(source.replace('export { Paths };', 'export { Paths as Example };'),
    { declarations: ['Paths'] }), /duplicate projected export/);
});

test('factory table selection keeps executable assignments and source offsets for original constructors', () => {
  const source = [
    'import { Unused } from "./unused";',
    'export const actors: Record<string, Function> = {',
    '  11: (n: number) => n * 2 /* 🌟 */ ,',
    '  18: () => new Unused(),',
    '  "rare": () => 6,',
    '  other: () => failure()',
    '};',
  ].join('\r\n');
  const pick = keys => projectClass(ts, id, source, {
    mode: 'declarations', declarations: ['actors'], objectKeys: { actors: keys },
  });
  for (const keys of [['11', 'rare'], ['rare'], ['11'], ['other']]) {
    const projected = pick(keys);
    assert.doesNotMatch(transpile(projected).code, /Unused|require\(/);
    const exports = {};
    Function('exports', transpile(projected).code)(exports);
    assert.deepEqual(Object.keys(exports.actors), keys);
    if (keys.includes('11')) assert.equal(exports.actors[11](3), 6);
    if (keys.includes('rare')) {
      assert.equal(exports.actors.rare(), 6);
      assert.equal(source.indexOf('"rare"'), projected.indexOf('"rare"'));
    }
  }
});

test('factory selection rejects dynamic tables and ambiguous or absent keys', () => {
  const pick = (value, objectKeys = { actors: ['1'] }) => projectClass(ts, id,
    'export const actors = ' + value + ';', { mode: 'declarations', declarations: ['actors'], objectKeys });
  for (const contents of ['{1:0, ...extras}', '{1:0, [key]:0}', '{1:0, item}', '{1:0, get x(){return 1}}']) {
    assert.throws(() => pick(contents), /static property/);
  }
  assert.throws(() => pick('{1:0, "1":0}'), /duplicate/);
  assert.throws(() => pick('{1:0, __proto__:null}'), /Invalid/);
  assert.throws(() => pick('makeTable()'), /literal/);
  assert.throws(() => pick('{}'), /Missing object key/);
  for (const keys of [{ unknown: ['1'] }, { actors: [] }, { actors: [1] }, { actors: ['1', '1'] }]) {
    assert.throws(() => pick('{1:0}', keys), /unique object keys/);
  }
});
