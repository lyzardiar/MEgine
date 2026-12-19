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

    function event(kind, name) {
        if (closed) return;
        if (!name || typeof name !== 'string') return invalidate();
        const url = scriptUrl(name);
        if (!url) {
            // Windows may only send the folder name when a script directory
            // moves. Ignore normal asset and atomic-save noise, then let
            // AssetDB reconcile unknown renames instead of guessing children.
            if (kind === 'rename' &&
                !/\.(?:meta|tmp|bak|swp|scene|prefab|json|atlas|png|jpe?g|webp|mp3|wav|ogg|anim|mtl|fnt|ttf)$/i.test(name)) {
                invalidate();
            }
            return;
        }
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
                if (!info) return null;
                if (info.isSymbolicLink()) throw new Error('Linked script path not supported: ' + url);
                if (file === target ? !info.isFile() : !info.isDirectory()) {
                    throw new Error('Expected a script file under assets: ' + url);
                }
                if (file === target) return {mtime:info.mtimeMs};
            }
            return null;
        },
        close() {
            if (closed) return;
            closed = true;
            watcher?.close();
            paths.clear();
        },
    };
}

// In 3.8.5 refresh-asset may resolve with null well before the preview
// JavaScript has been emitted. AssetDB alone cannot establish play readiness.
function scriptSync(Editor, root, {
    changes = watchScripts(root),
    now = Date.now,
    pause = ms => new Promise(resolve => setTimeout(resolve, ms)),
    timeout = 20000,
    verify,
} = {}) {
    const messages = Editor.Message;
    const ask = (name, ...args) => messages.request('asset-db', name, ...args);
    let compiling = false;
    let requirePreview = false;
    let observing = false;
    let closed = false;
    function notice(_uuid, asset) {
        if (observing && asset?.url?.startsWith('db://assets/') &&
            /\.(ts|js)$/i.test(asset.url) && !/\.d\.ts$/i.test(asset.url)) {
            requirePreview = true;
        }
    }
    const listeners = {
        'asset-db:asset-change': notice,
        'asset-db:asset-add': notice,
        'asset-db:asset-delete': notice,
        'programming:compile-start'(scope) {
            if (scope === 'project') compiling = true;
        },
        'programming:pack-build-end'(target) {
            if (target === 'preview') requirePreview = false;
        },
        'programming:compiled'(scope) {
            if (scope === 'project') compiling = false;
        },
    };
    const registered = [];
    function close() {
        if (closed) return;
        closed = true;
        changes.close();
        for (const [topic, handler] of registered) messages.removeBroadcastListener(topic, handler);
    }
    try {
        for (const [topic, handler] of Object.entries(listeners)) {
            messages.addBroadcastListener(topic, handler);
            registered.push([topic, handler]);
        }
    } catch (error) {
        close();
        throw error;
    }

    async function flush(canRefresh, playing = false) {
        const deadline = now() + timeout;
        const check = () => {
            if (closed) throw new Error('Creator Link closed.');
            if (now() >= deadline) throw new Error('Scripts are not ready. Check the Creator console and retry.');
        };
        async function settle(after, earliest = 0) {
            for (;;) {
                check();
                if (now() >= earliest && !compiling && (!after || !requirePreview) &&
                    await ask('query-ready') && !await ask('is-busy') &&
                    !compiling && (!after || !requirePreview)) return;
                await pause(60);
            }
        }
        let refreshed = 0, reconciled = false;
        batches: for (;;) {
            check();
            const batch = changes.snapshot();
            if (!batch.full && !batch.urls.length && !compiling && !requirePreview) {
                if (playing && verify) {
                    await verify([]);
                    if (compiling || requirePreview || changes.snapshot().serial !== batch.serial) continue;
                }
                return {refreshed, reconciled};
            }
            await settle(false);
            await canRefresh();
            // Deleted paths, directory changes and watcher overflow must be
            // reconciled by Creator. Do not manufacture or delete sidecars.
            let full = batch.full || batch.urls.length > 12;
            const files = new Map();
            for (const url of batch.urls) {
                const file = await changes.validate(url);
                if (file) files.set(url, file);
                else full = true;
            }
            observing = true;
            try {
                if (full) {
                    check();
                    await ask('refresh');
                    reconciled = true;
                } else {
                    for (const url of batch.urls) {
                        check();
                        if (await ask('refresh-asset', url) === false) {
                            throw new Error('Creator could not refresh ' + url);
                        }
                        refreshed++;
                    }
                }
                // The refresh reply can precede the first compiler broadcast.
                // A short quiet period only applies to explicit script changes.
                await settle(true, now() + (full || batch.urls.length ? 120 : 0));
                const expected = [];
                for (const [url, file] of files) {
                    const asset = await ask('query-asset-info', url);
                    if (!asset?.uuid || asset.url !== url || asset.invalid || asset.imported === false) {
                        throw new Error('Check the updated script in Creator: ' + url);
                    }
                    if (!verify || /\.d\.ts$/i.test(url)) continue;
                    // JS plugins are loaded separately from the module graph.
                    if (/\.js$/i.test(url) && (await ask('query-asset-meta', asset.uuid))?.userData?.isPlugin) continue;
                    expected.push({name:url.slice('db://'.length), uuid:asset.uuid, mtime:file.mtime});
                }
                if (verify) {
                    const until = Math.min(deadline - 60, now() + 2400);
                    for (;;) {
                        try {
                            await verify(expected);
                            break;
                        } catch (error) {
                            if (changes.snapshot().serial !== batch.serial) continue batches;
                            if (error.code !== 'STALE_PREVIEW' || now() >= until) throw error;
                            await pause(60);
                            await settle(true);
                        }
                    }
                }
                await canRefresh();
                check();
                if (compiling || requirePreview) continue;
                changes.confirm(batch);
            } finally {
                observing = false;
            }
        }
    }
    return {flush, close};
}

module.exports = {watchScripts, scriptUrl, scriptSync};
