'use strict';

const net = require('node:net');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {createDocumentController} = require('./document.cjs');
const {createPlayController} = require('./play.cjs');
const LIMIT = 2 * 1024 * 1024;

function descriptorPath(root, home = os.homedir()) {
    let normalized = fs.realpathSync.native(root);
    if (process.platform === 'win32') normalized = normalized.replace(/\\/g, '/').toLowerCase();
    const id = crypto.createHash('sha256').update(normalized.replace(/\/+$/, '')).digest('hex');
    return path.join(home, '.mengine', 'creator-link', id + '.json');
}

function commands(Editor, documents, play) {
    const ask = (pkg, name, ...args) => Editor.Message.request(pkg, name, ...args);
    return async (method, p) => {
        if (!p || typeof p !== 'object' || Array.isArray(p)) throw new Error('Expected an object.');
        switch (method) {
            case 'status': {
                const ready = Boolean(await ask('asset-db','query-ready')) && !await ask('asset-db','is-busy');
                const doc = ready ? await documents.status() : null;
                return {assetsReady:ready, document:doc, player:play.getStatus()};
            }
            case 'open': return documents.open(p.path);
            case 'inspect': return documents.inspect(p.path, p.node);
            case 'apply': return documents.apply(p.path, p.node, p.edits, p.precondition);
            case 'save': return documents.save(p.path);
            case 'undo': return documents.undo(p.path);
            case 'redo': return documents.redo(p.path);
            case 'play': {
                const doc = await documents.status();
                if (!doc.ready) throw new Error('Wait for Creator to finish loading the document.');
                if (doc.dirty) throw new Error('Save the active document in Creator before running.');
                return play.play(p.path);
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

async function start(Editor, home) {
    if (Editor.App.version !== '3.8.5') throw new Error('MEngine Link requires Creator 3.8.5.');
    const root = fs.realpathSync.native(Editor.Project.path);
    const file = descriptorPath(root, home);
    const token = crypto.randomBytes(32);
    const documents = createDocumentController(Editor);
    const player = createPlayController(Editor);
    const dispatch = commands(Editor, documents, player);
    let closing = false, operation;
    const server = net.createServer(socket => {
        socket.setTimeout(10000, () => socket.destroy());
        socket.on('error', () => socket.destroy());
        let pending = [], size = 0, accepted = false;
        const respond = (value) => {
            if (socket.destroyed) return;
            const encoded = JSON.stringify(value);
            socket.end((Buffer.byteLength(encoded) > LIMIT ? '{"ok":false,"error":"Response too large."}' : encoded) + '\n');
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
            if (closing || operation) return respond({ok:false, error:'Creator Link is busy. Wait for the previous operation.'});
            operation = dispatch(msg.method, msg.params).then(result=>respond({ok:true, result}),
                error=>respond({ok:false,error:String(error?.message || 'Creator operation failed.').slice(0,1024)}))
                .finally(()=> {operation = undefined;});
        });
    });
    server.maxConnections = 8;
    await new Promise((resolve,reject)=>{
        server.once('error',reject);
        server.listen(0,'127.0.0.1',()=>{server.off('error',reject);resolve();});
    });
    const descriptor = {protocol:1, version:Editor.App.version,root,pid:process.pid,port:server.address().port,token:token.toString('hex')};
    const staging = file + '.' + process.pid + '.' + crypto.randomUUID();
    try {
        fs.mkdirSync(path.dirname(file), {recursive:true,mode:0o700});
        fs.writeFileSync(staging, JSON.stringify(descriptor), {flag:'wx',mode:0o600});
        fs.renameSync(staging,file);
    } catch(error) {
        server.close();
        try { fs.unlinkSync(staging); } catch {}
        throw error;
    }
    return {async close() {
        closing = true;
        server.close();
        try {
            if (JSON.parse(fs.readFileSync(file,'utf8')).token === descriptor.token) fs.unlinkSync(file);
        } catch {}
        if (operation) await operation;
        await player.stop();
    }};
}

module.exports = {start,descriptorPath,commands};
