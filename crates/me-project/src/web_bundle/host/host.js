const host = window.__MENGINE_WEB_HOST__;
delete window.__MENGINE_WEB_HOST__;
const embedded = host.embedded;
const baseUrl = embedded ? new URL('mengine:///') : new URL('./', location.href);
const manifestUrl = new URL('mengine-web-manifest.json', baseUrl);
const jsPath = 'pkg/me_web_player.js';
const wasmPath = 'pkg/me_web_player_bg.wasm';
const params = new URLSearchParams(embedded?.params ?? location.search);
const hashPattern = /^[0-9a-f]{64}$/;

function problem(error_code, boot_stage, message, error_detail = {}) {
    return { error_code, boot_stage, message, error_detail };
}

function validPath(path) {
    return typeof path === 'string' && !/[\\:\x00-\x1f\x7f-\x9f]/.test(path)
        && path.split('/').every((part) => part && part !== '.' && part !== '..');
}

function validPreloadPath(path) {
    if (path === 'Library/Cache/web_project.environment.json' || path === 'Library/Cache/web_project.environment.rgba16f') return true;
    const prefix = 'Library/Cache/web_mesh/';
    if (!path.startsWith(prefix) || !(path.endsWith('.mcook') || path.endsWith('.albedo'))) return false;
    return validPath(path.slice(prefix.length, path.lastIndexOf('.')));
}

function urlFor(path) {
    return new URL(path.split('/').map(encodeURIComponent).join('/'), baseUrl).href;
}

function byteCount(number) {
    return Number.isSafeInteger(number) && number >= 0;
}

async function loadManifest() {
    const detail = { url: manifestUrl.href };
    try {
        let text = embedded?.manifest;
        if (!embedded) {
            const response = await fetch(manifestUrl, { cache: 'no-cache', redirect: 'error' });
            detail.http_status = response.status;
            if (!response.ok) throw new Error('HTTP ' + response.status);
            text = await response.text();
        }
        const manifest = JSON.parse(text);
        if (manifest.schema_version !== 1 || manifest.target !== 'web-wasm' || manifest.graphics_api !== 'webgpu'
            || !Array.isArray(manifest.files) || !Array.isArray(manifest.scenes)
            || !byteCount(manifest.required_bytes) || !byteCount(manifest.total_bytes)) throw new Error('Unsupported manifest schema');

        const files = new Map();
        let total = 0;
        let required = 0;
        for (const file of manifest.files) {
            if (!validPath(file.path) || files.has(file.path) || !byteCount(file.bytes) || !hashPattern.test(file.blake3)
                || typeof file.vfs !== 'boolean' || typeof file.required !== 'boolean') throw new Error('Invalid file entry ' + file.path);
            files.set(file.path, file);
            total += file.bytes;
            if (file.required) required += file.bytes;
        }
        if (total !== manifest.total_bytes || required !== manifest.required_bytes) throw new Error('Invalid manifest byte totals');
        if (![jsPath, wasmPath].every((path) => files.get(path)?.required && !files.get(path).vfs)) throw new Error('Missing production binding entries');
        if (!files.get(manifest.startup_scene)?.required || !files.get(manifest.startup_scene).vfs) throw new Error('Startup scene is not a required VFS entry');
        for (const [path, hash] of Object.entries(manifest.font_payload ?? {})) {
            const file = files.get(path);
            if (!file?.required || !file.vfs || file.blake3 !== hash) throw new Error('Invalid required font entry ' + path);
        }
        for (const [index, scene] of manifest.scenes.entries()) {
            const file = files.get(scene.bundle_path);
            if (scene.build_index !== index || !validPath(scene.source_path) || !file?.vfs
                || scene.bytes !== file.bytes || scene.blake3 !== file.blake3) throw new Error('Invalid scene index ' + index);
            if (scene.preload === undefined) continue;
            if (!Array.isArray(scene.preload) || (scene.bundle_path === manifest.startup_scene && scene.preload.length)
                || new Set(scene.preload).size !== scene.preload.length || scene.preload.some((path) => {
                    const entry = files.get(path);
                    return !entry?.vfs || entry.required || !validPreloadPath(path);
                })) throw new Error('Invalid scene preload ' + index);
        }
        return { text, manifest, files };
    } catch (error) {
        throw problem('ManifestFetchFailed', 'manifest_fetch', String(error), detail);
    }
}

async function fetchFile(file, signal) {
    const url = urlFor(file.path);
    const detail = { asset_path: file.path, url };
    let type;
    let bytes;
    let actualBytes;
    try {
        if (embedded) {
            bytes = await embedded.read(file.path, signal, file.bytes);
            if (file.path === wasmPath) type = 'application/wasm';
        } else {
            const response = await fetch(url, { signal, cache: 'no-cache', redirect: 'error' });
            detail.http_status = response.status;
            if (!response.ok) throw new Error('HTTP ' + response.status);
            bytes = new Uint8Array(await response.arrayBuffer());
            type = response.headers.get('Content-Type');
        }
    } catch (error) {
        if (embedded && byteCount(error?.actualBytesAtLeast)) {
            throw problem('AssetIntegrityMismatch', 'asset_preload', 'Embedded data exceeds the declared length for ' + file.path, {
                ...detail, expected_hash: file.blake3, expected_bytes: file.bytes, actual_bytes_at_least: error.actualBytesAtLeast,
            });
        }
        if (!embedded || !byteCount(error?.actualBytes)) throw problem('AssetMissing', 'asset_preload', String(error), detail);
        actualBytes = error.actualBytes;
    }
    actualBytes ??= bytes.length;
    if (actualBytes !== file.bytes) {
        throw problem('AssetIntegrityMismatch', 'asset_preload', 'Byte length differs for ' + file.path, {
            ...detail, expected_hash: file.blake3, actual_hash: 'length:' + actualBytes,
            expected_bytes: file.bytes, actual_bytes: actualBytes,
        });
    }
    return { bytes, type };
}

async function pool(files, limit, visit, lifetime) {
    const abort = new AbortController();
    const cancel = () => abort.abort(lifetime.reason);
    if (lifetime.aborted) cancel();
    else lifetime.addEventListener('abort', cancel, { once: true });
    const active = new Set();
    // Keep directory fetch concurrency unchanged. Embedded reads allocate their full output.
    const byteBudget = embedded ? 64 * 1024 * 1024 : Infinity;
    let inFlightBytes = 0;
    let failure;
    for (const file of files) {
        // A single oversized file still needs to load. Wait for the other reads to finish first.
        while (!abort.signal.aborted && active.size && (active.size >= limit || inFlightBytes + file.bytes > byteBudget)) {
            await Promise.race(active);
        }
        if (abort.signal.aborted) break;
        inFlightBytes += file.bytes;
        const task = Promise.resolve().then(() => visit(file, abort.signal)).catch((error) => {
            if (!abort.signal.aborted) {
                failure = error;
                abort.abort();
            }
        }).finally(() => {
            active.delete(task);
            inFlightBytes -= file.bytes;
        });
        active.add(task);
    }
    await Promise.all(active);
    lifetime.removeEventListener('abort', cancel);
    if (abort.signal.aborted) throw failure ?? abort.signal.reason;
}

function assetError(error, file) {
    const detail = { url: urlFor(file.path), asset_path: file.path, expected_hash: file.blake3, ...error?.error_detail };
    return problem(error?.error_code ?? error?.code ?? 'AssetIntegrityMismatch', 'asset_preload', error?.message ?? String(error), detail);
}

function releaseUrl(urls, url) {
    if (urls.delete(url)) URL.revokeObjectURL(url);
}

async function binding(files, prefetched, urls, signal) {
    const js = prefetched.get(jsPath);
    const wasm = prefetched.get(wasmPath);
    prefetched.delete(jsPath);
    prefetched.delete(wasmPath);
    if (wasm.type?.split(';')[0].trim() !== 'application/wasm') {
        console.warn('[MEngine] Wasm MIME differs from application/wasm; using downloaded bytes.');
    }
    const moduleUrl = URL.createObjectURL(new Blob([js.bytes], { type: 'text/javascript' }));
    urls.add(moduleUrl);
    let player;
    try {
        player = await import(moduleUrl);
        signal.throwIfAborted();
        await player.default({ module_or_path: wasm.bytes });
        signal.throwIfAborted();
    } finally {
        releaseUrl(urls, moduleUrl);
    }
    for (const [path, file] of [[jsPath, js], [wasmPath, wasm]]) {
        const entry = files.get(path);
        try {
            if (player.verify_raw_blake3(file.bytes, entry.blake3) === false) throw new Error('BLAKE3 mismatch');
        } catch (error) { throw assetError(error, entry); }
    }
    return player;
}

function uint(name, fallback) {
    const value = params.get(name);
    if (value === null) return fallback;
    if (!/^\d+$/.test(value) || Number(value) > 0xffffffff) throw new Error('Invalid ' + name + ' parameter');
    return Number(value);
}

function bootOptions() {
    const width = uint('width', undefined);
    const height = uint('height', undefined);
    const pixelRatio = params.get('dpr');
    const dpr = pixelRatio === null ? (width && height ? 1 : undefined) : Number(pixelRatio);
    if ((width === undefined) !== (height === undefined) || width === 0 || height === 0
        || (dpr !== undefined && !(dpr >= 0.5 && dpr <= 4))) throw new Error('Invalid viewport dimensions or DPR');
    return {
        width, height, dpr,
        frames: uint('frames', undefined), scene: params.get('scene') ?? undefined,
        physics_read_replay: params.get('physics-read-replay') === '1',
        no_gpu_timestamps: params.get('no_gpu_timestamps') === '1', strict_gpu: params.get('strict_gpu') === '1',
        session_id: window.__MENGINE_LAUNCH_REPORT__.session_id,
    };
}

async function registerScripts(scripts, prefetched, urls, signal) {
    const targets = Object.create(null);
    if (scripts.length === 0) return targets;
    const entries = Object.create(null);
    for (const file of scripts) {
        signal.throwIfAborted();
        const { bytes } = prefetched.get(file.path);
        if (embedded) {
            const url = URL.createObjectURL(new Blob([bytes], { type: 'text/javascript' }));
            urls.add(url);
            entries['@mengine/' + file.path] = url;
            targets[file.path] = url;
        } else {
            const url = urlFor(file.path);
            const digest = new Uint8Array(await crypto.subtle.digest('SHA-384', bytes));
            entries[url] = 'sha384-' + btoa(String.fromCharCode(...digest));
            targets[file.path] = url;
        }
    }
    signal.throwIfAborted();
    // Chromium 113 locks import maps when the document begins any module load.
    // Register the full graph in this classic script before importing the Wasm bindings.
    const map = document.createElement('script');
    map.type = 'importmap';
    map.textContent = JSON.stringify(embedded ? { imports: entries } : { integrity: entries });
    document.head.append(map);
    return targets;
}

async function importScripts(scripts, targets, signal) {
    const modules = Object.create(null);
    for (const file of scripts) {
        signal.throwIfAborted();
        try {
            modules[file.path] = await import(targets[file.path]);
        } catch (error) {
            throw problem('ScriptInitFailed', 'scene_restore', String(error), {
                script_entry: file.path, script_stack: error.stack,
            });
        }
    }
    return modules;
}

async function preload(builder, selected, prefetched, total, bindingsBytes, lifetime) {
    let verified = bindingsBytes;
    host.progress(verified, total);
    await pool(selected, 8, async (file, signal) => {
        const { bytes } = prefetched.get(file.path) ?? await fetchFile(file, signal);
        prefetched.delete(file.path);
        if (signal.aborted) return;
        try {
            builder.stage_file(file.path, bytes, file.bytes, file.blake3);
        } catch (error) { throw assetError(error, file); }
        verified += bytes.length;
        host.progress(verified, total);
    }, lifetime);
}

function installOrientation(canvas, signal) {
    const mode = params.get('orientation');
    if (!mode || mode === 'auto') return;
    if (!/^(portrait|landscape)(-primary|-secondary)?$/.test(mode)) {
        console.warn('[MEngine] Ignoring unsupported orientation', mode);
        return;
    }
    const orientation = window.screen?.orientation;
    if (typeof orientation?.lock !== 'function') return;
    let locked = false;
    const release = () => {
        if (!locked) return;
        locked = false;
        try { orientation.unlock(); } catch { /* The browser may already have released it. */ }
    };
    signal.addEventListener('abort', release, { once: true });
    document.addEventListener('fullscreenchange', () => {
        if (!document.fullscreenElement) release();
    }, { signal });
    // A touch click carries transient user activation. Keep boot independent of browser policy.
    canvas.addEventListener('click', async () => {
        let entered = false;
        try {
            if (!document.fullscreenElement && document.fullscreenEnabled && document.documentElement.requestFullscreen) {
                await document.documentElement.requestFullscreen();
                entered = true;
            }
            if (signal.aborted) return;
            await orientation.lock(mode);
            locked = true;
            if (signal.aborted || (entered && !document.fullscreenElement)) release();
        } catch (error) {
            if (entered && document.fullscreenElement === document.documentElement) {
                try { await document.exitFullscreen(); } catch { /* The host controls fullscreen. */ }
            }
            if (!signal.aborted) console.warn('[MEngine] Orientation lock unavailable', error);
        }
    }, { once: true, signal });
}

async function boot() {
    let stage = 'preflight';
    let builder;
    const lifetime = new AbortController();
    const { signal } = lifetime;
    const urls = new Set();
    let stop;
    const dispose = () => {
        if (signal.aborted) return;
        lifetime.abort();
        for (const url of urls) releaseUrl(urls, url);
        embedded?.signal.removeEventListener('abort', dispose);
        removeEventListener('pagehide', onPageHide);
        stop?.();
        stop = undefined;
    };
    const onPageHide = ({ persisted }) => { if (!persisted) dispose(); };
    if (embedded?.signal.aborted) return;
    embedded?.signal.addEventListener('abort', dispose, { once: true });
    addEventListener('pagehide', onPageHide);
    const progress = (value) => { stage = value; host.publish({ boot_stage: stage }); };
    try {
        const options = bootOptions();
        progress('manifest_fetch');
        const { text, manifest, files } = await loadManifest();
        host.publish({
            engine_version: manifest.engine_version, build_id: manifest.build_id,
            project_name: manifest.project_name, startup_scene: manifest.startup_scene,
        });
        const extraPaths = new Set();
        if (options.scene !== undefined) {
            const scene = manifest.scenes.find(({ bundle_path, source_path }) => [bundle_path, source_path].includes(options.scene));
            if (!scene) {
                throw problem('AssetMissing', 'asset_preload', 'Scene is outside the package list', {
                    asset_path: options.scene, url: manifestUrl.href,
                });
            }
            host.publish({ startup_scene: scene.bundle_path });
            for (const suffix of ['', '.meta', '.environment.json', '.environment.rgba16f']) {
                extraPaths.add(scene.bundle_path + suffix);
            }
            for (const path of scene.preload ?? []) extraPaths.add(path);
        }

        progress('wasm_init');
        const selected = manifest.files.filter((file) => file.vfs && (file.required || extraPaths.has(file.path)));
        const scripts = selected.filter((file) => /\.m?js$/i.test(file.path))
            .sort((a, b) => (a.path > b.path) - (a.path < b.path));
        const bindings = [files.get(jsPath), files.get(wasmPath)];
        const prefetched = new Map();
        await pool([...bindings, ...scripts], 8, async (file, signal) => {
            prefetched.set(file.path, await fetchFile(file, signal));
        }, signal);
        const targets = await registerScripts(scripts, prefetched, urls, signal);
        const player = await binding(files, prefetched, urls, signal);
        signal.throwIfAborted();
        stop = player.stop_web_player;
        builder = new player.WebBundleBuilder(text);
        progress('asset_preload');
        const bindingsBytes = bindings.reduce((sum, file) => sum + file.bytes, 0);
        await preload(builder, selected, prefetched, bindingsBytes + selected.reduce((sum, file) => sum + file.bytes, 0), bindingsBytes, signal);
        progress('scene_restore');
        const modules = await importScripts(scripts, targets, signal);
        signal.throwIfAborted();
        progress('first_frame');
        const canvas = document.getElementById('me-canvas');
        const starting = player.boot_web_player(builder, modules, canvas, options);
        builder = undefined; // The Wasm entry takes ownership of the builder.
        const ready = await starting;
        signal.throwIfAborted();
        if (ready?.status !== 'Ready' || ready.boot_stage !== 'running' || !Number.isSafeInteger(ready.rendered_frames)
            || ready.rendered_frames < 1 || ready.session_id !== options.session_id || ready.build_id !== manifest.build_id) {
            throw new Error('Wasm returned no matching presentation receipt');
        }
        installOrientation(canvas, signal);
        host.publish(ready);

        let complete = 0;
        // Scene-local caches can be large. Only the selected scene needs them, even after startup.
        const sceneCaches = new Set(manifest.scenes.flatMap(scene => scene.preload ?? []));
        const deferred = manifest.files.filter((file) => file.vfs && !file.required && !extraPaths.has(file.path) && !sceneCaches.has(file.path));
        if (deferred.length) host.deferred(complete, deferred.length);
        void pool(deferred, 2, async (file, signal) => {
            try {
                const { bytes } = await fetchFile(file, signal);
                if (signal.aborted) return;
                player.verify_and_mount_deferred_file(file.path, bytes, file.bytes, file.blake3);
                host.deferred(++complete, deferred.length);
            } catch (error) {
                if (!signal.aborted) console.warn('[MEngine] Deferred asset ' + file.path, error);
            }
        }, signal).catch((error) => {
            if (!signal.aborted) console.warn('[MEngine] Deferred assets', error);
        });
    } catch (error) {
        // Free the incomplete mount only while it is owned by the browser host.
        const disposed = signal.aborted;
        dispose();
        builder?.free();
        if (disposed) return;
        const detail = { ...(error?.error_detail ?? { gpu_reason: String(error) }) };
        if (!detail.url && validPath(detail.asset_path)) detail.url = urlFor(detail.asset_path);
        host.publish({
            status: 'Failed', boot_stage: error?.boot_stage ?? stage,
            error_code: error?.error_code ?? error?.code ?? 'DeviceRequestFailed',
            message: error?.message ?? String(error), error_detail: detail,
            failed_asset: detail.asset_path ?? null, rendered_frames: 0,
        });
    }
}

void boot();
