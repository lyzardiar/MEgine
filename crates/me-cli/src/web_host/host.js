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
    return typeof path === 'string' && !/[\\:\x00-\x1f\x7f]/.test(path)
        && path.split('/').every((part) => part && part !== '.' && part !== '..');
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
    try {
        if (embedded) {
            bytes = await embedded.read(file.path);
            if (file.path === wasmPath) type = 'application/wasm';
        } else {
            const response = await fetch(url, { signal, cache: 'no-cache', redirect: 'error' });
            detail.http_status = response.status;
            if (!response.ok) throw new Error('HTTP ' + response.status);
            bytes = new Uint8Array(await response.arrayBuffer());
            type = response.headers.get('Content-Type');
        }
    } catch (error) {
        throw problem('AssetMissing', 'asset_preload', String(error), detail);
    }
    if (bytes.length !== file.bytes) {
        throw problem('AssetIntegrityMismatch', 'asset_preload', 'Byte length differs for ' + file.path, {
            ...detail, expected_hash: file.blake3, actual_hash: 'length:' + bytes.length,
            expected_bytes: file.bytes, actual_bytes: bytes.length,
        });
    }
    return { bytes, type };
}

async function pool(files, limit, visit) {
    const abort = new AbortController();
    let next = 0;
    let failure;
    await Promise.all(Array.from({ length: Math.min(limit, files.length) }, async () => {
        while (!abort.signal.aborted && next < files.length) {
            const file = files[next++];
            try {
                await visit(file, abort.signal);
            } catch (error) {
                if (!abort.signal.aborted) {
                    failure = error;
                    abort.abort();
                }
            }
        }
    }));
    if (abort.signal.aborted) throw failure;
}

function assetError(error, file) {
    const detail = { url: urlFor(file.path), asset_path: file.path, expected_hash: file.blake3, ...error?.error_detail };
    return problem(error?.error_code ?? error?.code ?? 'AssetIntegrityMismatch', 'asset_preload', error?.message ?? String(error), detail);
}

async function binding(files) {
    const abort = new AbortController();
    try {
        const [js, wasm] = await Promise.all([
            fetchFile(files.get(jsPath), abort.signal), fetchFile(files.get(wasmPath), abort.signal),
        ]);
        if (wasm.type?.split(';')[0].trim() !== 'application/wasm') {
            console.warn('[MEngine] Wasm MIME differs from application/wasm; using downloaded bytes.');
        }
        const moduleUrl = URL.createObjectURL(new Blob([js.bytes], { type: 'text/javascript' }));
        let player;
        try {
            player = await import(moduleUrl);
            await player.default({ module_or_path: wasm.bytes });
        } finally {
            URL.revokeObjectURL(moduleUrl);
        }
        for (const [path, file] of [[jsPath, js], [wasmPath, wasm]]) {
            const entry = files.get(path);
            try {
                if (player.verify_raw_blake3(file.bytes, entry.blake3) === false) throw new Error('BLAKE3 mismatch');
            } catch (error) { throw assetError(error, entry); }
        }
        return player;
    } finally {
        abort.abort();
    }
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

async function prelink(scripts) {
    if (scripts.length === 0) return Object.create(null);
    // Register the complete graph before importing its first member, including cyclic and lazy imports.
    // Blob module URLs stay valid for the lifetime of the embedded document.
    const imports = embedded && Object.fromEntries(scripts.map(({ file, bytes }) => [
        '@mengine/' + file.path, URL.createObjectURL(new Blob([bytes], { type: 'text/javascript' })),
    ]));
    const integrity = !embedded && Object.fromEntries(scripts.map(({ file, integrity }) => [urlFor(file.path), integrity]));
    const map = document.createElement('script');
    map.type = 'importmap';
    map.textContent = JSON.stringify(embedded ? { imports } : { integrity });
    document.head.append(map);
    const modules = Object.create(null);
    for (const { file } of scripts) {
        try {
            modules[file.path] = await import(embedded ? imports['@mengine/' + file.path] : urlFor(file.path));
        } catch (error) {
            throw problem('ScriptInitFailed', 'scene_restore', String(error), {
                script_entry: file.path, script_stack: error.stack,
            });
        }
    }
    return modules;
}

async function preload(player, builder, selected, total, bindingsBytes) {
    let verified = bindingsBytes;
    const scripts = [];
    host.progress(verified, total);
    await pool(selected, 8, async (file, signal) => {
        const { bytes } = await fetchFile(file, signal);
        if (signal.aborted) return;
        try {
            builder.stage_file(file.path, bytes, file.bytes, file.blake3);
        } catch (error) { throw assetError(error, file); }
        if (/\.m?js$/i.test(file.path)) {
            if (embedded) scripts.push({ file, bytes });
            else {
                const digest = new Uint8Array(await crypto.subtle.digest('SHA-384', bytes));
                scripts.push({ file, integrity: 'sha384-' + btoa(String.fromCharCode(...digest)) });
            }
        }
        verified += bytes.length;
        host.progress(verified, total);
    });
    return scripts.sort((a, b) => (a.file.path > b.file.path) - (a.file.path < b.file.path));
}

async function boot() {
    let stage = 'preflight';
    let builder;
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
        }

        progress('wasm_init');
        const player = await binding(files);
        builder = new player.WebBundleBuilder(text);
        progress('asset_preload');
        const selected = manifest.files.filter((file) => file.vfs && (file.required || extraPaths.has(file.path)));
        const bindingsBytes = files.get(jsPath).bytes + files.get(wasmPath).bytes;
        const scripts = await preload(player, builder, selected, bindingsBytes + selected.reduce((sum, file) => sum + file.bytes, 0), bindingsBytes);
        progress('scene_restore');
        const modules = await prelink(scripts);
        progress('first_frame');
        const canvas = document.getElementById('me-canvas');
        const starting = player.boot_web_player(builder, modules, canvas, options);
        builder = undefined; // The Wasm entry takes ownership of the builder.
        const ready = await starting;
        if (ready?.status !== 'Ready' || ready.boot_stage !== 'running' || !Number.isSafeInteger(ready.rendered_frames)
            || ready.rendered_frames < 1 || ready.session_id !== options.session_id || ready.build_id !== manifest.build_id) {
            throw new Error('Wasm returned no matching presentation receipt');
        }
        host.publish(ready);

        let complete = 0;
        const deferred = manifest.files.filter((file) => file.vfs && !file.required && !extraPaths.has(file.path));
        if (deferred.length) host.deferred(complete, deferred.length);
        void pool(deferred, 2, async (file, signal) => {
            try {
                const { bytes } = await fetchFile(file, signal);
                player.verify_and_mount_deferred_file(file.path, bytes, file.bytes, file.blake3);
                host.deferred(++complete, deferred.length);
            } catch (error) {
                console.warn('[MEngine] Deferred asset ' + file.path, error);
            }
        });
    } catch (error) {
        // Free the incomplete mount only while it is owned by the browser host.
        builder?.free();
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
