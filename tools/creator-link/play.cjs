'use strict';

const http = require('node:http');

function assetUrl(path) {
    if (typeof path !== 'string' || !path.startsWith('assets/') || !path.endsWith('.scene') ||
        /[\\:?#%\x00-\x1f]/.test(path) || path.split('/').some(p => !p || /[. ]$/.test(p))) {
        throw new Error('Expected a project-relative assets/*.scene path');
    }
    return 'db://' + path;
}

function localPreviewUrl(raw, port, scene) {
    if (!Number.isInteger(port) || port <= 0 || port > 65535 || typeof raw !== 'string') {
        throw new Error('Creator preview server is unavailable');
    }
    const url = new URL(raw);
    if (url.protocol !== 'http:' || url.username || url.password || Number(url.port || 80) !== port) {
        throw new Error('Preview URL does not match this Creator server');
    }
    // 3.8.5 accepts ?scene=<uuid>, even when a prefab is currently being edited.
    // No project settings or user preview preferences need to be written.
    const preview = new URL('http://127.0.0.1:' + port + '/');
    preview.searchParams.set('scene', scene);
    return preview;
}

function readSettings(url) {
    return new Promise((resolve, reject) => {
        const request = http.get(url, { agent: false }, response => {
            if (response.statusCode !== 200) {
                response.resume();
                reject(new Error('Creator settings HTTP ' + response.statusCode));
                return;
            }
            let size = 0;
            const chunks = [];
            response.on('error', reject);
            response.on('data', chunk => {
                size += chunk.length;
                if (size > 32 * 1024 * 1024) response.destroy(new Error('Creator settings too large'));
                else chunks.push(chunk);
            });
            response.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
        });
        request.on('error', reject);
        request.setTimeout(15000, () => request.destroy(new Error('Creator settings timed out')));
    });
}

function createPlayController(Editor, get = readSettings) {
    const ask = (pkg, name, ...args) => Editor.Message.request(pkg, name, ...args);
    let status = { state: 'idle' };
    function stop() {
        status = { state: 'idle' };
        return { ...status };
    }

    async function play(scenePath, { timeoutMs = 20000 } = {}) {
        const dbUrl = assetUrl(scenePath);
        if (!Number.isInteger(timeoutMs) || timeoutMs < 0 || timeoutMs > 120000) {
            throw new Error('Invalid import timeout');
        }
        const deadline = Date.now() + timeoutMs;
        while (!(await ask('asset-db', 'query-ready')) || await ask('asset-db', 'is-busy')) {
            const remaining = deadline - Date.now();
            if (remaining <= 0) throw new Error('Creator AssetDB is still importing');
            await new Promise(resolve => setTimeout(resolve, Math.min(250, remaining)));
        }
        const asset = await ask('asset-db', 'query-asset-info', dbUrl);
        if (!asset?.uuid || asset.type !== 'cc.SceneAsset' || asset.url !== dbUrl ||
            asset.imported === false || asset.invalid) {
            throw new Error('Creator AssetDB has no imported scene at ' + scenePath);
        }
        const [raw, port] = await Promise.all([
            ask('preview', 'query-preview-url'),
            ask('server', 'query-port'),
        ]);
        const url = localPreviewUrl(raw, port, asset.uuid);
        const settings = new URL('/settings.js' + url.search, url);
        const source = await get(settings);
        // Extract just the launch field. Never execute JS supplied by a game.
        const uuid = /"launch"\s*:\s*\{[^{}]*"launchScene"\s*:\s*"([^"]+)"/.exec(source)?.[1];
        if (uuid !== asset.uuid) throw new Error('Creator preview did not select ' + scenePath);
        status = { state: 'ready', scenePath, sceneUuid: uuid, url: url.href };
        return { ...status };
    }
    return { play, getStatus: () => ({ ...status }), stop };
}

module.exports = { createPlayController };
