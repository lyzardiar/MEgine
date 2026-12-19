'use strict';

const fs = require('node:fs');
const path = require('node:path');

function scriptUrl(relative) {
    if (typeof relative !== 'string') return null;
    const name = relative.replace(/\\/g, '/');
    if (!/\.(ts|js)$/i.test(name) || /[:?#%\x00-\x1f]/.test(name) ||
        name.split('/').some(part => !part || /[. ]$/.test(part))) return null;
    return 'db://assets/' + name;
}

// Creator normally notices external changes when its window regains focus.
// A linked editor can stay in the background through an entire edit/play cycle.
// Observe names only. Never open, execute or copy the game scripts here.
function watchScripts(project, watch = fs.watch, limit = 256) {
    const assets = path.join(project, 'assets');
    const paths = new Map();
    let serial = 0;
    let overflow = 0;
    let watcher;
    let closed = false;

    function invalidate() {
        paths.clear();
        overflow = ++serial;
    }

    function event(_kind, name) {
        if (closed) return;
        if (!name || typeof name !== 'string') return invalidate();
        const url = scriptUrl(name);
        if (!url) return;
        if (overflow || (!paths.has(url) && paths.size >= limit)) return invalidate();
        paths.set(url, ++serial);
    }

    function attach() {
        if (watcher || closed) return;
        try {
            const current = watch(assets, {recursive: true, persistent: false, encoding: 'utf8'}, event);
            watcher = current;
            current.on('error', () => {
                if (closed || watcher !== current) return;
                invalidate();
                watcher = undefined;
                current.close();
            });
        } catch {
            invalidate();
        }
    }
    attach();

    return {
        snapshot() {
            if (closed) throw new Error('Script listener closed.');
            // A restart or missing filename means some notifications may have
            // been lost. Ask Creator to check the project once, never guess.
            if (!watcher) attach();
            return {serial, full: Boolean(overflow), urls: [...paths.keys()]};
        },
        confirm(batch) {
            if (overflow <= batch.serial) overflow = 0;
            for (const [url, revision] of paths) {
                if (revision <= batch.serial) paths.delete(url);
            }
        },
        // Only pass direct, ordinary project files to a targeted import.
        // A removed script can no longer be stat'd but its parent still matters.
        async validate(url) {
            const relative = url?.slice('db://assets/'.length);
            if (!relative || scriptUrl(relative) !== url) throw new Error('Invalid project script URL.');
            let file = project;
            const target = path.join(assets, relative);
            for (const part of ['assets', ...relative.split('/')]) {
                file = path.join(file, part);
                const info = await fs.promises.lstat(file).catch(error => {
                    if (error.code === 'ENOENT') return null;
                    throw error;
                });
                if (!info) return false;
                if (info.isSymbolicLink()) throw new Error('Linked script path not supported: ' + url);
                if (file === target ? !info.isFile() : !info.isDirectory()) {
                    throw new Error('Expected a script file under assets: ' + url);
                }
            }
            return true;
        },
        close() {
            if (closed) return;
            closed = true;
            watcher?.close();
            paths.clear();
        },
    };
}

module.exports = {watchScripts, scriptUrl};
