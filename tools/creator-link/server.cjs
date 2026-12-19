'use strict';

const net = require('node:net');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {createDocumentController} = require('./document.cjs');
const {createPlayController} = require('./play.cjs');
const {scriptSync} = require('./script-changes.cjs');
const {previewRecord} = require('./preview-record.cjs');
const LIMIT = 2 * 1024 * 1024;

function descriptorPath(root, home = os.homedir()) {
    let normalized = fs.realpathSync.native(root);
    if (process.platform === 'win32') normalized = normalized.replace(/\\/g, '/').toLowerCase();
    const id = crypto.createHash('sha256').update(normalized.replace(/\/+$/, '')).digest('hex');
    return path.join(home, '.mengine', 'creator-link', id + '.json');
}

// A Creator save can be followed by a second serialization during AssetDB
// import. Publishing the first write would invalidate the host snapshot.
async function savedDocument(Editor, documents, name) {
    const saved = await documents.save(name);
    const file = path.join(Editor.Project.path, saved.path);
    let previous;
    let quietSince = 0;
    const deadline = Date.now() + 8000;
    while (Date.now() < deadline) {
        const busy = await Editor.Message.request('asset-db', 'is-busy');
        let current;
        if (!busy) {
            try {
                const stat = await fs.promises.stat(file, {bigint:true});
                current = [stat.size, stat.mtimeNs, stat.ino].join('/');
            } catch (error) {
                if (!['ENOENT','EBUSY','EACCES'].includes(error.code)) throw error;
            }
        }
        if (!current || current !== previous) quietSince = Date.now();
        if (current && Date.now() - quietSince >= 180) {
            const same = await documents.status();
            if (same.ready && same.uuid === saved.uuid && same.path === saved.path && !same.dirty) return saved;
            throw new Error('File saved. The Creator document has changed since. Sync it again.');
        }
        previous = current;
        await new Promise(resolve => setTimeout(resolve, 50));
    }
    throw new Error('File saved. Wait for Creator import to finish, then Sync.');
}

async function focusScene(Editor) {
    // 3.8.5 can return false for an already focused Scene tab. Activating
    // the tab and raising its top-level window are two separate operations.
    if (!await Editor.Panel.focus('scene') && !await Editor.Panel.has('scene')) {
        throw new Error('Document open. Activate the Scene panel in Creator.');
    }
    if (!process.versions.electron) return;
    const {BrowserWindow} = require('electron');
    const windows = BrowserWindow.getAllWindows().filter(w => !w.isDestroyed() &&
        w.getTitle().endsWith(' - Cocos Creator 3.8.5') && (w.isVisible() || w.isMinimized()));
    if (windows.length === 1) {
        const [window] = windows;
        if (window.isMinimized()) window.restore();
        window.focus();
    }
}

function commands(Editor, documents, play, scripts) {
    const ask = (pkg, name, ...args) => Editor.Message.request(pkg, name, ...args);
    async function refreshScripts(doc, playing = false) {
        return scripts.flush(async () => {
            const current = await documents.status();
            if (!current.ready || current.uuid !== doc.uuid || current.path !== doc.path) {
                throw new Error('Creator changed documents during script refresh. Sync again.');
            }
            if (current.dirty) throw new Error('Save the active document in MEngine with Ctrl+S before refreshing scripts.');
        }, playing);
    }
    return async (method, p) => {
        if (!p || typeof p !== 'object' || Array.isArray(p)) throw new Error('Expected an object.');
        switch (method) {
            case 'status': {
                const ready = Boolean(await ask('asset-db','query-ready')) && !await ask('asset-db','is-busy');
                const doc = ready ? await documents.status() : null;
                return {assetsReady:ready, document:doc, player:play.getStatus()};
            }
            case 'sync': {
                if (!await ask('asset-db', 'query-ready') || await ask('asset-db', 'is-busy')) {
                    throw new Error('Creator is still importing. Wait for AssetDB and Sync again.');
                }
                if (scripts) {
                    const doc = await documents.status();
                    if (!doc.ready || doc.dirty) return doc;
                    await refreshScripts(doc);
                }
                return documents.sync();
            }
            case 'open': {
                const opened = await documents.open(p.path);
                // Only an explicit "Open in Creator" may activate its panel.
                // Keep typing and hierarchy selection in the host uninterrupted.
                if (p.focus === true) await focusScene(Editor);
                return opened;
            }
            case 'inspect': return documents.inspect(p.path, p.node);
            case 'apply': return documents.apply(p.path, p.node, p.edits, p.precondition);
            case 'save': return savedDocument(Editor, documents, p.path);
            case 'undo': return documents.undo(p.path);
            case 'redo': return documents.redo(p.path);
            case 'play': {
                const doc = await documents.status();
                if (!doc.ready) throw new Error('Wait for Creator to finish loading the document.');
                if (doc.dirty) throw new Error('Save the active document in MEngine with Ctrl+S before running.');
                const update = scripts && await refreshScripts(doc, true);
                const game = await play.play(p.path);
                if (update?.refreshed || update?.reconciled) return {...game, scripts: update};
                return game;
            }
            case 'stop': return play.stop();
            case 'editScript': {
                const name = p.path;
                if (typeof name !== 'string' || !/^assets\/.+\.(ts|js)$/i.test(name) ||
                    /[\\:\x00-\x1f#?%]/.test(name) || name.split('/').some(part => !part || part === '..' || part === '.')) {
                    throw new Error('Select a project TypeScript or JavaScript file.');
                }
                const asset = await ask('asset-db','query-asset-info','db://' + name);
                if (!asset?.uuid || asset.url !== 'db://' + name || asset.invalid || asset.imported === false ||
                    !['typescript','javascript','script'].includes(asset.importer)) {
                    throw new Error('Script not indexed in Creator.');
                }
                if (await ask('asset-db','open-asset',asset.uuid) === false) throw new Error('Set the external script editor in Creator.');
                return {path:name};
            }
            default: throw new Error('Unknown MEngine Link operation.');
        }
    };
}

// Losing an IPC response must not lock out every later session request.
// A timed out query cannot change the document. A write has an unknown
// outcome, so keep its exclusive slot until Creator actually answers.
function boundedQueries(Editor, timeoutMs) {
    const messages = Editor.Message;
    const request = async (channel, method, ...args) => {
        const result = messages.request(channel, method, ...args);
        if (!method.startsWith('query-') && method !== 'is-busy') return result;
        let timer;
        try {
            const expiry = new Promise((_, reject) => {
                timer = setTimeout(() => reject(new Error(
                    'Creator query timed out: ' + channel + '/' + method + '. Wait for Creator and retry.'
                )), timeoutMs);
            });
            return await Promise.race([result, expiry]);
        } finally {
            clearTimeout(timer);
        }
    };
    return Object.create(Editor, {Message:{value:{
        request,
        addBroadcastListener: (...args) => messages.addBroadcastListener(...args),
        removeBroadcastListener: (...args) => messages.removeBroadcastListener(...args),
    }}});
}

async function start(Editor, home, {readTimeoutMs = 7500} = {}) {
    if (Editor.App.version !== '3.8.5') throw new Error('MEngine Link requires Creator 3.8.5.');
    const root = fs.realpathSync.native(Editor.Project.path);
    const file = descriptorPath(root, home);
    const token = crypto.randomBytes(32);
    Editor = boundedQueries(Editor, readTimeoutMs);
    const documents = createDocumentController(Editor);
    const player = createPlayController(Editor);
    let dispatch, scripts;
    let closing = false, operation, waitingForStatus = false;
    const server = net.createServer(socket => {
        socket.setTimeout(10000, () => socket.destroy());
        socket.on('error', () => socket.destroy());
        let pending = [], size = 0, accepted = false;
        const respond = (value) => {
            if (socket.destroyed) return;
            const encoded = JSON.stringify(value);
            socket.end((Buffer.byteLength(encoded) > LIMIT ? '{"ok":false,"error":"Response too large."}' : encoded) + '\n');
        };
        const busy = () => respond({ok:false, error:'Creator Link is busy. Wait for the previous operation.'});
        const run = msg => {
            if (closing || socket.destroyed) return busy();
            // A second status observer can be checking startup at exactly
            // the instant the host asks to open its document or run it.
            if (operation?.method === 'status') {
                if (msg.method === 'status' && msg.params && typeof msg.params === 'object' && !Array.isArray(msg.params)) {
                    operation.done.then(respond);
                    return;
                }
                if (!waitingForStatus && (msg.method === 'open' || msg.method === 'play')) {
                    waitingForStatus = true;
                    operation.done.then(() => {
                        waitingForStatus = false;
                        if (!socket.destroyed) run(msg);
                    });
                    return;
                }
            }
            if (operation) return busy();
            const done = dispatch(msg.method, msg.params)
                .then(result => ({ok:true, result}),
                    error => ({ok:false,error:String(error?.message || 'Creator operation failed.').slice(0,1024)}))
                .finally(() => { operation = undefined; });
            operation = {method:msg.method,done};
            done.then(respond);
        };
        socket.on('data', chunk => {
            if (accepted) return;
            size += chunk.length;
            if (size > LIMIT) return socket.destroy();
            pending.push(chunk);
            if (!chunk.includes(10)) return;
            accepted = true;
            socket.setTimeout(65000);
            const input = Buffer.concat(pending).toString('utf8');
            pending = [];
            let msg;
            try { msg = JSON.parse(input); } catch { return socket.destroy(); }
            if (msg?.protocol !== 1 || typeof msg.token !== 'string' || !/^[\da-f]{64}$/i.test(msg.token) ||
                !crypto.timingSafeEqual(token, Buffer.from(msg.token, 'hex'))) return socket.destroy();
            run(msg);
        });
    });
    server.maxConnections = 8;
    try {
        await new Promise((resolve,reject)=>{
            server.once('error',reject);
            server.listen(0,'127.0.0.1',()=>{server.off('error',reject);resolve();});
        });
    } catch (error) {
        documents.close();
        throw error;
    }
    const descriptor = {protocol:1, version:Editor.App.version,root,pid:process.pid,port:server.address().port,token:token.toString('hex')};
    const staging = file + '.' + process.pid + '.' + crypto.randomUUID();
    try {
        scripts = scriptSync(Editor, root, {verify: previewRecord(root)});
        dispatch = commands(Editor, documents, player, scripts);
        fs.mkdirSync(path.dirname(file), {recursive:true,mode:0o700});
        fs.writeFileSync(staging, JSON.stringify(descriptor), {flag:'wx',mode:0o600});
        fs.renameSync(staging,file);
    } catch(error) {
        server.close();
        scripts?.close();
        documents.close();
        try { fs.unlinkSync(staging); } catch {}
        throw error;
    }
    return {async close() {
        closing = true;
        server.close();
        scripts.close();
        documents.close();
        try {
            if (JSON.parse(fs.readFileSync(file,'utf8')).token === descriptor.token) fs.unlinkSync(file);
        } catch {}
        if (operation) await operation.done;
        await player.stop();
    }};
}

module.exports = {start,descriptorPath,commands};
