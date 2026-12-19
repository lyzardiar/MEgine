'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const http = require('node:http');
const { once } = require('node:events');
const { createPlayController } = require('../play.cjs');

const scene = 'assets/场景/Start.scene';
const uuid = 'cabff0c0-da64-4a19-ab84-56789abcdef0';
const settings = (id = uuid) => 'window._CCSettings = ' + JSON.stringify({ launch: { launchScene: id } }) + ';';

function fixture(overrides = {}, get) {
    const handlers = {
        'asset-db/query-ready': () => true,
        'asset-db/is-busy': () => false,
        'asset-db/query-asset-info': url => ({ uuid, type: 'cc.SceneAsset', url, imported: true }),
        'preview/query-preview-url': () => 'http://192.168.0.9:7567/',
        'server/query-port': () => 7567,
        ...overrides,
    };
    return createPlayController({
        Message: { request: async (pkg, method, ...args) => handlers[pkg + '/' + method](...args) },
    }, get);
}

test('pins the scene via the real settings route without changing local preferences', async t => {
    const requests = [];
    const server = http.createServer((req, res) => {
        requests.push(req.url);
        res.end(settings());
    });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    t.after(() => server.close());
    const {port} = server.address();
    const controller = fixture({
        'preview/query-preview-url': () => 'http://192.168.1.1:' + port + '/?scene=old',
        'server/query-port': () => port,
    });
    const result = await controller.play(scene);
    assert.deepEqual(requests, ['/settings.js?scene=' + uuid]);
    assert.deepEqual(result, { state: 'ready', scenePath: scene, sceneUuid: uuid, url: 'http://127.0.0.1:' + port + '/?scene=' + uuid });
    assert.deepEqual(controller.getStatus(), result);
    assert.deepEqual(controller.stop(), { state: 'idle' });
});

test('checks Creator launch selection before starting the player', async () => {
    const controller = fixture({}, () => settings('current_scene'));
    await assert.rejects(controller.play(scene), /did not select/);
    assert.deepEqual(controller.getStatus(), { state: 'idle' });
});

test('waits for imports and reports a deadline while busy', async () => {
    const controller = fixture({ 'asset-db/is-busy': () => true });
    await assert.rejects(controller.play(scene, {timeoutMs: 0}), /importing/);
    let checks = 0;
    const ready = fixture({ 'asset-db/is-busy': () => ++checks === 1 }, () => settings());
    assert.equal((await ready.play(scene)).sceneUuid, uuid);
    assert.equal(checks, 2);
});

test('invalid paths, asset types and mismatched servers never start the player', async () => {
    for (const bad of ['assets/../Other.scene', 'assets/Test.prefab', 'assets/Test.scene?cmd', 'other/assets/Test.scene']) {
        await assert.rejects(fixture().play(bad), /project-relative/);
    }
    for (const overrides of [
        { 'server/query-port': () => 9909 },
        { 'preview/query-preview-url': () => 'https://localhost:7567' },
        { 'asset-db/query-asset-info': () => ({ uuid, type: 'cc.Prefab', url: 'db://' + scene }) },
    ]) {
        await assert.rejects(fixture(overrides, () => assert.fail('Unexpected request')).play(scene), /server|imported scene/);
    }
});
