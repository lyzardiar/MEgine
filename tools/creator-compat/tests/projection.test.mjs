import assert from 'node:assert/strict';
import { SourceMap } from 'node:module';
import { test } from 'node:test';
import ts from 'typescript';
import { projectClass } from '../compiler/projection.mjs';

const id = 'assets/script/app/Example.ts';
const selection = { className: 'Example', members: ['run'], mode: 'namedClass' };
const project = (source, overrides) => projectClass(ts, id, source, { ...selection, ...overrides });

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
    'class Example { get run() { return 7; } }', 'class Example { [compute()]() {} }',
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
