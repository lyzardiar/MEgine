'use strict';

const { createHash } = require('crypto');

function check(ok, message) {
    if (!ok) throw new Error(message);
}

const object = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const unwrap = value => object(value) && 'value' in value ? value.value : value;

function documentPath(path) {
    return typeof path === 'string' && /^assets\/.+\.(prefab|scene)$/i.test(path)
        && path.startsWith('assets/') && !/[\\:?#%\x00-\x1f]/.test(path)
        && path.split('/').every(part => part && !/[. ]$/.test(part));
}

// Creator's hierarchy uses plain fields. Inspector dumps have { type, value } wrappers.
function documentRoot(tree, path) {
    if (Array.isArray(tree)) {
        check(tree.length === 1, 'Ambiguous Creator hierarchy root');
        [tree] = tree;
    }
    if (/\.prefab$/i.test(path) && (tree?.isScene || tree?.type === 'cc.Scene' || tree?.__type__ === 'cc.Scene')) {
        check(tree.children?.length === 1, 'Ambiguous prefab root');
        tree = tree.children[0];
    }
    // CustomCreator places UI prefabs under a transient, canvas-sized editor node.
    // It is not part of the serialized child indices and must never be edited.
    if (/\.prefab$/i.test(path) && unwrap(tree?.name) === 'should_hide_in_hierarchy') {
        check(tree.children?.length === 1, 'Ambiguous prefab canvas');
        tree = tree.children[0];
    }
    return tree;
}

// Keep a parent link during traversal so only the selected path needs an index array.
function findNode(root, uuid) {
    const stack = [{ node: root }];
    let found;
    while (stack.length) {
        const entry = stack.pop();
        if (unwrap(entry.node?.uuid) === uuid) {
            check(!found, 'Ambiguous node UUID');
            found = entry;
        }
        const children = entry.node?.children || [];
        for (let index = 0; index < children.length; index++) {
            stack.push({ node: children[index], index, parent: entry });
        }
    }
    if (!found) return null;
    const indices = [];
    for (let entry = found; entry.parent; entry = entry.parent) indices.push(entry.index);
    check(indices.length <= 512, 'Node path exceeds the supported depth');
    return { node: found.node, indices: indices.reverse() };
}

function locate(tree, path, locator) {
    check(object(locator), 'A node locator is required');
    let target = documentRoot(tree, path);
    if (locator.indices !== undefined) {
        check(Array.isArray(locator.indices) && locator.indices.length <= 512, 'Invalid node indices');
        for (const index of locator.indices) {
            check(Number.isSafeInteger(index) && index >= 0, 'Invalid node index');
            target = target?.children?.[index];
        }
    } else {
        check(typeof locator.uuid === 'string' && locator.uuid, 'Provide node indices or a live UUID');
        target = findNode(target, locator.uuid)?.node;
    }
    const uuid = unwrap(target?.uuid);
    check(typeof uuid === 'string' && uuid, 'Node missing from the current document');
    check(locator.uuid === undefined || uuid === locator.uuid, 'Node UUID changed');
    return uuid;
}

const vectors = { position: ['x', 'y', 'z'], scale: ['x', 'y', 'z'], size: ['width', 'height'] };

function snapshot(doc, uuid, raw, locator) {
    check(unwrap(raw?.uuid) === uuid, 'Node changed during inspection');
    const name = unwrap(raw.name);
    check(typeof name === 'string' && (locator.name === undefined || locator.name === name), 'Node name changed');
    if (locator._id !== undefined) check(locator._id && locator._id === uuid, 'Serialized node ID mismatch');
    if (locator.fileId !== undefined) {
        const prefab = unwrap(raw.__prefab__);
        check(locator.fileId && locator.fileId === unwrap(prefab?.fileId), 'Prefab fileId missing or changed');
    }

    const node = { uuid };
    const fields = new Map();
    function add(key, path, dump, component) {
        if (!object(dump) || !('value' in dump) || dump.invalid) return;
        check(!fields.has(key), 'Ambiguous component for ' + key);
        const axes = vectors[key];
        const value = axes ? Object.fromEntries(axes.map(axis => [axis, unwrap(dump.value?.[axis])])) : dump.value;
        if (axes && !axes.every(axis => Number.isFinite(value[axis]))) return;
        node[key] = value;
        fields.set(key, { path, dump, component: unwrap(component?.value?.uuid) });
    }
    for (const key of ['name', 'active', 'position', 'scale']) add(key, key, raw[key]);
    const components = raw.__comps__ || [];
    const identities = [];
    for (const [index, comp] of components.entries()) {
        identities.push([comp?.type, unwrap(comp?.value?.uuid)]);
        const prefix = '__comps__.' + index + '.';
        if (comp?.type === 'cc.UITransform') add('size', prefix + 'contentSize', comp.value?.contentSize, comp);
        if (comp?.type === 'cc.Label') {
            add('text', prefix + 'string', comp.value?.string, comp);
            add('fontSize', prefix + 'fontSize', comp.value?.fontSize, comp);
        }
    }
    const locked = !!unwrap(raw.locked);
    const state = [doc.uuid, doc.path, node, identities, locked, unwrap(raw.parent?.uuid)];
    const precondition = createHash('sha256').update(JSON.stringify(state)).digest('hex');
    return { node, fields, locked, precondition };
}

function prepare(current, edits) {
    check(object(edits) && Object.keys(edits).length, 'Expected a non-empty edit object');
    check(!current.locked, 'Creator node is locked');
    const writes = [];
    for (const [key, input] of Object.entries(edits)) {
        const field = current.fields.get(key);
        check(field, 'Unsupported or missing property: ' + key);
        const { path, dump } = field;
        check(!dump.readonly && !dump.isArray, 'Read-only property: ' + key);
        let value = input;
        const before = current.node[key];
        if (vectors[key]) {
            check(object(input) && Object.keys(input).length, 'Expected axes for ' + key);
            value = { ...before };
            for (const [axis, n] of Object.entries(input)) {
                check(vectors[key].includes(axis) && Number.isFinite(n) && (key !== 'size' || n >= 0), 'Invalid ' + key + ' axis');
                check(!dump.lock?.[axis] && !dump.value[axis]?.readonly, 'Locked axis: ' + key + '.' + axis);
                value[axis] = n;
            }
        } else if (key === 'active') {
            check(typeof input === 'boolean', 'Expected boolean active');
        } else if (key === 'fontSize') {
            check(Number.isFinite(input) && input > 0 && !(input < dump.min || input > dump.max), 'Invalid fontSize');
        } else {
            check(typeof input === 'string' && !input.includes('\0'), 'Expected a string for ' + key);
            if (key === 'name') check(input.trim() && !/[\/\r\n]/.test(input), 'Invalid node name');
        }
        if (JSON.stringify(before) !== JSON.stringify(value)) {
            writes.push({ key, path, dump: { type: dump.type, isArray: false, value } });
        }
    }
    return writes;
}

function createDocumentController(Editor) {
    const request = (channel, message, ...args) => Editor.Message.request(channel, message, ...args);
    const scene = (message, ...args) => request('scene', message, ...args);
    const assetInfo = key => request('asset-db', 'query-asset-info', key);

    // Never let a second request switch documents or save a half-finished edit.
    let pending = Promise.resolve();
    function serial(action) {
        return (...args) => {
            const result = pending.then(() => action(...args));
            pending = result.catch(() => {});
            return result;
        };
    }

    async function resolve(path) {
        check(documentPath(path), 'Expected an assets/ path to a .scene or .prefab');
        const info = await assetInfo('db://' + path);
        const type = /\.prefab$/i.test(path) ? 'cc.Prefab' : 'cc.SceneAsset';
        check(info?.uuid && info.url === 'db://' + path && info.type === type
            && info.imported !== false && !info.invalid, 'Document missing, invalid or asset path mismatch');
        return { path, uuid: info.uuid };
    }

    async function live() {
        const ready = await scene('query-is-ready');
        if (!ready) return { uuid: null, ready: false, dirty: false };
        const [dirty, mode, current] = await Promise.all([
            scene('query-dirty'), scene('query-scene-mode'), scene('query-current-scene'),
        ]);
        check(typeof dirty === 'boolean', 'Unknown Creator dirty state');
        const uuid = object(current) ? unwrap(current.uuid) : current;
        check(uuid === null || typeof uuid === 'string', 'Unknown Creator document identity');
        return { ready: true, dirty, uuid: uuid || null, mode };
    }

    async function status() {
        const { ready, dirty, uuid } = await live();
        const info = uuid && await assetInfo(uuid);
        const path = info?.url?.startsWith('db://') ? info.url.slice(5) : null;
        return { path: info?.uuid === uuid && documentPath(path) ? path : null, uuid, dirty, ready };
    }

    function match(doc, state) {
        check(state.ready && state.uuid === doc.uuid, 'Creator document changed or not open');
        const prefab = /\.prefab$/i.test(doc.path);
        check(prefab ? state.mode === 'prefab' : state.mode === 'general', 'Creator is not editing this document in its normal mode');
        return { ...doc, dirty: state.dirty };
    }

    async function guard(doc) {
        return match(doc, await live());
    }

    async function open(path) {
        const doc = await resolve(path);
        const state = await live();
        check(state.ready, 'Creator is not ready');
        if (state.uuid === doc.uuid) return match(doc, state);
        check(!state.dirty, 'Save or discard the current document in Creator before switching');
        check(['', 'general', 'prefab'].includes(state.mode), 'Leave animation or preview mode before switching');
        const sent = await request('asset-db', 'open-asset', doc.uuid);
        check(sent !== false, 'Creator rejected open-asset');
        // open-asset only acknowledges dispatch. Do not operate on the previous hierarchy.
        let stableRoot = null;
        for (let attempt = 0; attempt < 120; attempt++) {
            const next = await live();
            if (next.ready && next.uuid === doc.uuid && ['prefab', 'general'].includes(next.mode)) {
                // A tab switch may expose the destination UUID before the new scene
                // worker has replaced the previous hierarchy. Require two observations.
                const tree = await scene('query-node-tree');
                const root = unwrap((Array.isArray(tree) ? tree[0] : tree)?.uuid);
                if (root && root === stableRoot) {
                    const after = await live();
                    if (after.ready && after.uuid === doc.uuid) return match(doc, after);
                }
                stableRoot = root || null;
            } else {
                stableRoot = null;
            }
            await new Promise(resolve => setTimeout(resolve, 100));
        }
        throw new Error('Creator did not activate the requested document');
    }

    async function command(path, message) {
        const doc = await resolve(path);
        await guard(doc);
        const result = await scene(message);
        check(message === 'save-scene' ? result === true : result !== false, 'Creator rejected ' + message);
        const after = await guard(doc);
        if (message === 'save-scene') check(!after.dirty, 'Creator still has unsaved edits');
        return after;
    }

    async function read(doc, locator) {
        await guard(doc);
        const uuid = locate(await scene('query-node-tree'), doc.path, locator);
        const data = snapshot(doc, uuid, await scene('query-node', uuid), locator);
        const state = await guard(doc);
        return { ...data, result: { ...state, node: data.node, precondition: data.precondition } };
    }

    async function inspect(path, locator) {
        const current = await read(await resolve(path), locator);
        Editor.Selection.update('node', [current.node.uuid]);
        return current.result;
    }

    function selectedNode() {
        const ids = Editor.Selection.getSelected('node');
        return Array.isArray(ids) && ids.length === 1 && typeof ids[0] === 'string' ? ids[0] : null;
    }

    async function sync() {
        const doc = await status();
        if (!doc.ready || doc.dirty || !doc.path) return doc;
        const uuid = selectedNode();
        if (!uuid) return doc;
        const root = documentRoot(await scene('query-node-tree'), doc.path);
        const found = findNode(root, uuid);
        if (!found || selectedNode() !== uuid) return status();

        // Native selection and document changes can happen between scene requests.
        const raw = await scene('query-node', uuid);
        const state = await guard(doc);
        if (state.dirty || !raw || selectedNode() !== uuid) return state;
        const { node, precondition } = snapshot(doc, uuid, raw, { name: unwrap(found.node.name) });
        return { ...state, node, precondition, indices: found.indices };
    }

    async function apply(path, locator, edits, precondition) {
        const doc = await resolve(path);
        const current = await read(doc, locator);
        check(current.precondition === precondition, 'Stale or missing precondition. Inspect the node again');
        const writes = prepare(current, edits);
        if (!writes.length) return current.result;
        const uuid = current.node.uuid;
        const id = await scene('begin-recording', uuid, { auto: false, tag: 'MEngine' });
        check(typeof id === 'string' && id, 'Creator did not start undo recording');
        let attempted = false;
        try {
            for (const { key, path, dump } of writes) {
                // A native inspector can change components while an IPC request is pending.
                const now = snapshot(doc, uuid, await scene('query-node', uuid), { uuid });
                const field = now.fields.get(key);
                const unchanged = !now.locked && field?.path === path && !field.dump.readonly
                    && field.component === current.fields.get(key).component
                    && JSON.stringify(now.node[key]) === JSON.stringify(current.node[key]);
                check(unchanged, 'Node property changed during editing: ' + key);
                await guard(doc);
                attempted = true;
                const result = await scene('set-property', { uuid, path, record: false, dump });
                check(result === true, 'Creator rejected ' + path);
            }
        } catch (error) {
            // cancel-recording discards the command, it does not guarantee rollback.
            // Keep partial changes undoable without popping unrelated user edits.
            const closed = await scene(attempted ? 'end-recording' : 'cancel-recording', id);
            check(closed !== false, 'Undo recording failed. Inspect changes in Creator before saving');
            if (attempted) throw new Error(error.message + '. Check for partial edits in Creator before saving');
            throw error;
        }
        // CustomCreator acknowledges end-recording without returning a value.
        check(await scene('end-recording', id) !== false, 'Undo recording failed. Inspect changes in Creator before saving');
        return (await read(doc, { uuid })).result;
    }

    return {
        status: serial(status),
        sync: serial(sync),
        open: serial(open),
        inspect: serial(inspect),
        apply: serial(apply),
        save: serial(path => command(path, 'save-scene')),
        undo: serial(path => command(path, 'undo')),
        redo: serial(path => command(path, 'redo')),
    };
}

module.exports = { createDocumentController };
