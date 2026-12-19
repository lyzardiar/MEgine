'use strict';

const { test } = require('node:test');
const { EventEmitter } = require('node:events');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const { start, descriptorPath, commands } = require('../server.cjs');

const evidence = path.resolve(__dirname, '../../../tmp/docs-artifacts/E471/server');

test('save waits for reimport and secondary serialization before reporting success', async t => {
    fs.mkdirSync(evidence, {recursive:true});
    const project = fs.mkdtempSync(path.join(evidence, 'settle-'));
    const asset = 'UI.prefab';
    const file = path.join(project, asset);
    const saved = {path:asset, uuid:'A', dirty:false};
    let polls = 0;
    const editor = {Project:{path:project}, Message:{request: async () => {
        polls++;
        if (polls === 3) fs.writeFileSync(file, 'serialized again');
        return polls === 2;
    }}};
    const documents = {
        async save() { fs.writeFileSync(file, 'first'); return saved; },
        async status() { return {...saved, ready:true}; },
    };
    t.after(() => { fs.unlinkSync(file); fs.rmdirSync(project); });
    assert.deepEqual(await commands(editor,documents)('save',{path:asset}),saved);
    assert.ok(polls >= 6);
    assert.equal(fs.readFileSync(file,'utf8'),'serialized again');
    documents.status = async () => ({...saved, ready:true, dirty:true});
    await assert.rejects(commands(editor,documents)('save',{path:asset}), /document has changed/);
});

test('focuses the native panel only on explicit open after a successful document switch', async () => {
    const opened = {path:'assets/Panel.prefab', uuid:'a', dirty:false};
    const calls = [];
    const editor = {Panel:{focus:async panel => { calls.push(panel); return true; }}};
    const dispatch = commands(editor,{open:async file => {
        if (file !== opened.path) throw Error('dirty');
        return opened;
    }});
    assert.deepEqual(await dispatch('open',{path:opened.path}),opened);
    await assert.rejects(dispatch('open',{path:'assets/Other.scene',focus:true}),/dirty/);
    assert.deepEqual(calls,[]);
    assert.deepEqual(await dispatch('open',{path:opened.path,focus:true}),opened);
    assert.deepEqual(calls,['scene']);
    editor.Panel.focus = async () => false;
    editor.Panel.has = async () => true;
    assert.deepEqual(await dispatch('open',{path:opened.path,focus:true}),opened);
    editor.Panel.has = async () => false;
    await assert.rejects(dispatch('open',{path:opened.path,focus:true}), /Activate/);
});

test('sync reads the active document and its selection only after import', async () => {
    const active = {path:'assets/one.prefab', ready:true, dirty:false, indices:[1,4], node:{name:'Label'}};
    let busy = true, queried = 0;
    const editor = {Message:{request:async (_,method) => method === 'query-ready' || busy}};
    const dispatch = commands(editor, {sync: async () => { queried++; return active; }});
    await assert.rejects(dispatch('sync',{}), /still importing/);
    assert.equal(queried,0);
    busy = false;
    assert.deepEqual(await dispatch('sync',{path:'assets/other.scene'}),active);
    assert.equal(queried,1);
});

// Connect only to this test's ephemeral listener. Never read a user session descriptor.
function exchange(descriptor, method, params = {}, overrides = {}) {
    const { port, protocol, token } = descriptor;
    const line = JSON.stringify({ protocol, token, method, params, ...overrides }) + '\n';
    return new Promise((resolve, reject) => {
        let body = '';
        const socket = net.createConnection({ host: '127.0.0.1', port }, () => socket.write(line));
        socket.setTimeout(4000, () => socket.destroy(new Error('Local Creator Link test timed out')));
        socket.setEncoding('utf8');
        socket.on('data', part => { body += part; });
        socket.on('error', reject);
        socket.on('end', () => {
            try {
                if (!body) return resolve(null);
                assert.ok(body.endsWith('\n'), 'Missing response terminator');
                resolve(JSON.parse(body));
            } catch (error) { reject(error); }
        });
    });
}

async function fixture(t, handlers = {}, options) {
    fs.mkdirSync(evidence, { recursive: true });
    const dir = fs.mkdtempSync(path.join(evidence, 'session-'));
    const home = path.join(dir, 'home');
    const project = path.join(dir, '示例 Project');
    fs.mkdirSync(path.join(project, 'assets'), {recursive:true});
    const file = descriptorPath(project, home);
    const calls = [];
    const notifications = new EventEmitter();
    const editor = {
        App: { version: '3.8.5' },
        Project: { path: project },
        Message: {
            addBroadcastListener: notifications.on.bind(notifications),
            removeBroadcastListener: notifications.off.bind(notifications),
            async request(pkg, name, ...args) {
                calls.push([pkg, name, ...args]);
                if (handlers[name]) return handlers[name](...args);
                switch (pkg + '/' + name) {
                    case 'asset-db/query-ready': return true;
                    case 'asset-db/is-busy': return false;
                    case 'scene/query-is-ready': return true;
                    case 'scene/query-current-scene': return 'scene-id';
                    case 'scene/query-dirty': return false;
                    case 'scene/query-scene-mode': return 'general';
                    case 'asset-db/query-asset-info': return { uuid: 'scene-id', type: 'cc.SceneAsset', url: 'db://assets/示例.scene' };
                    default: throw new Error('Unexpected Creator call: ' + pkg + '/' + name);
                }
            },
        },
    };
    let session;
    async function close() {
        if (session) await session.close();
        session = undefined;
    }
    t.after(async () => {
        await close();
        assert.deepEqual(notifications.eventNames(), [], 'all project listeners must be released');
        assert.equal(path.dirname(path.resolve(dir)), evidence);
        fs.rmSync(dir, { recursive: true, force: true });
    });
    session = await start(editor, home, options);
    const descriptor = JSON.parse(fs.readFileSync(file, 'utf8'));
    const send = (...args) => exchange(descriptor, ...args);
    return { descriptor, file, project, home, editor, calls, send, close };
}

test('loopback status round trip uses the current project and removes its descriptor on close', async t => {
    const { descriptor, file, project, home, send, close } = await fixture(t);
    assert.equal(descriptor.root, fs.realpathSync.native(project));
    assert.equal(descriptor.protocol, 1);
    assert.equal(descriptor.version, '3.8.5');
    assert.equal(descriptor.pid, process.pid);
    assert.equal(path.dirname(file), path.join(home, '.mengine', 'creator-link'));
    assert.deepEqual(fs.readdirSync(path.dirname(file)), [path.basename(file)]);
    assert.deepEqual(await send('status'), {
        ok: true,
        result: {
            assetsReady: true, player: { state: 'idle' },
            document: { path: 'assets/示例.scene', uuid: 'scene-id', dirty: false, ready: true },
        },
    });
    await close();
    assert.equal(fs.existsSync(file), false);
    await assert.rejects(send('status'), { code: 'ECONNREFUSED' });
});

test('wrong session token or protocol closes the connection before dispatch', async t => {
    const { descriptor, send, calls } = await fixture(t);
    const other = descriptor.token === '0'.repeat(64) ? '1'.repeat(64) : '0'.repeat(64);
    assert.equal(await send('status', {}, { token: other }), null);
    assert.equal(await send('status', {}, { protocol: 0 }), null);
    assert.deepEqual(calls, []);
    assert.equal((await send('status')).ok, true);
});

test('unknown commands and non-object parameters return errors without invoking Creator', async t => {
    const { send, calls } = await fixture(t);
    const unknown = await send('notACommand');
    assert.equal(unknown.ok, false);
    assert.match(unknown.error, /unknown/i);
    for (const value of [null, [], 4, 'not an object']) {
        const result = await send('status', value);
        assert.equal(result.ok, false);
        assert.match(result.error, /object/i);
    }
    assert.deepEqual(calls, []);
});

test('status skips scene queries during import and play refuses unsaved changes', async t => {
    const { send, calls } = await fixture(t, {
        'is-busy': () => true,
        'query-dirty': () => true,
    });
    assert.deepEqual(await send('status'), {
        ok: true, result: { assetsReady: false, document: null, player: { state: 'idle' } },
    });
    assert.deepEqual(calls.splice(0), [['asset-db', 'query-ready'], ['asset-db', 'is-busy']]);
    const play = await send('play', { path: 'assets/示例.scene' });
    assert.equal(play.ok, false);
    assert.match(play.error, /save/i);
    assert.ok(!calls.some(([pkg]) => pkg === 'preview'));
});

test('a second connection cannot interleave an operation and the service recovers after failure', async t => {
    let enter, release;
    const entered = new Promise(resolve => { enter = resolve; });
    const gate = new Promise(resolve => { release = resolve; });
    const { send, calls } = await fixture(t, {
        'query-ready': async () => {
            enter();
            await gate;
            throw new Error('Mock import failed');
        },
    });
    const first = send('status');
    try {
        await Promise.race([entered, first.then(() => assert.fail('First request completed before dispatch'))]);
        const second = await send('stop');
        assert.equal(second.ok, false);
        assert.match(second.error, /busy/i);
        assert.deepEqual(calls, [['asset-db', 'query-ready']]);
    } finally {
        release();
    }
    const failure = await first;
    assert.equal(failure.ok, false);
    assert.match(failure.error, /Mock import failed/);
    assert.equal((await send('stop')).ok, true);
});

test('closing one instance preserves the newer session descriptor for the same project', async t => {
    const { editor, home, file, close } = await fixture(t);
    const replacement = await start(editor, home);
    try {
        const newer = JSON.parse(fs.readFileSync(file, 'utf8'));
        await close();
        assert.equal(JSON.parse(fs.readFileSync(file, 'utf8')).port, newer.port);
        assert.equal((await exchange(newer, 'status')).ok, true);
    } finally {
        await replacement.close();
    }
    assert.equal(fs.existsSync(file), false);
});

test('an unsupported Creator version cannot replace the current session', async t => {
    const { editor, home, file, descriptor } = await fixture(t);
    await assert.rejects(start({ ...editor, App: { version: '3.7.0' } }, home), /3\.8\.5/);
    assert.equal(JSON.parse(fs.readFileSync(file, 'utf8')).port, descriptor.port);
});

test('script commands open indexed JS and TS assets by UUID only', async t => {
    const { send, calls } = await fixture(t, {
        'query-asset-info': url => ({
            url, uuid: 'script-id', importer: url.endsWith('.ts') ? 'typescript' : 'javascript',
        }),
        'open-asset': () => undefined,
    });
    for (const name of ['assets/脚本/Hero.ts', 'assets/Game Scripts/main.js']) {
        assert.deepEqual(await send('editScript', { path: name }), { ok: true, result: { path: name } });
        assert.deepEqual(calls.splice(0), [
            ['asset-db', 'query-asset-info', 'db://' + name],
            ['asset-db', 'open-asset', 'script-id'],
        ]);
    }
});

test('script validation rejects invalid paths before lookup and refuses non-script assets', async t => {
    const { send, calls } = await fixture(t, {
        'query-asset-info': url => ({ url, uuid: 'text-id', importer: 'text' }),
    });
    for (const value of [null, 'db://assets/a.ts', 'assets/a.prefab', 'assets//a.ts', 'assets/../a.js',
        'assets/x\\a.ts', 'assets/./a.js', 'assets/x%2fa.ts', 'scripts/a.ts', 'assets/x.js?other.js']) {
        assert.equal((await send('editScript', { path: value })).ok, false);
    }
    assert.deepEqual(calls, []);
    assert.equal((await send('editScript', { path: 'assets/noscript.js' })).ok, false);
    assert.deepEqual(calls, [['asset-db', 'query-asset-info', 'db://assets/noscript.js']]);
});

test('startup observers share a status and one open can wait behind it without concurrent scene commands', async t => {
    let enter, release;
    const entered = new Promise(resolve => { enter = resolve; });
    const gate = new Promise(resolve => { release = resolve; });
    const {send,calls} = await fixture(t,{
        'query-ready': async () => { enter(); await gate; return true; },
    });
    const first = send('status');
    await entered;
    const observer = send('status');
    const open = send('open',{path:'assets/示例.scene'});
    try {
        // On loopback this later request also ensures that the two prior
        // connections reach the server before the status barrier is released.
        assert.match((await send('save',{path:'assets/示例.scene'})).error,/busy/);
        assert.deepEqual(calls, [['asset-db','query-ready']]);
    } finally {
        release();
    }
    assert.deepEqual(await observer, await first);
    const result = await open;
    assert.equal(result.ok,true,result.error);
    assert.equal(result.result.path,'assets/示例.scene');
    assert.equal(calls.filter(([,name]) => name === 'query-ready').length,1);
    assert.equal(calls.some(([,name]) => name === 'save-scene'),false);
});

test('a hung status query releases the slot and a late response cannot overwrite a subsequent request', async t => {
    let finish;
    const gate = new Promise(resolve => { finish = resolve; });
    let first = true;
    const {send} = await fixture(t,{
        'query-ready': () => {
            if (!first) return false;
            first = false;
            return gate;
        },
    },{readTimeoutMs:35});
    const stalled = await send('status');
    assert.match(stalled.error,/timed out: asset-db\/query-ready/);
    assert.equal((await send('status')).result.assetsReady,false);
    finish(true);
    assert.equal((await send('stop')).ok,true);
});

test('an unconfirmed write keeps its slot beyond the query timeout and is never replayed', async t => {
    let enter, release;
    const entered = new Promise(resolve => { enter = resolve; });
    const gate = new Promise(resolve => { release = resolve; });
    const {send,calls} = await fixture(t,{
        'query-asset-info': () => ({uuid:'code',url:'db://assets/My.ts',importer:'typescript'}),
        'open-asset': async () => { enter(); await gate; return true; },
    }, {readTimeoutMs:25});
    const first = send('editScript',{path:'assets/My.ts'});
    await entered;
    try {
        await new Promise(resolve => setTimeout(resolve,55));
        assert.match((await send('editScript',{path:'assets/My.ts'})).error,/busy/);
    } finally {
        release();
    }
    assert.equal((await first).ok,true);
    assert.equal(calls.filter(([,name]) => name === 'open-asset').length,1);
});
