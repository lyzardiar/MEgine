'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { prepare, extension } = require('../launch-project.cjs');

const evidence = path.resolve(__dirname, '../../../tmp/docs-artifacts/E471/launcher');
const source = path.resolve(__dirname, '..');
const payload = ['main.js', 'package.json', 'server.cjs', 'document.cjs', 'play.cjs', 'script-changes.cjs', 'preview-record.cjs'];
const scene = 'assets/游戏/Start.scene';
const prefab = 'assets/游戏/Hero.prefab';

function write(file, value) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, value);
}

function fixture(t) {
    fs.mkdirSync(evidence, { recursive: true });
    const root = fs.mkdtempSync(path.join(evidence, 'fixture-'));
    t.after(() => {
        assert.equal(path.dirname(path.resolve(root)), evidence);
        fs.rmSync(root, { recursive: true, force: true });
    });
    const repo = path.join(root, 'repo');
    const project = path.join(root, 'Project & 中文');
    const engine = path.join(root, 'Creator installation');
    for (const name of payload) write(path.join(repo, 'tools/creator-link', name), fs.readFileSync(path.join(source, name)));
    write(path.join(repo, 'target/debug/me-editor.exe'), '');
    write(path.join(project, 'package.json'), '{"creator":{"version":"3.8.5"}}');
    write(path.join(project, scene), '[]');
    write(path.join(project, prefab), '[]');
    write(path.join(engine, 'CocosCreator.exe'), '');
    write(path.join(engine, 'resources/resources/3d/engine/package.json'), '{"name":"cocos-creator","version":"3.8.5"}');
    const target = path.join(project, 'extensions/mengine-link');
    const plan = (...args) => prepare([project, engine, scene, ...args], repo);
    return { project, engine, repo, target, plan, root };
}

test('check is read-only, validates the native inputs and builds individual editor arguments', t => {
    const f = fixture(t);
    const plan = f.plan(prefab, '--check');
    assert.equal(extension(plan), 'absent');
    assert.equal(fs.existsSync(path.dirname(f.target)), false);
    assert.deepEqual(plan.argsForEditor, ['--creator-link', '--external-project', f.project,
        '--creator-engine', f.engine, '--creator-start-scene', scene, '--external-scene', prefab]);
    assert.equal(f.plan().argsForEditor.at(-1), scene);
    assert.equal(plan.editor, path.join(f.repo, 'target/editor-quick/me-editor.exe'));
    assert.throws(() => f.plan('../other.scene'));
    assert.throws(() => f.plan('assets/../test.scene'));
    assert.throws(() => f.plan('assets/missing.scene'));
    assert.throws(() => f.plan('--unknown'));
    assert.throws(() => f.plan('--check', '--install-only'));
    assert.throws(() => prepare([f.project, f.engine, prefab], f.repo));
    write(path.join(f.engine, 'resources/resources/3d/engine/package.json'), '{"name":"wrong","version":"3.8.5"}');
    assert.throws(() => f.plan(), /cocos-creator 3.8.5/);
});

test('play is explicit, preserves the inspected prefab and cannot run in check or install mode', t => {
    const f = fixture(t);
    const plan = f.plan(prefab, '--play');
    assert.equal(plan.mode, 'launch');
    assert.deepEqual(plan.argsForEditor, ['--creator-play', ...f.plan(prefab).argsForEditor]);
    assert.equal(plan.argsForEditor.at(-1), prefab);
    assert.throws(() => f.plan('--play','--play'));
    assert.throws(() => f.plan('--play','--check'));
    assert.throws(() => f.plan('--install-only','--play'));
});

test('game storage is per-project, explicit, and independent of automatic play', t => {
    const f = fixture(t);
    assert.equal(f.plan().savedPlayerProject, '');
    assert.equal(f.plan('--play').savedPlayerProject, '');
    const saved = f.plan(prefab, '--keep-player-data');
    assert.equal(saved.savedPlayerProject, f.project);
    assert.deepEqual(saved.argsForEditor, f.plan(prefab).argsForEditor);
    for (const flags of [['--play','--keep-player-data'],['--keep-player-data','--play']]) {
        const auto = f.plan(prefab, ...flags);
        assert.equal(auto.savedPlayerProject, f.project);
        assert.deepEqual(auto.argsForEditor, f.plan(prefab, '--play').argsForEditor);
    }
    for (const incompatible of ['--install-only', '--check', '--keep-player-data']) {
        assert.throws(() => f.plan(incompatible, '--keep-player-data'));
        assert.throws(() => f.plan('--keep-player-data', incompatible));
    }
});

test('installs only the expected extension files and accepts an identical manual deployment', t => {
    const f = fixture(t);
    fs.unlinkSync(path.join(f.repo, 'target/debug/me-editor.exe'));
    assert.throws(() => f.plan(), /me-editor\.exe/);
    const install = f.plan('--install-only');
    assert.equal(extension(install), 'installed');
    assert.deepEqual(fs.readdirSync(f.target).sort(), [...payload].sort());
    for (const name of payload) {
        const dest = path.join(f.target, name);
        assert.deepEqual(fs.readFileSync(dest), fs.readFileSync(path.join(source, name)));
        fs.utimesSync(dest, 1, 1);
    }
    assert.equal(extension(install), 'current');
    for (const name of payload) assert.equal(fs.statSync(path.join(f.target, name)).mtimeMs, 1000);
});

test('refuses modifications, extra files, missing files and an empty pre-existing extension', t => {
    const f = fixture(t);
    const install = f.plan('--install-only');
    fs.mkdirSync(f.target, { recursive: true });
    assert.throws(() => extension(install), /Missing file/);
    for (const [name, bytes] of install.files) write(path.join(f.target, name), bytes);
    assert.equal(extension(install), 'current');
    const extra = path.join(f.target, 'user.js');
    write(extra, 'keep extra');
    assert.throws(() => extension(install), /Unrecognized extension file/);
    assert.equal(fs.readFileSync(extra, 'utf8'), 'keep extra');
    fs.unlinkSync(extra);
    write(path.join(f.target, 'main.js'), 'keep changes');
    assert.throws(() => extension(install), /differs/);
    assert.equal(fs.readFileSync(path.join(f.target, 'main.js'), 'utf8'), 'keep changes');
    fs.unlinkSync(path.join(f.target, 'main.js'));
    assert.throws(() => extension(install), /Missing file/);
    assert.equal(fs.existsSync(path.join(f.target, 'main.js')), false);
});

test('refuses junctions in asset, project and extension paths, preserving their targets', t => {
    const f = fixture(t);
    const external = path.join(f.root, 'other');
    write(path.join(external, 'test.scene'), 'untouched');
    const link = (dest, origin) => fs.symlinkSync(origin, dest, process.platform === 'win32' ? 'junction' : 'dir');
    link(path.join(f.project, 'assets/link'), external);
    assert.throws(() => f.plan('assets/link/test.scene'), /linked path/);
    const alias = path.join(f.root, 'project-alias');
    link(alias, f.project);
    assert.throws(() => prepare([alias, f.engine, scene, '--install-only'], f.repo), /linked path/);
    link(path.dirname(f.target), external);
    assert.throws(() => extension(f.plan('--install-only')), /linked path/);
    assert.deepEqual(fs.readdirSync(external), ['test.scene']);
    fs.unlinkSync(path.dirname(f.target));
    fs.mkdirSync(path.dirname(f.target));
    link(f.target, external);
    assert.throws(() => extension(f.plan('--install-only')), /linked path/);
    assert.equal(fs.readFileSync(path.join(external, 'test.scene'), 'utf8'), 'untouched');
});

test('Windows batch entry propagates arguments and exit codes for check and installation', { skip: process.platform !== 'win32' }, t => {
    const f = fixture(t);
    for (const file of ['start-creator.bat', 'tools/creator-link/launch-project.cjs']) {
        write(path.join(f.repo, file), fs.readFileSync(path.resolve(source, '../..', file)));
    }
    const run = mode => spawnSync(process.env.ComSpec,
        ['/d', '/v:off', '/c', 'start-creator.bat "..\\Project & 中文" "..\\Creator installation" "assets/游戏/Start.scene" ' + mode],
        { cwd: f.repo, encoding: 'utf8', windowsVerbatimArguments: true });
    const check = run('--check');
    assert.equal(check.status, 0, check.stderr);
    assert.match(check.stdout, /extension absent/);
    assert.equal(fs.existsSync(f.target), false);
    const install = run('--install-only');
    assert.equal(install.status, 0, install.stderr);
    assert.match(install.stdout, /extension installed/);
    assert.deepEqual(fs.readdirSync(f.target).sort(), [...payload].sort());
    assert.equal(run('--unknown').status, 1);
});
