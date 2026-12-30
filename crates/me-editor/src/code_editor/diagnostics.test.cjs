// Run with node --test and ME_TYPESCRIPT pointing at the project's typescript.js.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { createHash } = require('node:crypto');

const repo = path.resolve(__dirname, '../../../..');
const output = path.resolve(process.env.ME_TS_TEST_ROOT || path.join(repo, 'tmp/docs-artifacts/code-language'));
const compiler = process.env.ME_TYPESCRIPT || require.resolve('typescript', { paths: [path.join(repo, 'demos/godot-tps-demo'), process.cwd()] });
const worker = fs.readFileSync(path.join(__dirname, 'diagnostics.cjs'), 'utf8');
const entry = 'assets/代码/main.ts';
const target = 'assets/代码/value.ts';
const hash = text => createHash('sha256').update(text).digest('hex');
const config = {
    compilerOptions: { strict: true, target: 'ES2022', moduleResolution: 'Bundler', module: 'ESNext', lib: ['ES2022'], paths: { '@lib/*': ['./assets/代码/*'] } },
    include: ['assets/代码/**/*.ts', 'sdk/**/*.ts'],
};
let stage, root, lib;

function write(relative, text) {
    const file = path.join(root, relative);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, text);
}

test.before(() => {
    fs.mkdirSync(output, { recursive: true });
    stage = fs.mkdtempSync(path.join(output, 'language-'));
    root = path.join(stage, 'project 测试');
    lib = path.join(root, 'node_modules/typescript/lib');
    fs.mkdirSync(lib, { recursive: true });
    fs.copyFileSync(compiler, path.join(lib, 'typescript.js'));
    for (const name of fs.readdirSync(path.dirname(compiler))) {
        if (/^lib\..*\.d\.ts$/.test(name)) fs.copyFileSync(path.join(path.dirname(compiler), name), path.join(lib, name));
    }
    write('tsconfig.json', JSON.stringify(config));
    write(entry, 'const onDisk = 1;');
    write(target, '\ufeffexport const saved = false;');
});

test.after(() => {
    if (stage && path.dirname(stage) === output && path.basename(stage).startsWith('language-')) fs.rmSync(stage, { recursive: true });
});

function run(action, request = {}) {
    const result = spawnSync(process.execPath, ['-e', worker, '--', path.join(lib, 'typescript.js'), root], {
        cwd: root, input: JSON.stringify({ assets: 'assets', entry, action, overlays: [], ...request }), encoding: 'utf8',
        timeout: 30000, windowsHide: true, maxBuffer: 3 * 1024 * 1024,
    });
    assert.ifError(result.error);
    assert.equal(result.status, 0, result.stderr);
    return JSON.parse(result.stdout);
}

const main = 'import { speed } from "@lib/value";\r\nconst icon = "🚀"; const p = { speed };\r\n';
const value = '// 🚀\r\nexport const speed = 42;\r\n';
const drafts = [{ path: entry, text: main }, { path: target, text: value }];
const caret = main.lastIndexOf('speed') + 1;

test('definition resolves a path alias and both unsaved tabs across UTF-16, BOM and CRLF', () => {
    const result = run('definition', { overlays: drafts, caret });
    assert.equal(result.limited, undefined);
    assert.deepEqual(result.diagnostics.map(d => [d.path, d.line, d.column]), [[target, 2, 14]]);
    assert.equal(result.versions[target], hash(value));
    assert.notEqual(result.versions[target], hash(fs.readFileSync(path.join(root, target), 'utf8')));
});

test('references include import and use but exclude shadowed names, text and comments', () => {
    const extra = 'function local(speed: string) { return speed; }\r\n// speed\r\nconst s = "speed";';
    const result = run('references', { entry: target, caret: value.indexOf('speed'), overlays: [{ path: entry, text: main + extra }, drafts[1]] });
    assert.equal(result.limited, undefined);
    assert.equal(result.total, 3);
    assert.deepEqual(result.diagnostics.map(d => [d.path, d.line, d.column]).sort(), [[entry, 1, 10], [entry, 2, 32], [target, 2, 14]].sort());
});

test('rename is complete, uses TS shorthand affixes, and never writes files', () => {
    const result = run('rename', { entry: target, overlays: drafts, caret: value.indexOf('speed'), rename: '速度' });
    assert.equal(result.limited, undefined);
    assert.equal(result.total, 3);
    assert.deepEqual(result.versions, { [entry]: hash(main), [target]: hash(value) });
    assert.deepEqual(result.diagnostics.map(d => [d.old, d.replacement]).sort(), [['speed', '速度'], ['speed', '速度'], ['speed', 'speed: 速度']].sort());
    assert.equal(fs.readFileSync(path.join(root, entry), 'utf8'), 'const onDisk = 1;');
    assert.equal(fs.readFileSync(path.join(root, target), 'utf8'), '\ufeffexport const saved = false;');
    assert.equal(fs.existsSync(path.join(root, 'Library')), false);
});

test('absolute UTF-16 locations survive astral characters and non-LF line breaks', () => {
    const source = 'const icon = "🚀";\rconst speed = 1;\u2028void speed;\u2029void speed;';
    const offsets = Array.from(source.matchAll(/speed/g), match => match.index);
    const request = { caret: offsets[0], overlays: [{ path: entry, text: source }], rename: 'velocity' };
    const result = run('rename', request);
    assert.equal(result.limited, undefined);
    const changes = result.diagnostics.sort((a, b) => a.offset - b.offset);
    assert.deepEqual(changes.map(item => [item.offset, item.line, item.column]), [
        [offsets[0], 2, 7], [offsets[1], 3, 6], [offsets[2], 4, 6],
    ]);
    assert.ok(changes.every(item => source.slice(item.offset, item.offset + item.old.length) === 'speed'));

    const definition = run('definition', { ...request, caret: offsets[2] });
    assert.equal(definition.diagnostics[0]?.offset, offsets[0]);
});

test('diagnostics use the active tsconfig and draft text, including changed imports', () => {
    const bad = 'import { speed } from "@lib/value";\r\nconst i = "🚀"; const n: string = speed;';
    const diagnostics = run('diagnostics', { overlays: [{ path: entry, text: bad }, drafts[1]] });
    assert.deepEqual(diagnostics.diagnostics.map(d => [d.path, d.code, d.line, d.column]), [[entry, 2322, 2, 23]]);
    assert.equal(diagnostics.versions[entry], hash(bad));
    const fixed = run('diagnostics', { overlays: drafts });
    assert.equal(fixed.limited, undefined);
    assert.equal(fixed.total, 0);
});

test('invalid identifiers, file renames and edits outside the asset mount fail closed', () => {
    for (const rename of ['class', 'a.b', 'speed']) {
        assert.ok(run('rename', { entry: target, overlays: drafts, caret: value.indexOf('speed'), rename }).limited);
    }
    assert.ok(run('rename', { overlays: drafts, caret: main.indexOf('@lib'), rename: 'renamed' }).limited);
    write('sdk/other.ts', 'import { speed } from "@lib/value"; export const sdkValue = speed;');
    const result = run('rename', { entry: target, overlays: drafts, caret: value.indexOf('speed'), rename: 'velocity' });
    assert.match(result.limited, /outside editable/);
    assert.deepEqual(result.diagnostics, []);
});

test('traversal, absolute paths, duplicate drafts and linked directories are rejected', () => {
    write('../external/file.ts', 'export const external = 1;');
    fs.symlinkSync(path.join(stage, 'external'), path.join(root, 'assets/linked'), process.platform === 'win32' ? 'junction' : 'dir');
    for (const relative of ['../external/file.ts', path.join(root, entry), 'assets/linked/file.ts', 'assets/../sdk/other.ts', 'node_modules/typescript/lib/typescript.js']) {
        assert.ok(run('definition', { entry: relative, caret: 0 }).limited);
    }
    assert.ok(run('references', { overlays: [drafts[0], drafts[0]], caret }).limited);
    assert.ok(run('references', { overlays: [{ path: '../external/file.ts', text: '' }], caret }).limited);
    assert.ok(run('references', { overlays: drafts, caret: 99999 }).limited);
});

test('nearest JS configuration resolves .mjs modules and reports JS errors', () => {
    write('assets/js/jsconfig.json', JSON.stringify({ compilerOptions: { checkJs: true, target: 'ES2022', lib: ['ES2022'] }, include: ['**/*'] }));
    write('assets/js/lib.mjs', 'export const velocity = 3;');
    const js = 'import { velocity } from "./lib.mjs";\n/** @type {string} */ const text = velocity;';
    write('assets/js/app.js', js);
    const req = { entry: 'assets/js/app.js', caret: js.lastIndexOf('velocity') };
    assert.equal(run('definition', req).diagnostics[0]?.path, 'assets/js/lib.mjs');
    assert.equal(run('diagnostics', req).diagnostics[0]?.code, 2322);
});

test('read-only declarations stay visible, and draft configuration controls resolution', () => {
    const src = 'import { create } from "@sdk"; export const instance = create();';
    const name = 'assets/feature/app.ts';
    const local = 'assets/feature/tsconfig.json';
    const declaration = 'sdk/create.d.ts';
    write(name, src);
    write(local, '{}');
    write(declaration, 'export declare function create(): string;');
    const text = JSON.stringify({ compilerOptions: { paths: { '@sdk': ['../../sdk/create.d.ts'] } } });
    const request = { entry: name, caret: src.lastIndexOf('create'), overlays: [{ path: local, text }] };
    const result = run('definition', request);
    assert.equal(result.diagnostics[0]?.path, declaration);
    assert.equal(result.versions[declaration], undefined);
    const malformed = { ...request, overlays: [{ path: local, text: '{ "compilerOptions": {' }] };
    const invalid = run('diagnostics', malformed);
    assert.ok(invalid.diagnostics.some(item => item.path === local && item.line === 1), JSON.stringify(invalid));
    assert.equal(invalid.versions[local], hash(malformed.overlays[0].text));
    assert.ok(run('rename', { ...malformed, rename: 'make' }).limited);
    assert.equal(fs.readFileSync(path.join(root, local), 'utf8'), '{}');
});

test('rename refuses an oversized result instead of publishing a partial edit list', () => {
    const name = 'assets/many/all.ts';
    write('assets/many/tsconfig.json', '{"compilerOptions":{"lib":["ES2022"]}}');
    write(name, 'const count = 1;\n' + 'void count;\n'.repeat(2000));
    const result = run('rename', { entry: name, caret: 7, rename: 'next' });
    assert.match(result.limited, /2,000 edits/);
    assert.deepEqual(result.diagnostics, []);
});

test('inferred project finds unopened consumers and detects changes in closed sources', () => {
    const isolated = 'other';
    fs.renameSync(path.join(root, 'tsconfig.json'), path.join(root, 'tsconfig.old'));
    write('other/model.ts', 'export const score = 1;\n');
    write('other/use.js', 'import { score } from "./model"; export const hud = score;');
    const req = { assets: isolated, entry: 'other/model.ts', caret: 13, rename: 'total' };
    const before = run('rename', req);
    assert.equal(before.total, 3);
    write('other/use.js', 'import { score } from "./model"; export const hud = score + 1;');
    const after = run('rename', req);
    assert.notEqual(after.versions['other/use.js'], before.versions['other/use.js']);
    assert.equal(after.versions[req.entry], before.versions[req.entry]);
});
