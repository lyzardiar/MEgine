'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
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
                case 'query-node-tree': return tree;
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
    const effects = () => calls.filter(([message]) => !message.startsWith('query-'));
    return { state, calls, effects, overrides, node, tree, api: createDocumentController(editor) };
}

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
