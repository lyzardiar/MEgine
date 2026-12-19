'use strict';

const fs = require('node:fs');
const path = require('node:path');
const {fileURLToPath} = require('node:url');

// CustomCreator 3.8.5 can publish a successful preview build with a broken
// script omitted. The settings URL and the AssetDB entry both remain valid.
// Read the packer's data only. Never load a module or a chunk from the game.
const recordPath = 'temp/programming/packer-driver/targets/preview/main-record.json';
const prerequisites = 'cce:/internal/x/prerequisite-imports';
const limit = 64 * 1024 * 1024;

function assetName(root, url) {
    if (typeof url !== 'string' || !url.startsWith('file:///')) return;
    let file;
    try { file = fileURLToPath(url); } catch { return; }
    const rel = path.relative(path.join(root, 'assets'), file);
    if (path.isAbsolute(rel) || rel.startsWith('..' + path.sep) ||
        !/\.(?:ts|js)$/i.test(rel) || /\.d\.ts$/i.test(rel)) return;
    return 'assets/' + rel.replace(/\\/g, '/');
}

function key(file) {
    return process.platform === 'win32' ? file.toLowerCase() : file;
}

function indexModules(root, modules) {
    if (!modules || typeof modules !== 'object' || Array.isArray(modules)) {
        throw new Error('Invalid Creator preview module list.');
    }
    const index = new Map();
    for (const [url, value] of Object.entries(modules)) {
        const name = assetName(root, url);
        if (name && typeof value?.chunkId === 'string' && value.chunkId) {
            index.set(key(name), value.mTimestamp);
        }
    }
    // This also detects a compile failure that predates the file watcher.
    for (const item of modules[prerequisites]?.imports || []) {
        const name = assetName(root, item?.value);
        if (name && !index.has(key(name))) throw missing(name);
    }
    return index;
}

function missing(name) {
    return new Error('Creator did not compile ' + name + '. Check the Creator console, fix the script and retry.');
}

function previewRecord(root) {
    let cached;
    async function read() {
        let file = root;
        let stat;
        for (const part of recordPath.split('/')) {
            file = path.join(file, part);
            stat = await fs.promises.lstat(file, {bigint:true});
            if (stat.isSymbolicLink()) throw new Error('Linked Creator preview record path is not supported.');
        }
        if (!stat.isFile() || stat.size > limit) throw new Error('Invalid or oversized Creator preview record.');
        const revision = [stat.ino,stat.size,stat.mtimeNs,stat.ctimeNs].join('/');
        if (cached?.revision === revision) return cached.index;
        const data = JSON.parse(await fs.promises.readFile(file, 'utf8'));
        const index = indexModules(root, data?.modules);
        cached = {revision,index};
        return index;
    }
    return async function verify(expected) {
        let modules;
        try { modules = await read(); }
        catch (error) {
            if (error.code || error instanceof SyntaxError) {
                throw new Error('Creator preview record is unavailable. Wait for script compilation and retry.');
            }
            throw error;
        }
        for (const {name,uuid,mtime} of expected) {
            const stamp = modules.get(key(name));
            if (!stamp) throw missing(name);
            if ((uuid !== undefined && stamp.uuid !== uuid) ||
                (mtime !== undefined && stamp.mtime !== mtime)) {
                const error = new Error('Creator is still serving an older version of ' + name + '. Retry after compilation.');
                error.code = 'STALE_PREVIEW';
                throw error;
            }
        }
    };
}

module.exports = {previewRecord, recordPath};
