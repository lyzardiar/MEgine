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

const vectors = {
    position: ['x', 'y', 'z'], scale: ['x', 'y', 'z'], size: ['width', 'height'],
    rotation: ['x', 'y', 'z'], anchor: ['x', 'y'],
};
const rgba = ['r', 'g', 'b', 'a'];
// Creator's inspector exposes rotation as Euler degrees, unlike Node.rotation (Quat).
const valueTypes = { rotation: 'cc.Vec3', anchor: 'cc.Vec2', color: 'cc.Color' };

function colorHex(value) {
    const channels = rgba.map(key => unwrap(value[key]));
    if (!channels.every(n => Number.isInteger(n) && n >= 0 && n <= 255)) return null;
    return channels.map(n => n.toString(16).padStart(2, '0')).join('').toUpperCase();
}

function propertyDump(key, dump, input) {
    if (!valueTypes[key]) return { type: dump.type, isArray: false, value: input };
    // Preserve Creator's value-type tags, inspector hints and wrapped numeric fields.
    const value = { ...dump.value };
    const axes = key === 'color' ? rgba : vectors[key];
    axes.forEach((axis, index) => {
        const n = key === 'color' ? parseInt(input.slice(2 * index, 2 * index + 2), 16) : input[axis];
        if (unwrap(value[axis]) === n) return;
        const previous = value[axis];
        value[axis] = object(previous) ? { ...previous, value: n } : n;
    });
    return { ...dump, value };
}

function snapshot(doc, uuid, raw, locator) {
    check(unwrap(raw?.uuid) === uuid, 'Node changed during inspection');
    const name = unwrap(raw.name);
    check(typeof name === 'string' && (locator.name === undefined || locator.name === name), 'Node name changed');
    if (locator._id !== undefined) check(locator._id && locator._id === uuid, 'Serialized node ID mismatch');
    const fileId = unwrap(unwrap(raw.__prefab__)?.fileId);
    if (locator.fileId !== undefined) {
        check(locator.fileId && locator.fileId === fileId, 'Prefab fileId missing or changed');
    }

    const node = { uuid };
    const fields = new Map();
    function add(key, path, dump, component) {
        if (!object(dump) || !('value' in dump) || dump.invalid) return;
        if (valueTypes[key]) {
            if (dump.type !== valueTypes[key] || !object(dump.value) || dump.isArray || dump.readonly) return;
            const parts = key === 'color' ? rgba : vectors[key];
            if (parts.some(axis => dump.value[axis]?.invalid || dump.value[axis]?.readonly || dump.lock?.[axis])) return;
        }
        const axes = vectors[key];
        let value = axes ? Object.fromEntries(axes.map(axis => [axis, unwrap(dump.value?.[axis])])) : dump.value;
        if (key === 'color') {
            value = colorHex(value);
            if (!value) return;
        }
        if (axes && !axes.every(axis => Number.isFinite(value[axis]))) return;
        node[key] = value;
        fields.set(key, { path, dump, component: unwrap(component?.value?.uuid) });
    }
    for (const key of ['name', 'active', 'position', 'scale', 'rotation']) add(key, key, raw[key]);
    const components = raw.__comps__ || [];
    const transforms = components.filter(c => c?.type === 'cc.UITransform');
    const labels = components.filter(c => c?.type === 'cc.Label');
    const renderers = components.filter(c => c?.type === 'cc.Label' || c?.type === 'cc.Sprite');
    const identities = [];
    for (const [index, comp] of components.entries()) {
        identities.push([comp?.type, unwrap(comp?.value?.uuid)]);
        const prefix = '__comps__.' + index + '.';
        if (transforms.length === 1 && comp === transforms[0]) {
            add('size', prefix + 'contentSize', comp.value?.contentSize, comp);
            add('anchor', prefix + 'anchorPoint', comp.value?.anchorPoint, comp);
        }
        if (labels.length === 1 && comp === labels[0]) {
            add('text', prefix + 'string', comp.value?.string, comp);
            add('fontSize', prefix + 'fontSize', comp.value?.fontSize, comp);
        }
        if (renderers.length === 1 && comp === renderers[0]) add('color', prefix + 'color', comp.value?.color, comp);
    }
    const locked = !!unwrap(raw.locked);
    const identity = typeof fileId === 'string' && fileId ? { fileId } : {};
    const state = [doc.uuid, doc.path, node, identities, locked, unwrap(raw.parent?.uuid), identity];
    const precondition = createHash('sha256').update(JSON.stringify(state)).digest('hex');
    return { node, fields, locked, precondition, identity };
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
        } else if (key === 'color') {
            check(typeof input === 'string' && /^[0-9A-F]{8}$/.test(input), 'Expected color as uppercase RRGGBBAA');
        } else if (key === 'active') {
            check(typeof input === 'boolean', 'Expected boolean active');
        } else if (key === 'fontSize') {
            check(Number.isFinite(input) && input > 0 && !(input < dump.min || input > dump.max), 'Invalid fontSize');
        } else {
            check(typeof input === 'string' && !input.includes('\0'), 'Expected a string for ' + key);
            if (key === 'name') check(input.trim() && !/[\/\r\n]/.test(input), 'Invalid node name');
        }
        if (JSON.stringify(before) !== JSON.stringify(value)) {
            writes.push({ key, path, value });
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

    // In CustomCreator 3.8.5 a prefab Undo after Save can return false for
    // query-dirty even though the file and live component now disagree.
    // query-scene-json cannot resolve this: it returns the *underlying scene*.
    // Retain bounded fingerprints for this document's edited nodes instead.
    let history;
    // A prefab fileId belongs to its template and may recur in an instance.
    // Keep one clean IPC hierarchy to verify indexed requests across native edits.
    let cleanPrefab;
    function prefabView(doc) {
        if (!/\.prefab$/i.test(doc.path)) return null;
        if (cleanPrefab?.uuid !== doc.uuid) cleanPrefab = {uuid: doc.uuid, tree: null};
        return cleanPrefab;
    }
    function journal(doc) {
        if (history?.uuid !== doc.uuid) {
            history = {
                uuid: doc.uuid, path: doc.path, saved: new Map(), unknown: false, pending: false,
                changed: new Set(), mismatches: new Set(), revision: 0, savedRevision: 0, needsSave: false,
            };
        }
        return history;
    }
    function track(doc, current) {
        const record = journal(doc);
        const key = current.node.uuid;
        if (record.saved.has(key)) return;
        if (record.saved.size >= 64) record.unknown = true;
        else record.saved.set(key, current.result.dirty ? null : current.precondition);
    }
    async function fingerprint(doc, uuid) {
        try {
            const raw = await scene('query-node', uuid);
            return snapshot(doc, uuid, raw, {uuid}).precondition;
        } catch {
            // A removed, replaced or unavailable node cannot establish clean state.
            return null;
        }
    }
    async function matchesSaved(doc, record) {
        if (record.unknown || !record.saved.size) return false;
        for (const [uuid, hash] of record.saved) {
            if (!hash || hash !== await fingerprint(doc, uuid)) return false;
        }
        return true;
    }

    function nodeChanged(uuid) {
        const record = history;
        if (!record || !/\.prefab$/i.test(record.path) || !record.saved.size) return;
        if (typeof uuid === 'string') {
            if (!record.saved.has(uuid)) return;
            record.changed.add(uuid);
        } else {
            for (const key of record.saved.keys()) record.changed.add(key);
        }
        record.revision++;
    }

    function assetChanged(uuid) {
        if (cleanPrefab?.uuid === uuid) cleanPrefab = undefined;
        const record = history;
        if (!record || uuid !== record.uuid || !/\.prefab$/i.test(record.path)) return;
        // An import could be a native save of the undone version. A later
        // Redo matching the *old* baseline would then incorrectly look clean.
        if (record.revision !== record.savedRevision) record.needsSave = true;
    }

    // Creator's native prefab Undo may leave query-dirty false. Re-read
    // invalidated live UUIDs once, retaining the result between status polls.
    async function nativeChanges(record) {
        if (record.changed.size) {
            const revision = record.revision;
            const keys = [...record.changed];
            const values = await Promise.all(keys.map(key => fingerprint(record, key)));
            if (revision !== record.revision) return true;
            keys.forEach((key, i) => {
                if (values[i] && values[i] === record.saved.get(key)) record.mismatches.delete(key);
                else record.mismatches.add(key);
                record.changed.delete(key);
            });
        }
        return record.mismatches.size > 0;
    }

    async function captureSaved(doc, record) {
        const revision = record.revision;
        const next = new Map(await Promise.all([...record.saved.keys()].map(async key =>
            [key, await fingerprint(doc, key)])));
        const checked = match(doc, await live(true));
        check(!checked.dirty && revision === record.revision, 'Creator changed the document while confirming its save');
        record.saved = next;
        record.pending = false;
        record.needsSave = false;
        record.changed.clear();
        record.mismatches.clear();
        record.savedRevision = revision;
        return checked;
    }

    Editor.Message.addBroadcastListener?.('scene:change-node', nodeChanged);
    Editor.Message.addBroadcastListener?.('asset-db:asset-change', assetChanged);

    async function live(nativeOnly = false) {
        const ready = await scene('query-is-ready');
        if (!ready) return { uuid: null, ready: false, dirty: false };
        const [dirty, mode, current] = await Promise.all([
            scene('query-dirty'), scene('query-scene-mode'), scene('query-current-scene'),
        ]);
        check(typeof dirty === 'boolean', 'Unknown Creator dirty state');
        const uuid = object(current) ? unwrap(current.uuid) : current;
        if (cleanPrefab && cleanPrefab.uuid !== uuid) cleanPrefab = undefined;
        check(uuid === null || typeof uuid === 'string', 'Unknown Creator document identity');
        const pendingHistory = !nativeOnly && !dirty && history?.uuid === uuid &&
            (history.needsSave || history.pending || await nativeChanges(history));
        return { ready: true, dirty: dirty || Boolean(pendingHistory), uuid: uuid || null, mode };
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
        if (state.dirty && history?.uuid === state.uuid && (history.needsSave || history.pending || history.mismatches.size)) {
            throw new Error('Save the current document with Ctrl+S in MEngine to confirm the version before switching');
        }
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
        const before = await guard(doc);
        const record = journal(doc);
        if (message === 'save-scene') {
            cleanPrefab = undefined;
            // The native prefab panel emits an AssetDB change for both saves
            // and external imports. Only an acknowledged save establishes a
            // new baseline. Keep the guard if confirmation is interrupted.
            if (record.saved.size && /\.prefab$/i.test(doc.path)) record.needsSave = true;
            const saved = await scene(message);
            // CustomCreator 3.8.5 returns true for a prefab and the asset UUID
            // for a scene, despite the public boolean type declaration. Never
            // accept an arbitrary truthy result or a different document.
            const sceneReceipt = /\.scene$/i.test(doc.path) && typeof saved === 'string' && saved === doc.uuid;
            check(saved === true || sceneReceipt, 'Creator rejected ' + message);
            const after = match(doc, await live(true));
            check(!after.dirty, 'Creator still has unsaved edits');
            return captureSaved(doc, record);
        }
        // Mark before sending. A timeout does not imply that no edit ran.
        record.pending = true;
        const result = await scene(message);
        check(result !== false, 'Creator rejected ' + message);
        const after = match(doc, await live(true));
        if (before.dirty && !after.dirty && await matchesSaved(doc, record)) {
            const checked = match(doc, await live(true));
            if (!checked.dirty) record.pending = false;
        }
        return guard(doc);
    }

    async function read(doc, locator) {
        const before = await guard(doc);
        // A dirty native hierarchy can have reordered siblings with the same name.
        // Only stable IDs or a live UUID can identify the target in this case.
        const positional = locator?.indices && !locator.uuid && !locator._id && !locator.fileId;
        check(!positional || !before.dirty, 'Save and Sync before selecting this node by position');
        const view = prefabView(doc);
        const tree = await scene('query-node-tree');
        const uuid = locate(tree, doc.path, locator);
        const data = snapshot(doc, uuid, await scene('query-node', uuid), locator);
        const state = await guard(doc);
        check(!positional || !state.dirty, 'Save and Sync before selecting this node by position');
        if (view) {
            check(view === cleanPrefab || !locator.indices || locator.uuid, 'Prefab changed during inspection. Sync again');
            if (!before.dirty && !state.dirty) {
                view.tree = tree;
            } else if (locator.indices && locator.fileId && !locator.uuid && !locator._id) {
                check(view.tree && locate(view.tree, doc.path, locator) === uuid,
                    'Save and Sync before selecting this prefab node by position');
            }
        }
        return { ...data, result: { ...state, ...data.identity, node: data.node, precondition: data.precondition } };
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
        const view = prefabView(doc);
        const tree = await scene('query-node-tree');
        const root = documentRoot(tree, doc.path);
        const found = findNode(root, uuid);
        if (!found || selectedNode() !== uuid) return status();

        // Native selection and document changes can happen between scene requests.
        const raw = await scene('query-node', uuid);
        const state = await guard(doc);
        if (state.dirty || !raw || selectedNode() !== uuid || (view && view !== cleanPrefab)) return state;
        const { node, precondition, identity } = snapshot(doc, uuid, raw, { name: unwrap(found.node.name) });
        if (view) view.tree = tree;
        return { ...state, ...identity, node, precondition, indices: found.indices };
    }

    async function apply(path, locator, edits, precondition) {
        const doc = await resolve(path);
        const current = await read(doc, locator);
        check(current.precondition === precondition, 'Stale or missing precondition. Inspect the node again');
        const writes = prepare(current, edits);
        if (!writes.length) return current.result;
        const uuid = current.node.uuid;
        track(doc, current);
        const id = await scene('begin-recording', uuid, { auto: false, tag: 'MEngine' });
        check(typeof id === 'string' && id, 'Creator did not start undo recording');
        let attempted = false;
        try {
            for (const { key, path, value } of writes) {
                // A native inspector can change components while an IPC request is pending.
                const now = snapshot(doc, uuid, await scene('query-node', uuid), { uuid });
                const field = now.fields.get(key);
                const unchanged = !now.locked && field?.path === path && !field.dump.readonly
                    && field.component === current.fields.get(key).component
                    && JSON.stringify(now.node[key]) === JSON.stringify(current.node[key]);
                check(unchanged, 'Node property changed during editing: ' + key);
                const dump = propertyDump(key, field.dump, value);
                await guard(doc);
                attempted = true;
                const result = await scene('set-property', { uuid, path, record: false, dump });
                check(result === true, 'Creator rejected ' + path);
            }
        } catch (error) {
            // cancel-recording discards the command, it does not guarantee rollback.
            // Keep partial changes undoable without popping unrelated user edits.
            if (attempted) journal(doc).pending = true;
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
        close() {
            Editor.Message.removeBroadcastListener?.('scene:change-node', nodeChanged);
            Editor.Message.removeBroadcastListener?.('asset-db:asset-change', assetChanged);
        },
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
