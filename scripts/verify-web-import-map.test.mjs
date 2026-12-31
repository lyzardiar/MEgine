// node --experimental-vm-modules --test scripts/verify-web-import-map.test.mjs
import assert from 'node:assert/strict';
import { createHash, webcrypto } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';
import { gzipSync } from 'node:zlib';

const readSource = (path) => readFileSync(new URL('../crates/me-project/src/web_bundle/host/' + path, import.meta.url), 'utf8');
const host = readSource('host.js');
const single = readSource('single.js');
const report = readSource('report.js');
const main = 'assets/Scripts/deep/main.mjs';
const peer = 'assets/Scripts/辅助 脚本.mjs';
const lazy = 'assets/Scripts/lazy.mjs';
const js = 'pkg/me_web_player.js';
const wasm = 'pkg/me_web_player_bg.wasm';
const scene = 'assets/scenes/Main.mscene.bin';
const deferred = 'assets/scenes/Deferred.mscene.bin';
const base = 'https://example.test/game/';
const toUrl = (path) => new URL(path.split('/').map(encodeURIComponent).join('/'), base).href;
const encoder = new TextEncoder();
const tick = () => new Promise((resolve) => setImmediate(resolve));

function rig(embedded, rejected, wrongLength, { sceneOverride, optionalPaths = [], editManifest, orientation } = {}) {
    const params = new URLSearchParams();
    if (sceneOverride !== undefined) params.set('scene', sceneOverride);
    if (orientation !== undefined) params.set('orientation', orientation);
    const quote = (path, relative) => JSON.stringify(embedded ? '@mengine/' + path : relative);
    const sources = new Map([
        [main, [
            'import { peer } from ' + quote(peer, '../辅助 脚本.mjs') + ';',
            'export function main() { return 41; }',
            'export function cycle() { return peer(); }',
            'export function lazy() { return import(' + quote(lazy, '../lazy.mjs') + '); }',
            'events.push("main-execute");',
        ].join('\n')],
        [peer, 'import { main } from ' + quote(main, './deep/main.mjs') + '; export function peer() { return main() + 1; }'],
        [lazy, 'export const value = 42;'],
        [js, [
            'export async function init() { events.push("wasm-init"); } export default init;',
            'export function verify_raw_blake3() { return true; }',
            'export class WebBundleBuilder {',
            '   stage_file(path) { events.push("stage:" + path); if (path === rejected) throw Error("fixture verification failure"); }',
            '   free() { events.push("free"); }',
            '}',
            'export function verify_and_mount_deferred_file(path) { events.push("deferred:" + path); }',
            'export function stop_web_player() { events.push("stop"); }',
            'export async function boot_web_player(builder, modules, canvas, options) {',
            '   globalThis.modules = modules;',
            '   return { status:"Ready", boot_stage:"running", rendered_frames:1, session_id:options.session_id, build_id:"case" };',
            '}',
        ].join('\n')],
        [wasm, 'wasm'], [scene, 'scene'], [deferred, 'later'],
        ...optionalPaths.map((path) => [path, 'optional cache']),
    ]);
    const payloads = new Map([...sources].map(([path, text]) => [path, encoder.encode(text)]));
    const files = [...payloads].map(([path, raw]) => ({ path, bytes: raw.length, blake3: 'a'.repeat(64),
        required: path !== deferred && !optionalPaths.includes(path), vfs: !path.startsWith('pkg/') }));
    const scenes = [scene, deferred].map((path, index) => {
        const { bytes, blake3 } = files.find((file) => file.path === path);
        return { build_index: index, source_path: path.replace(/bin$/, 'ron'), bundle_path: path, bytes, blake3 };
    });
    const manifestData = { schema_version: 1, target: 'web-wasm', graphics_api: 'webgpu', build_id: 'case',
        startup_scene: scene, total_bytes: files.reduce((n, x) => n + x.bytes, 0),
        required_bytes: files.filter((file) => file.required).reduce((n, x) => n + x.bytes, 0), files, scenes };
    editManifest?.(manifestData);
    const manifest = JSON.stringify(manifestData);
    const events = [];
    const reads = new Map();
    const urls = new Map();
    const revoked = new Set();
    const esm = new Map();
    const lifecycle = new AbortController();
    const page = new EventTarget();
    const capture = [];
    let finish;
    const done = new Promise((resolve) => { finish = resolve; });
    let map, locked, lastUrl = 0;
    const paths = new Map([...sources].map(([path]) => [toUrl(path), path]));
    async function read(path) {
        assert(payloads.has(path), String(path));
        reads.set(path, (reads.get(path) ?? 0) + 1);
        events.push('read:' + path);
        return payloads.get(path);
    }
    class TestURL extends URL {
        static createObjectURL(blob) {
            const url = 'blob:https://example.test/' + ++lastUrl;
            urls.set(url, blob);
            return url;
        }
        static revokeObjectURL(url) {
            assert(urls.delete(url), 'duplicate or unknown revoke: ' + url);
            revoked.add(url);
        }
    }
    const context = vm.createContext({
        AbortController, Blob, URL: TestURL, URLSearchParams, Uint8Array, crypto: webcrypto, btoa, console,
        events, rejected, location: new URL('?' + params, base), addEventListener: page.addEventListener.bind(page),
        removeEventListener: page.removeEventListener.bind(page),
        fetch: async (url) => {
            if (String(url) === base + 'mengine-web-manifest.json') return new Response(manifest);
            const path = paths.get(String(url));
            return new Response(await read(path), { headers: { 'Content-Type': path === wasm ? 'application/wasm' : 'text/javascript' } });
        },
        document: {
            createElement: (tag) => ({ tag }),
            head: { append(node) {
                assert.equal(node.tag, 'script');
                assert.equal(node.type, 'importmap');
                assert(!locked, 'Chromium 113 rejects import maps after the first module request');
                assert.equal(map, undefined, 'only one import map is allowed');
                map = JSON.parse(node.textContent);
                events.push('map');
            } },
            getElementById: () => ({}),
        },
        __MENGINE_LAUNCH_REPORT__: { session_id: 'session' },
        __MENGINE_WEB_HOST__: {
            embedded: embedded ? { params: params.toString(), manifest, async read(path, signal, expectedBytes) {
                assert(signal instanceof AbortSignal);
                assert.equal(expectedBytes, payloads.get(path).length);
                if (path === wrongLength?.overrun) throw Object.assign(new RangeError(), { actualBytesAtLeast: 16384 });
                if (path === wrongLength) throw Object.assign(new RangeError(), { actualBytes: expectedBytes + 1 });
                return read(path);
            }, signal: lifecycle.signal } : undefined,
            publish(value) { capture.push(value); if (value.status) finish(value); },
            progress() {},
            deferred() {},
        },
    });
    context.window = context;
    function load(url) {
        if (!esm.has(url)) esm.set(url, (async () => {
            if (url.startsWith('blob:')) assert(urls.has(url), 'premature Blob revoke: ' + url);
            const text = urls.has(url) ? await urls.get(url).text() : sources.get(paths.get(url));
            assert.equal(typeof text, 'string', url);
            if (!embedded && !url.startsWith('blob:')) {
                assert.equal(map.integrity[url], 'sha384-' + createHash('sha384').update(text).digest('base64'));
            }
            return new vm.SourceTextModule(text, { context, identifier: url, importModuleDynamically: importModule });
        })());
        return esm.get(url);
    }
    function link(specifier, referrer) {
        if (specifier.startsWith('@mengine/')) {
            assert(map?.imports[specifier], 'unregistered import: ' + specifier);
            return load(map.imports[specifier]);
        }
        return load(specifier.startsWith('.') ? new URL(specifier, referrer.identifier).href : specifier);
    }
    async function importModule(specifier, referrer) {
        locked = true;
        const module = await link(specifier, referrer);
        if (module.status === 'unlinked') await module.link(link);
        if (module.status === 'linked') await module.evaluate();
        return module;
    }
    new vm.Script(host, { importModuleDynamically: importModule }).runInContext(context);
    return { context, capture, events, reads, urls, revoked, lifecycle, page, done, get map() { return map; } };
}

function orientationRig(embedded, orientation, rejectLock = false) {
    const run = rig(embedded, undefined, undefined, { orientation });
    const canvas = new EventTarget();
    const calls = [];
    const doc = Object.assign(new EventTarget(), run.context.document, {
        getElementById: () => canvas, fullscreenEnabled: true,
        documentElement: { async requestFullscreen() { calls.push('fullscreen'); doc.fullscreenElement = this; } },
        async exitFullscreen() { calls.push('exit'); doc.fullscreenElement = null; doc.dispatchEvent(new Event('fullscreenchange')); },
    });
    run.context.document = doc;
    run.context.screen = { orientation: {
        async lock(mode) { calls.push(mode); if (rejectLock) throw Error('unsupported'); },
        unlock() { calls.push('unlock'); },
    } };
    return { ...run, calls, canvas };
}

for (const embedded of [true, false]) {
    test((embedded ? 'Single JS' : 'Directory') + ' locks orientation on the first canvas click and releases it on disposal', async () => {
        const run = orientationRig(embedded, 'landscape');
        assert.equal((await run.done).status, 'Ready');
        assert.deepEqual(run.calls, []);
        run.canvas.dispatchEvent(new Event('click'));
        run.canvas.dispatchEvent(new Event('click'));
        await tick();
        assert.deepEqual(run.calls, ['fullscreen', 'landscape']);
        if (embedded) run.lifecycle.abort();
        else run.page.dispatchEvent(new Event('pagehide'));
        assert.deepEqual(run.calls, ['fullscreen', 'landscape', 'unlock']);
    });
    test((embedded ? 'Single JS' : 'Directory') + ' tolerates refused orientation and leaves default mounts untouched', async () => {
        for (const mode of ['auto', 'bad', 'portrait']) {
            const run = orientationRig(embedded, mode, true);
            assert.equal((await run.done).status, 'Ready');
            run.canvas.dispatchEvent(new Event('click'));
            await tick();
            assert.deepEqual(run.calls, mode === 'portrait' ? ['fullscreen', 'portrait', 'exit'] : []);
        }
    });
    test((embedded ? 'Single JS' : 'Directory') + ' registers the graph before any module request', { timeout: 2000 }, async () => {
        const run = rig(embedded);
        assert.equal((await run.done).status, 'Ready', JSON.stringify(run.capture));
        await tick();
        assert(run.events.indexOf('map') < run.events.indexOf('wasm-init'));
        for (const path of [main, peer, lazy, scene]) {
            assert(run.events.indexOf('stage:' + path) < run.events.indexOf('main-execute'));
            assert.equal(run.reads.get(path), 1);
        }
        assert(run.events.indexOf('read:' + deferred) > run.events.indexOf('main-execute'));
        assert.equal(run.context.modules[main].cycle(), 42);
        assert.equal((await run.context.modules[main].lazy()).value, 42);
        assert.equal(run.revoked.size, 1, 'binding Blob released after init');
        assert.equal(run.urls.size, embedded ? 3 : 0);
        if (embedded) {
            const persisted = new Event('pagehide');
            Object.defineProperty(persisted, 'persisted', { value: true });
            run.page.dispatchEvent(persisted);
            assert(!run.events.includes('stop'));
            assert.equal(run.urls.size, 3);
            run.lifecycle.abort();
            assert.equal(run.urls.size, 0);
            assert.equal(run.revoked.size, 4);
        } else {
            assert.deepEqual(Object.keys(run.map.integrity).sort(), [main, peer, lazy].map(toUrl).sort());
            run.page.dispatchEvent(new Event('pagehide'));
        }
        run.page.dispatchEvent(new Event('pagehide'));
        assert.equal(run.events.filter((event) => event === 'stop').length, 1);
    });
}

const meshCache = 'Library/Cache/web_mesh/assets/Tree.mcook';
const projectEnvironment = 'Library/Cache/web_project.environment.json';
const optionalPaths = [meshCache, projectEnvironment, deferred + '.meta', deferred + '.environment.json', deferred + '.environment.rgba16f'];
const appendScenePreload = ({ scenes }) => { scenes[1].preload = [meshCache, projectEnvironment]; };

for (const embedded of [true, false]) {
    test((embedded ? 'Single JS' : 'Directory') + ' reads scene-local caches only for the selected scene', { timeout: 2000 }, async () => {
        const sceneOverride = embedded ? deferred : deferred.replace(/bin$/, 'ron');
        for (const selected of [true, false]) {
            const run = rig(embedded, undefined, undefined, {
                sceneOverride: selected ? sceneOverride : undefined, optionalPaths, editManifest: appendScenePreload,
            });
            assert.equal((await run.done).status, 'Ready', JSON.stringify(run.capture));
            await tick();
            for (const path of [deferred, ...optionalPaths]) {
                const executed = run.events.indexOf('main-execute');
                const stage = run.events.indexOf('stage:' + path);
                const later = run.events.indexOf('deferred:' + path);
                if (!selected && (path === meshCache || path === projectEnvironment)) {
                    assert.equal(stage, -1, path);
                    assert.equal(later, -1, path);
                    assert(!run.reads.has(path), path);
                    continue;
                }
                if (selected) {
                    assert(stage >= 0 && stage < executed, path);
                    assert.equal(later, -1, path);
                } else {
                    assert.equal(stage, -1, path);
                    assert(later > executed, path);
                }
                assert.equal(run.reads.get(path), 1);
            }
            run.page.dispatchEvent(new Event('pagehide'));
        }
    });
}

test('malformed scene preload fails before any asset read', { timeout: 2000 }, async () => {
    const emptyMeshKey = 'Library/Cache/web_mesh/.albedo';
    const invalid = [
        ({ scenes }) => { scenes[1].preload = null; },
        ({ scenes }) => { scenes[1].preload = meshCache; },
        ({ scenes }) => { scenes[1].preload = [false]; },
        ({ scenes }) => { scenes[1].preload = [meshCache, meshCache]; },
        ({ scenes }) => { scenes[1].preload = ['Library/Cache/web_mesh/missing.mcook']; },
        ({ scenes }) => { scenes[1].preload = [deferred + '.meta']; },
        ({ scenes }) => { scenes[1].preload = [emptyMeshKey]; },
        ({ scenes }) => { scenes[0].preload = [meshCache]; },
        (manifest) => {
            const cache = manifest.files.find((file) => file.path === meshCache);
            cache.required = true;
            manifest.required_bytes += cache.bytes;
        },
    ];
    for (const change of invalid) {
        const run = rig(true, undefined, undefined, {
            optionalPaths: [...optionalPaths, emptyMeshKey], editManifest(manifest) {
                appendScenePreload(manifest);
                change(manifest);
            },
        });
        const result = await run.done;
        assert.equal(result.status, 'Failed');
        assert.equal(result.error_code, 'ManifestFetchFailed');
        assert.equal(result.boot_stage, 'manifest_fetch');
        assert.equal(run.reads.size, 0);
    }
});

test('selected scene cache goes through foreground integrity checks', { timeout: 2000 }, async () => {
    const run = rig(true, meshCache, undefined, {
        sceneOverride: deferred, optionalPaths, editManifest: appendScenePreload,
    });
    const result = await run.done;
    assert.equal(result.status, 'Failed');
    assert.equal(result.error_code, 'AssetIntegrityMismatch');
    assert.equal(result.failed_asset, meshCache);
    assert(!run.events.includes('main-execute'));
    assert(!run.events.includes('deferred:' + meshCache));
});

test('verification failure frees the staged mount and every module Blob', { timeout: 2000 }, async () => {
    const run = rig(true, peer);
    const result = await run.done;
    assert.equal(result.status, 'Failed', JSON.stringify(run.capture));
    assert.equal(result.error_code, 'AssetIntegrityMismatch');
    assert.equal(result.failed_asset, peer);
    assert.equal(run.events.includes('main-execute'), false);
    assert.equal(run.events.includes('free'), true);
    assert.equal(run.urls.size, 0);
    assert.equal(run.revoked.size, 4);
});

test('embedded decoded length mismatch reports integrity details', { timeout: 2000 }, async () => {
    const run = rig(true, undefined, wasm);
    const result = await run.done;
    assert.equal(result.status, 'Failed');
    assert.equal(result.error_code, 'AssetIntegrityMismatch');
    assert.equal(result.failed_asset, wasm);
    assert.equal(result.error_detail.expected_bytes, 4);
    assert.equal(result.error_detail.actual_bytes, 5);
    assert.equal(result.error_detail.actual_hash, 'length:5');
    const overrun = await rig(true, undefined, { overrun: wasm }).done;
    assert.equal(overrun.error_code, 'AssetIntegrityMismatch');
    assert.equal(overrun.error_detail.expected_bytes, 4);
    assert.equal(overrun.error_detail.actual_bytes_at_least, 16384);
    assert(!('actual_bytes' in overrun.error_detail || 'actual_hash' in overrun.error_detail));
    assert.equal(run.urls.size, 0);
});

test('embedded pool retains 8-file and 64 MiB caps and permits one oversized read', { timeout: 2000 }, async () => {
    const run = rig(true);
    await run.done;
    let active = 0, allocated = 0, peak = 0;
    const mib = 1024 * 1024;
    run.context.testSignal = new AbortController().signal;
    run.context.work = [40, 24, 65, ...Array(10).fill(1 / mib)].map((size) => ({ bytes: size * mib }));
    run.context.visit = async ({ bytes }) => {
        active++;
        allocated += bytes;
        peak = Math.max(peak, active);
        assert(active <= 8);
        assert(allocated <= 64 * mib || active === 1);
        await tick();
        active--;
        allocated -= bytes;
    };
    await vm.runInContext('pool(work, 8, visit, testSignal)', run.context);
    assert.equal(peak, 8);
    assert.equal(allocated, 0);
    run.lifecycle.abort();
});

test('directory report injects a classic host script', () => {
    const events = new EventTarget();
    const element = { style: {}, addEventListener() {}, setAttribute() {} };
    const body = [];
    const ctx = vm.createContext({
        document: { getElementById: () => element, createElement: () => ({ addEventListener() {} }), body: { append: (script) => body.push(script) } },
        location: new URL(base), navigator: { gpu: {} }, isSecureContext: true, crypto: webcrypto, URLSearchParams, CustomEvent,
        addEventListener: events.addEventListener.bind(events), dispatchEvent: events.dispatchEvent.bind(events),
    });
    ctx.window = ctx;
    new vm.Script(report).runInContext(ctx);
    assert.equal(body.length, 1);
    assert.equal(body[0].src, './mengine-web-host.js');
    assert.notEqual(body[0].type, 'module');
});

test('single JS mounts a classic host and aborts its payload before removing the frame', async () => {
    const release = [];
    const child = Object.assign(new EventTarget(), { __MENGINE_LAUNCH_REPORT__: { status: 'Booting' } });
    const inside = [];
    const order = [];
    const frame = Object.assign(new EventTarget(), { style: {}, contentWindow: child,
        contentDocument: { URL: 'about:srcdoc', createElement: () => ({}), body: { append: (script) => inside.push(script) } },
        remove: () => order.push('remove'),
    });
    const container = { nodeType: 1, ownerDocument: { createElement: () => frame }, append: () => frame.dispatchEvent(new Event('load')) };
    const raw = encoder.encode('compressed fixture');
    class TestURL extends URL {
        static createObjectURL() { return 'blob:https://example.test/bootstrap'; }
        static revokeObjectURL(url) { release.push(url); }
    }
    const ctx = vm.createContext({
        AbortController, DOMException, URL: TestURL, URLSearchParams, Blob, location: new URL(base), Uint8Array, atob,
        ReadableStream, DecompressionStream, Response, container, html: '<canvas/>', runtime: 'fixture', manifest: '{}',
        files: new Map([
            ['file', [true, gzipSync(raw).toString('base64')]], ['copy', ['ref', 'file']],
            ['chain', ['ref', 'copy']], ['missing', ['ref', 'absent']], ['loop', ['ref', 'loop']],
            ['scene.mscene.bin', ['ref', 'file']], ['sky.environment.rgba16f', ['ref', 'file']],
        ]),
    });
    const mod = new vm.SourceTextModule(single, { context: ctx, initializeImportMeta(meta) { meta.url = base + 'game.js'; } });
    await mod.link(() => { throw new Error('unexpected dependency'); });
    await mod.evaluate();
    const mounted = mod.namespace.mount(container);
    assert.equal(child.__MENGINE_SAVE_STORAGE_BASE__, base + 'game.js');
    const ready = assert.rejects(mounted.ready, { name: 'AbortError' });
    assert.equal(inside.length, 1);
    assert.notEqual(inside[0].type, 'module');
    const { signal, read } = child.__MENGINE_SINGLE__;
    signal.addEventListener('abort', () => order.push('abort'));
    const [original, copy] = await Promise.all(['file', 'copy'].map(path => read(path, signal, raw.length)));
    assert.deepEqual(original, raw);
    assert.deepEqual(copy, raw);
    assert.notEqual(original.buffer, copy.buffer);
    for (const path of ['chain', 'missing', 'loop', 'scene.mscene.bin', 'sky.environment.rgba16f']) {
        await assert.rejects(read(path, signal, raw.length), /Invalid embedded file reference/);
    }
    await assert.rejects(read('file', signal, raw.length - 1), { actualBytesAtLeast: raw.length });
    await assert.rejects(read('file', signal, raw.length + 1), { actualBytes: raw.length });
    mounted.destroy();
    await ready;
    await assert.rejects(read('file', signal, raw.length), { name: 'AbortError' });
    assert.deepEqual(order, ['abort', 'remove']);
    assert.deepEqual(release, ['blob:https://example.test/bootstrap']);
});
