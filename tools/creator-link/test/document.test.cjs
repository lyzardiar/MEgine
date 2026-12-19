'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const { createDocumentController } = require('../document.cjs');

const prefab = 'assets/UI/标题.prefab';
const scene = 'assets/Main.scene';
const locator = { indices: [1], name: 'Title', fileId: 'local-id' };
const assets = [
    { uuid: 'A', url: 'db://' + prefab, type: 'cc.Prefab' },
    { uuid: 'B', url: 'db://' + scene, type: 'cc.SceneAsset' },
];
const dump = (value, type = typeof value) => ({ type, value });

function fixture() {
    const tree = { type: 'cc.Scene', uuid: 'scene', children: [
        { uuid: 'root', children: [{ uuid: 'other', name: 'Title' }, { uuid: 'title', name: 'Title' }] },
    ] };
    const node = {
        uuid: dump('title'), name: dump('Title'), active: dump(true), locked: dump(false),
        position: dump({ x: 0, y: 12, z: -1 }, 'cc.Vec3'), scale: dump({ x: 1, y: 1, z: 1 }, 'cc.Vec3'),
        __prefab__: { fileId: 'local-id' },
        __comps__: [
            dump({ uuid: dump('ui'), contentSize: dump({ width: 120, height: 16 }, 'cc.Size') }, 'cc.UITransform'),
            dump({ uuid: dump('label'), string: dump('旧'), fontSize: dump(12) }, 'cc.Label'),
        ],
    };
    const state = { uuid: 'A', ready: true, mode: 'prefab', dirty: false, selection: ['title'] };
    const calls = [];
    const overrides = {};
    const broadcasts = new EventEmitter();
    const editor = {
        Selection: {
            update: (...args) => calls.push(['selection', ...args]),
            getSelected(type) {
                assert.equal(type, 'node');
                return state.selection;
            },
        },
        Message: { async request(channel, message, ...args) {
            calls.push([message, ...args]);
            if (overrides[message]) return overrides[message](...args);
            const [arg] = args;
            if (channel === 'asset-db') {
                if (message === 'query-asset-info') return assets.find(a => a.url === arg || a.uuid === arg);
                assert.equal(message, 'open-asset');
                Object.assign(state, { uuid: arg, mode: arg === 'A' ? 'prefab' : 'general' });
                return;
            }
            assert.equal(channel, 'scene');
            switch (message) {
                case 'query-current-scene': return state.uuid;
                case 'query-is-ready': return state.ready;
                case 'query-scene-mode': return state.mode;
                case 'query-dirty': return state.dirty;
                case 'query-node-tree': return structuredClone(tree);
                case 'query-node':
                    assert.equal(arg, 'title');
                    return structuredClone(node);
                case 'begin-recording': return 'tx';
                case 'end-recording':
                case 'cancel-recording':
                case 'undo':
                case 'redo': return true;
                case 'save-scene':
                    state.dirty = false;
                    return true;
                case 'set-property': {
                    const [, index, key] = arg.path.split('.');
                    const prop = key ? node.__comps__[index].value[key] : node[arg.path];
                    prop.value = arg.dump.value;
                    state.dirty = true;
                    return true;
                }
                default: throw new Error(message);
            }
        } },
    };
    editor.Message.addBroadcastListener = broadcasts.on.bind(broadcasts);
    editor.Message.removeBroadcastListener = broadcasts.off.bind(broadcasts);
    const effects = () => calls.filter(([message]) => !message.startsWith('query-'));
    return { state, calls, effects, overrides, node, tree, broadcasts, api: createDocumentController(editor) };
}

test('undo across the saved version blocks switching even if Creator reports clean', async () => {
    const { api, node, state, overrides } = fixture();
    const savedText = '改';
    const before = await api.inspect(prefab, locator);
    await api.apply(prefab, locator, {text:savedText}, before.precondition);
    assert.equal((await api.save(prefab)).dirty, false);
    overrides.undo = () => { node.__comps__[1].value.string.value = '旧'; state.dirty = false; };
    assert.equal((await api.undo(prefab)).dirty, true);
    assert.equal((await api.status()).dirty, true);
    assert.equal((await api.sync()).dirty, true);
    await assert.rejects(api.open(scene), /Save/);
    overrides.redo = () => { node.__comps__[1].value.string.value = savedText; };
    assert.equal((await api.redo(prefab)).dirty, false);
    assert.equal((await api.undo(prefab)).dirty, true);
    assert.equal((await api.save(prefab)).dirty, false);
    assert.equal((await api.open(scene)).path, scene);
});

test('selection and sync carry the prefab identity and reject stale or ambiguous paths', async () => {
    const {api, state, node} = fixture();
    const current = await api.inspect(prefab, locator);
    assert.equal(current.fileId, 'local-id');
    assert.equal((await api.sync()).fileId, current.fileId);
    state.dirty = true;
    await assert.rejects(api.inspect(prefab, {indices:[1], name:'Title'}), /Save and Sync/);
    assert.equal((await api.inspect(prefab, locator)).node.uuid, 'title');
    node.__prefab__.fileId = 'sibling';
    await assert.rejects(api.inspect(prefab, locator), /fileId/);
    await assert.rejects(api.apply(prefab, {uuid:'title'}, {text:'must not write'}, current.precondition), /precondition/);
    assert.equal(node.__comps__[1].value.string.value, '旧');
});

test('a repeated prefab fileId cannot redirect inspection after an unsaved native reorder', async () => {
    const {api, state, node, tree, overrides, effects} = fixture();
    overrides['query-node'] = uuid => ({...structuredClone(node), uuid: dump(uuid)});
    const first = await api.inspect(prefab, locator);
    assert.equal(first.node.uuid, 'title');
    tree.children[0].children.reverse();
    state.dirty = true;
    await assert.rejects(api.inspect(prefab, locator), /Save and Sync/);
    assert.deepEqual(effects(), [['selection', 'node', ['title']]]);
    assert.equal((await api.inspect(prefab, {uuid:'title'})).node.uuid, 'title');
    state.dirty = false;
    state.selection = ['other'];
    const native = await api.sync();
    assert.equal(native.node.uuid, 'other');
    assert.deepEqual(native.indices, [1]);
    state.dirty = true;
    assert.equal((await api.inspect(prefab, locator)).node.uuid, 'other');
});

test('dirty fileId inspection requires a clean hierarchy from the same prefab revision', async () => {
    const {api, state, broadcasts} = fixture();
    state.dirty = true;
    await assert.rejects(api.inspect(prefab, locator), /Save and Sync/);
    state.dirty = false;
    await api.sync();
    state.dirty = true;
    assert.equal((await api.inspect(prefab, locator)).node.uuid, 'title');
    broadcasts.emit('asset-db:asset-change', 'A', assets[0]);
    await assert.rejects(api.inspect(prefab, locator), /Save and Sync/);
    assert.equal((await api.inspect(prefab, {uuid:'title'})).node.uuid, 'title');
});

test('native prefab undo invalidates the saved node while unchanged status polls reuse the result', async () => {
    const { api, calls, node, broadcasts } = fixture();
    const before = await api.inspect(prefab, locator);
    await api.apply(prefab, locator, {text: '已保存'}, before.precondition);
    await api.save(prefab);
    node.__comps__[1].value.string.value = '旧';
    broadcasts.emit('scene:change-node', 'title');
    assert.equal((await api.status()).dirty, true);
    assert.equal((await api.sync()).dirty, true);
    await assert.rejects(api.open(scene), /Save/);

    // The fixture has a second sibling named Title. Its change cannot clear this guard.
    broadcasts.emit('scene:change-node', 'other');
    assert.equal((await api.status()).dirty, true);
    node.__comps__[1].value.string.value = '已保存';
    broadcasts.emit('scene:change-node', 'title');
    assert.equal((await api.status()).dirty, false);
    const reads = calls.filter(([name]) => name === 'query-node').length;
    await api.status();
    await api.status();
    assert.equal(calls.filter(([name]) => name === 'query-node').length, reads);
});

test('an explicit save establishes the new prefab baseline after native undo', async () => {
    const { api, node, broadcasts } = fixture();
    const before = await api.inspect(prefab, locator);
    await api.apply(prefab, locator, {text: '已保存'}, before.precondition);
    await api.save(prefab);
    node.__comps__[1].value.string.value = '旧';
    broadcasts.emit('scene:change-node', 'title');
    assert.equal((await api.status()).dirty, true);
    broadcasts.emit('asset-db:asset-change', 'A', assets[0]);
    // Native Save followed by Redo can restore the old live baseline,
    // but the asset on disk may now contain the undone version.
    node.__comps__[1].value.string.value = '已保存';
    broadcasts.emit('scene:change-node', 'title');
    assert.equal((await api.status()).dirty, true);
    node.__comps__[1].value.string.value = '旧';
    broadcasts.emit('scene:change-node', 'title');
    await api.save(prefab);
    assert.equal((await api.status()).dirty, false);
    node.__comps__[1].value.string.value = '已保存';
    broadcasts.emit('scene:change-node', 'title');
    assert.equal((await api.status()).dirty, true);
    api.close();
    assert.deepEqual(broadcasts.eventNames(), []);
});

test('undoing an unsaved change can return to a known clean baseline', async () => {
    const { api, node, state, overrides } = fixture();
    const before = await api.inspect(prefab, locator);
    await api.apply(prefab, locator, {active:false}, before.precondition);
    overrides.undo = () => { node.active.value = true; state.dirty = false; };
    assert.equal((await api.undo(prefab)).dirty, false);
    assert.equal((await api.sync()).node.active,true);
});

test('unconfirmed history is protected until a successful native save', async () => {
    const { api, overrides } = fixture();
    overrides.undo = () => { throw Error('connection interrupted'); };
    await assert.rejects(api.undo(prefab), /interrupted/);
    assert.equal((await api.status()).dirty,true);
    overrides['save-scene'] = () => false;
    await assert.rejects(api.save(prefab), /rejected/);
    assert.equal((await api.status()).dirty,true);
    delete overrides['save-scene'];
    assert.equal((await api.save(prefab)).dirty,false);
});

test('CustomCreator hides a canvas wrapper and returns void for a completed recording', async () => {
    const { api, overrides, tree } = fixture();
    overrides['query-node-tree'] = () => ({name:'should_hide_in_hierarchy', children:tree.children});
    overrides['end-recording'] = () => undefined;
    const before = await api.inspect(prefab, locator);
    const after = await api.apply(prefab, locator, {text:'编辑器'}, before.precondition);
    assert.equal(after.node.text, '编辑器');
    assert.equal(after.dirty, true);
});

test('sync maps the selected sibling through the hidden prefab canvas without changing selection', async () => {
    const { api, tree, effects, state, overrides } = fixture();
    tree.children = [{ name: dump('should_hide_in_hierarchy'), uuid: 'canvas', children: tree.children }];
    const synced = await api.sync();
    assert.deepEqual(synced.indices, [1]);
    assert.equal(synced.node.uuid, 'title');
    assert.equal(synced.node.text, '旧');
    assert.equal(synced.path, prefab);
    assert.equal(synced.ready, true);
    assert.deepEqual(effects(), []);

    const inspected = await api.inspect(prefab, { indices: synced.indices });
    assert.equal(synced.precondition, inspected.precondition);
    assert.deepEqual(synced.node, inspected.node);
    state.selection = ['canvas'];
    assert.deepEqual(await api.sync(), await api.status());
    state.selection = ['root'];
    overrides['query-node'] = uuid => ({ uuid: dump(uuid), name: dump('Root') });
    assert.deepEqual((await api.sync()).indices, []);
    assert.deepEqual(effects(), [['selection', 'node', ['title']]]);
});

test('sync keeps scene indices relative to the scene and waits for queued document changes', async () => {
    const { api, effects } = fixture();
    const [, synced] = await Promise.all([api.open(scene), api.sync()]);
    assert.deepEqual(synced.indices, [0, 1]);
    assert.equal(synced.path, scene);
    assert.equal(synced.uuid, 'B');
    assert.deepEqual(effects(), [['open-asset', 'B']]);
});

test('sync does not read a hierarchy for dirty, unloaded, unmapped or non-single selections', async () => {
    const { api, state, calls, effects } = fixture();
    for (const changes of [{ selection: [] }, { selection: ['title', 'other'] },
        { selection: ['title'], dirty: true }, { dirty: false, ready: false }, { ready: true, uuid: 'unknown' }]) {
        Object.assign(state, changes);
        assert.deepEqual(await api.sync(), await api.status());
    }
    assert.equal(calls.some(([name]) => ['query-node-tree', 'query-node'].includes(name)), false);
    assert.deepEqual(effects(), []);
});

test('sync drops stale selections and refuses to pair an inspector with another document', async () => {
    const { api, overrides, state, node, effects, tree } = fixture();
    state.selection = ['removed'];
    assert.deepEqual(await api.sync(), await api.status());
    state.selection = ['title'];
    overrides['query-node'] = () => null;
    assert.deepEqual(await api.sync(), await api.status());
    overrides['query-node'] = () => { state.selection = ['other']; return node; };
    assert.deepEqual(await api.sync(), await api.status());
    state.selection = ['title'];
    overrides['query-node'] = () => { state.dirty = true; return node; };
    assert.deepEqual(await api.sync(), await api.status());
    state.dirty = false;
    overrides['query-node'] = () => { state.uuid = 'B'; return node; };
    await assert.rejects(api.sync(), /changed/);
    state.uuid = 'A';
    tree.children[0].children.push({ uuid: 'title' });
    await assert.rejects(api.sync(), /Ambiguous/);
    assert.deepEqual(effects(), []);
});

test('invalid paths are rejected before querying AssetDB', async () => {
    const { api, calls } = fixture();
    for (const bad of ['../assets/A.scene', 'assets//A.scene', 'assets/../A.scene', 'assets/a%2fb.scene',
        'db://assets/Main.scene', 'assets/x.scene?u', 'assets/a\\b.prefab', 'assets/A.ts']) {
        await assert.rejects(api.open(bad), /assets/);
    }
    assert.deepEqual(calls, []);
});

test('status resolves the current asset, open respects dirty scenes and is idempotent', async () => {
    const { api, state, effects } = fixture();
    state.dirty = true;
    assert.deepEqual(await api.status(), { ready: true, path: prefab, uuid: 'A', dirty: true });
    assert.equal((await api.open(prefab)).dirty, true);
    await assert.rejects(api.open(scene), /Save or discard/);
    assert.deepEqual(effects(), []);
    state.dirty = false;
    assert.equal((await api.open(scene)).uuid, 'B');
    assert.equal((await api.open(prefab)).uuid, 'A');
    assert.deepEqual(effects(), [['open-asset', 'B'], ['open-asset', 'A']]);
});

test('save and history actions are confined to the active document in its edit mode', async () => {
    const { api, state, effects, overrides } = fixture();
    for (const action of [api.save, api.undo, api.redo]) await assert.rejects(action(scene), /not open/);
    state.mode = 'preview';
    await assert.rejects(api.save(prefab), /mode/);
    state.mode = 'prefab';
    state.dirty = true;
    await api.undo(prefab);
    await api.redo(prefab);
    assert.equal((await api.save(prefab)).dirty, false);
    assert.deepEqual(effects(), [['undo'], ['redo'], ['save-scene']]);
    overrides['save-scene'] = () => true;
    state.dirty = true;
    await assert.rejects(api.save(prefab), /unsaved/);
});

test('CustomCreator scene saves acknowledge only the current scene UUID or true and a clean state', async () => {
    const { api, state, overrides } = fixture();
    await api.open(scene);
    overrides['save-scene'] = () => 'B';
    state.dirty = true;
    await assert.rejects(api.save(scene), /unsaved/);
    state.dirty = false;
    assert.deepEqual(await api.save(scene), {path: scene, uuid: 'B', dirty: false});
    for (const wrong of ['A', '', 'true', false, null, undefined, {uuid:'B'}]) {
        overrides['save-scene'] = () => wrong;
        await assert.rejects(api.save(scene), /rejected/);
    }
    overrides['save-scene'] = () => true;
    assert.equal((await api.save(scene)).dirty, false);
    await api.open(prefab);
    overrides['save-scene'] = () => 'A';
    await assert.rejects(api.save(prefab), /rejected/);
});

test('inspect selects the indexed sibling, verifies identity and refuses ambiguous prefab roots', async () => {
    const { api, tree, effects } = fixture();
    const before = await api.inspect(prefab, locator);
    assert.equal(before.node.uuid, 'title');
    assert.equal(before.node.text, '旧');
    assert.deepEqual(effects(), [['selection', 'node', ['title']]]);
    for (const mismatch of [{ name: 'Other' }, { _id: 'other' }, { uuid: 'other' }, { fileId: 'wrong' }]) {
        await assert.rejects(api.inspect(prefab, { ...locator, ...mismatch }));
    }
    tree.children.push({ uuid: 'extra' });
    await assert.rejects(api.inspect(prefab, locator), /Ambiguous/);
    assert.equal(effects().length, 1);
});

test('a single manual undo record holds all edits, preserves other axes and never autosaves', async () => {
    const { api, effects } = fixture();
    const { precondition } = await api.inspect(prefab, locator);
    const edits = {
        name: 'New', active: false, position: { x: 20 }, size: { height: 32 }, scale: { y: -1 },
        text: '第一行\n第二行', fontSize: 18,
    };
    const after = await api.apply(prefab, locator, edits, precondition);
    assert.notEqual(after.precondition, precondition);
    assert.equal(after.dirty, true);
    assert.deepEqual(after.node, {
        uuid: 'title', ...edits, position: { x: 20, y: 12, z: -1 }, scale: { x: 1, y: -1, z: 1 },
        size: { width: 120, height: 32 },
    });
    const [, begin, ...writes] = effects();
    assert.deepEqual(begin, ['begin-recording', 'title', { auto: false, tag: 'MEngine' }]);
    assert.deepEqual(writes.pop(), ['end-recording', 'tx']);
    assert.ok(writes.every(([op, arg]) => op === 'set-property' && arg.uuid === 'title' && arg.record === false));
    assert.deepEqual(writes.map(([, arg]) => arg.path), ['name', 'active', 'position', '__comps__.0.contentSize',
        'scale', '__comps__.1.string', '__comps__.1.fontSize']);
    await api.apply(prefab, { uuid: 'title' }, { name: 'New' }, after.precondition);
    assert.equal(effects().length, 10);
});

test('validate all edits and compare live values before recording', async () => {
    const { api, node, effects } = fixture();
    const { precondition } = await api.inspect(prefab, locator);
    node.scale.lock = { x: { message: 'Locked' } };
    node.__comps__[1].value.string.readonly = true;
    for (const invalid of [{ active: 1 }, { size: { width: -3 } }, { scale: { x: 1 } }, { text: 'X' },
        { position: { y: Infinity } }, { fontSize: 0 }, { arbitrary: 2 }, { ['__proto__']: {} }]) {
        await assert.rejects(api.apply(prefab, locator, { name: 'New', ...invalid }, precondition));
    }
    await assert.rejects(api.apply(prefab, locator, { active: false }), /precondition/);
    node.position.value.y++;
    await assert.rejects(api.apply(prefab, locator, { active: false }, precondition), /precondition/);
    assert.equal(effects().length, 1);
});

test('failure during recording keeps partial edits undoable and never saves or pops history', async () => {
    const { api, overrides, effects } = fixture();
    const { precondition } = await api.inspect(prefab, locator);
    overrides['set-property'] = arg => arg.path === 'active';
    await assert.rejects(api.apply(prefab, locator, { active: false, text: 'B' }, precondition), /partial/);
    assert.deepEqual(effects().map(([message]) => message),
        ['selection', 'begin-recording', 'set-property', 'set-property', 'end-recording']);
});

test('switching during begin-recording aborts before the first write', async () => {
    const { api, state, overrides, effects } = fixture();
    const { precondition } = await api.inspect(prefab, locator);
    overrides['begin-recording'] = () => { state.uuid = 'B'; return 'tx'; };
    await assert.rejects(api.apply(prefab, locator, { active: false }, precondition), /changed/);
    assert.deepEqual(effects().at(-1), ['cancel-recording', 'tx']);
});

test('a component reorder inside an edit cannot redirect a property write', async () => {
    const { api, overrides, node, effects } = fixture();
    const { precondition } = await api.inspect(prefab, locator);
    overrides['begin-recording'] = () => {
        node.__comps__.reverse();
        return 'tx';
    };
    await assert.rejects(api.apply(prefab, locator, { text: 'Changed' }, precondition), /property changed/);
    assert.deepEqual(effects().map(([message]) => message), ['selection', 'begin-recording', 'cancel-recording']);
});

test('concurrent edits serialize, reject stale state, and leave the command queue usable', async () => {
    const { api, effects } = fixture();
    const { precondition } = await api.inspect(prefab, locator);
    const first = api.apply(prefab, locator, { active: false }, precondition);
    const stale = api.apply(prefab, locator, { text: 'Overwrite' }, precondition);
    const save = api.save(prefab);
    await assert.rejects(stale, /precondition/);
    assert.equal((await first).dirty, true);
    assert.equal((await save).dirty, false);
    assert.deepEqual(effects().map(([message]) => message),
        ['selection', 'begin-recording', 'set-property', 'end-recording', 'save-scene']);
});

test('scene hierarchy starts at the scene and unsupported assets stay unopened', async () => {
    const { api, overrides, effects } = fixture();
    await api.open(scene);
    const selected = await api.inspect(scene, { indices: [0, 1], _id: 'title' });
    assert.equal(selected.node.uuid, 'title');
    overrides['query-asset-info'] = () => ({ ...assets[0], type: 'cc.TextAsset' });
    await assert.rejects(api.open(prefab), /invalid/);
    assert.deepEqual(effects(), [['open-asset', 'B'], ['selection', 'node', ['title']]]);
});

test('unknown dirty or loading states block switching, including unsaved untitled scenes', async () => {
    const { api, state, effects } = fixture();
    state.ready = false;
    assert.deepEqual(await api.status(), { ready: false, dirty: false, path: null, uuid: null });
    await assert.rejects(api.open(scene), /not ready/);
    Object.assign(state, { ready: true, uuid: '', mode: 'general', dirty: true });
    assert.deepEqual(await api.status(), { ready: true, dirty: true, path: null, uuid: null });
    await assert.rejects(api.open(scene), /Save or discard/);
    state.dirty = undefined;
    await assert.rejects(api.open(scene), /dirty state/);
    assert.deepEqual(effects(), []);
});

function withGraphics() {
    const f = fixture();
    const [transform, label] = f.node.__comps__;
    f.node.rotation = dump({ x: 12, y: -30, z: dump(90), __type__: 'cc.Vec3' }, 'cc.Vec3');
    transform.value.anchorPoint = dump({ x: 0.5, y: 0.7 }, 'cc.Vec2');
    label.value.color = {
        ...dump({ r: 0, g: 171, b: 255, a: dump(1), __type__: 'cc.Color' }, 'cc.Color'),
        displayName: 'Color',
    };
    f.node.__comps__.unshift(dump({ uuid: dump('custom') }, 'CustomScript'));
    return { ...f, transform, label };
}

test('Euler, anchor and Label RGBA edits share one undo and retain the latest Creator dump metadata', async () => {
    const { api, effects, overrides, label } = withGraphics();
    const synced = await api.sync();
    const before = await api.inspect(prefab, locator);
    assert.deepEqual(synced.node, before.node);
    assert.equal(synced.precondition, before.precondition);
    assert.deepEqual(before.node.rotation, { x: 12, y: -30, z: 90 });
    assert.deepEqual(before.node.anchor, { x: 0.5, y: 0.7 });
    assert.equal(before.node.color, '00ABFF01');
    overrides['begin-recording'] = () => {
        label.value.color.value.a.tooltip = 'Opacity';
        return 'tx';
    };
    const after = await api.apply(prefab, locator, {
        rotation: { z: -45.5 }, anchor: { x: 0.25 }, color: 'A72B0000',
    }, synced.precondition);
    assert.deepEqual(after.node.rotation, { x: 12, y: -30, z: -45.5 });
    assert.deepEqual(after.node.anchor, { x: 0.25, y: 0.7 });
    assert.equal(after.node.color, 'A72B0000');
    assert.notEqual(after.precondition, before.precondition);
    assert.deepEqual(effects().map(([op]) => op),
        ['selection', 'begin-recording', 'set-property', 'set-property', 'set-property', 'end-recording']);
    const writes = effects().filter(([op]) => op === 'set-property').map(([, arg]) => arg);
    assert.ok(writes.every(arg => arg.record === false && arg.uuid === 'title'));
    assert.deepEqual(writes.map(arg => arg.path), ['rotation', '__comps__.1.anchorPoint', '__comps__.2.color']);
    assert.deepEqual(writes[0].dump.value, { x: 12, y: -30, z: dump(-45.5), __type__: 'cc.Vec3' });
    assert.deepEqual(writes[2].dump, {
        type: 'cc.Color', displayName: 'Color',
        value: { r: 167, g: 43, b: 0, a: { ...dump(0), tooltip: 'Opacity' }, __type__: 'cc.Color' },
    });
});

test('Sprite color supports plain byte channels and a no-op skips undo recording', async () => {
    const { api, label, effects } = withGraphics();
    label.type = 'cc.Sprite';
    label.value = { uuid: dump('sprite'), color: dump({ r: 1, g: 2, b: 3, a: 0 }, 'cc.Color') };
    const before = await api.sync();
    assert.equal(before.node.color, '01020300');
    assert.ok(!('text' in before.node));
    await api.apply(prefab, locator, { color: '01020300' }, before.precondition);
    assert.deepEqual(effects(), []);
    const result = await api.apply(prefab, locator, { color: 'FF80C2FF' }, before.precondition);
    assert.deepEqual(label.value.color.value, { r: 255, g: 128, b: 194, a: 255 });
    assert.equal(result.node.color, 'FF80C2FF');
});

test('unusable types and ambiguous components disable only their own fields', async () => {
    const { api, node, transform, label, effects } = withGraphics();
    node.rotation.type = 'cc.Quat';
    transform.value.anchorPoint.type = 'cc.Vec3';
    label.value.color.value.a = 256;
    const invalid = await api.sync();
    for (const key of ['rotation', 'anchor', 'color']) assert.ok(!(key in invalid.node));
    assert.equal(invalid.node.text, '旧');
    label.value.color.value.a = 255;
    transform.value.anchorPoint.type = 'cc.Vec2';
    node.__comps__.push(dump({ uuid: dump('sprite') }, 'cc.Sprite'), structuredClone(transform));
    const ambiguous = await api.sync();
    for (const key of ['color', 'anchor', 'size']) assert.ok(!(key in ambiguous.node));
    assert.equal(ambiguous.node.text, '旧');
    await assert.rejects(api.apply(prefab, locator, { color: '12345678' }, ambiguous.precondition), /missing/);
    assert.deepEqual(effects(), []);
});

test('invalid edits, stale colors and locked properties cannot start a transaction', async () => {
    const { api, node, transform, label, effects } = withGraphics();
    const before = await api.sync();
    for (const bad of [{ rotation: { w: 0 } }, { rotation: { x: NaN } }, { anchor: { z: 0.3 } },
        { color: '112233' }, { color: '#12345678' }, { color: 'aabbcc99' }, { color: 12345678 }]) {
        await assert.rejects(api.apply(prefab, locator, { text: 'A', ...bad }, before.precondition));
    }
    label.value.color.value.b = 10;
    await assert.rejects(api.apply(prefab, locator, { color: 'FF00FF00' }, before.precondition), /precondition/);
    node.rotation.lock = { z: { message: 'Locked' } };
    transform.value.anchorPoint.readonly = true;
    label.value.color.value.a.readonly = true;
    const locked = await api.sync();
    for (const key of ['rotation', 'anchor', 'color']) assert.ok(!(key in locked.node));
    assert.deepEqual(effects(), []);
});
