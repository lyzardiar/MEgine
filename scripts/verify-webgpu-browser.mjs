const { mode, safari, budget } = document.body.dataset;
const slot = document.querySelector('main');
const statusLine = document.querySelector('#status');
const started = performance.now();
const settings = { width: 384, height: 216, dpr: 1, frames: 3, strict_gpu: true };
const extraFrames = 2;
const softwareName = /swiftshader|llvmpipe|lavapipe|software rasterizer|basic render driver|\bwarp\b/i;
const safariVersion = /\bVersion\/([\d.]+).*\bSafari\/\d/.exec(navigator.userAgent)?.[1];
const isSafari = Boolean(safariVersion) && !/\b(?:Chrome|Chromium|CriOS|Edg|EdgiOS|FxiOS|OPR)\//.test(navigator.userAgent);
const result = {
    schema: 1, status: 'failed', phase: 'preflight', safari: isSafari ? safariVersion : null,
    capabilities: { secureContext: isSecureContext, webgpu: typeof navigator.gpu?.requestAdapter === 'function' },
    visibility: { initial: document.visibilityState, everHidden: document.hidden }, errors: [],
};

function phase(name) {
    result.phase = name;
    statusLine.textContent = `WebGPU check: ${name}. Keep this tab in the foreground.`;
}

function text(value) {
    return String(value?.message ?? value ?? '').slice(0, 500);
}

function check(ok, message, code = 'CheckFailed') {
    if (!ok) throw Object.assign(new Error(message), { code });
}

function observeErrors(scope, label) {
    function record(type, detail) {
        if (result.errors.length < 16) result.errors.push({ label, type, detail: text(detail) });
    }
    scope.addEventListener('error', event => record('error', event.message || event.target?.tagName || 'Resource error'));
    scope.addEventListener('unhandledrejection', event => record('unhandledrejection', event.reason));
    scope.addEventListener('securitypolicyviolation', event => record('securitypolicyviolation', event.effectiveDirective));
}

async function bounded(promise, seconds) {
    const ms = Math.max(1, Math.min(seconds * 1000, Number(budget) - (performance.now() - started)));
    const label = result.phase;
    let timer;
    try {
        return await Promise.race([promise, new Promise((_, reject) => {
            timer = setTimeout(() => reject(Object.assign(new Error(`${label} timed out (${document.visibilityState})`), { code: 'Timeout' })), ms);
        })]);
    } finally {
        clearTimeout(timer);
    }
}

async function probe() {
    phase('adapter');
    let adapter;
    try {
        adapter = await bounded(navigator.gpu.requestAdapter(), 25);
    } catch (error) {
        if (error?.name !== 'NotSupportedError') throw error;
    }
    result.adapter = { available: Boolean(adapter) };
    check(adapter, 'No WebGPU adapter is available', 'NoWebGpuAdapter');
    const info = adapter.info;
    const fallback = info?.isFallbackAdapter ?? adapter.isFallbackAdapter;
    const software = fallback === true || softwareName.test(`${info?.vendor} ${info?.architecture} ${info?.device} ${info?.description}`);
    result.adapter.fallback = typeof fallback === 'boolean' ? fallback : null;
    result.adapter.software = software;
    check(!software, 'The WebGPU adapter is a software fallback', 'SoftwareAdapter');
}

function launchEvidence(report) {
    if (!report) return null;
    return {
        status: report.status, platform: report.platform, backend: report.backend, boot_stage: report.boot_stage,
        error_code: report.error_code, message: text(report.message), gpu_reason: text(report.error_detail?.gpu_reason),
        gpu_errors: Array.isArray(report.gpu_errors) ? report.gpu_errors.slice(0, 16).map(text) : null,
        gpu_error_count: report.gpu_errors?.length, target_size: report.target_size, dpr: report.dpr,
        rendered_frames: report.rendered_frames, fixed_steps: report.fixed_steps, fallback: report.adapter_info?.is_fallback_adapter,
    };
}

function verifyReport(report) {
    check(report?.status === 'Ready' && report.platform === 'webgpu' && report.backend === 'BrowserWebGpu'
        && report.boot_stage === 'running' && report.error_code === null, 'Expected a running BrowserWebGpu player');
    check(Array.isArray(report.gpu_errors) && report.gpu_errors.length === 0, 'Missing GPU diagnostics or reported GPU errors');
    const info = report.adapter_info;
    const software = info?.is_fallback_adapter === true || softwareName.test(`${info?.name} ${info?.description}`);
    check(!software, 'The player selected a software WebGPU adapter', 'SoftwareAdapter');
    check(info?.is_fallback_adapter === false, 'Missing player adapter classification');
    check(report.target_size?.[0] === settings.width && report.target_size?.[1] === settings.height
        && report.dpr === settings.dpr, 'Unexpected render target size or DPR');
}

async function verifyMount(mount, name, previous) {
    phase(`${name}:ready`);
    const state = result.cases[name] = {};
    const handle = mount(slot, settings);
    const frame = handle.frame;
    let succeeded = false;
    try {
        state.freshFrame = frame instanceof HTMLIFrameElement && slot.contains(frame) && frame !== previous?.frame;
        check(state.freshFrame, 'The player did not attach a new iframe');
        frame.addEventListener('load', () => observeErrors(frame.contentWindow, name), { once: true });
        const ready = await bounded(handle.ready, 35);
        state.ready = launchEvidence(ready);
        verifyReport(ready);
        state.freshSession = typeof ready.session_id === 'string' && !!ready.session_id && ready.session_id !== previous?.session;
        check(state.freshSession, 'Missing or reused launch session');
        const canvas = frame.contentDocument?.querySelector('canvas');
        state.canvasSize = canvas ? [canvas.width, canvas.height] : null;
        check(canvas?.width === settings.width && canvas?.height === settings.height, 'Unexpected canvas dimensions');
        check(ready.rendered_frames === 1 && ready.fixed_steps === settings.frames, 'Unexpected initial frame or fixed step count');

        phase(`${name}:advance`);
        const child = frame.contentWindow;
        const advanced = await bounded(child.__MENGINE_ADVANCE_FRAMES__(extraFrames), 12);
        state.advance = launchEvidence(advanced);
        verifyReport(advanced);
        check(advanced.session_id === ready.session_id && advanced.rendered_frames === ready.rendered_frames + extraFrames
            && advanced.fixed_steps === ready.fixed_steps + extraFrames, 'The same session did not advance both frames');

        phase(`${name}:readback`);
        const { width, height, rgba8 } = await bounded(child.__MENGINE_CAPTURE_RGBA8__(), 12);
        let differentPixels = 0;
        for (let i = 0; i < rgba8.length; i += 4) {
            if (rgba8[i] !== rgba8[0] || rgba8[i + 1] !== rgba8[1] || rgba8[i + 2] !== rgba8[2]) differentPixels++;
        }
        state.readback = { width, height, bytes: rgba8.length, differentPixels };
        check(width === settings.width && height === settings.height && rgba8.length === width * height * 4 && differentPixels > 0,
            'Expected the full GPU readback with nonuniform scene colors');
        const final = await bounded(child.__MENGINE_ADVANCE_FRAMES__(0), 8);
        state.afterReadback = launchEvidence(final);
        verifyReport(final);
        check(final.session_id === ready.session_id && final.rendered_frames === advanced.rendered_frames
            && final.fixed_steps === advanced.fixed_steps, 'Readback changed the session or frame counters');
        succeeded = true;
        return { frame, session: ready.session_id };
    } catch (error) {
        state.failureReport = launchEvidence(error?.report ?? frame?.contentWindow?.__MENGINE_LAUNCH_REPORT__);
        throw error;
    } finally {
        if (succeeded) phase(`${name}:destroy`);
        handle.destroy();
        handle.destroy();
        state.destroyed = !frame?.isConnected && !frame?.contentWindow && slot.querySelectorAll('iframe').length === 0;
        if (succeeded) check(state.destroyed, 'Destroy did not detach the iframe and release its browsing context');
    }
}

async function run() {
    document.addEventListener('visibilitychange', () => { result.visibility.everHidden ||= document.hidden; });
    observeErrors(window, 'page');
    try {
        check(safari !== '1' || isSafari, 'The browser did not identify itself as Safari', 'WrongBrowser');
        check(result.capabilities.secureContext, 'The loopback page is not a secure context', 'InsecureContext');
        check(result.capabilities.webgpu, 'navigator.gpu.requestAdapter is unavailable', 'WebGpuUnsupported');
        if (mode === 'bundle') {
            phase('load_bundle');
            result.cases = {};
            const { mount } = await bounded(import('./game.js'), 30);
            check(typeof mount === 'function', 'The bundle did not export mount');
            const first = await verifyMount(mount, 'first');
            await verifyMount(mount, 'remount', first);
        } else {
            await probe();
        }
        check(result.errors.length === 0, 'Browser errors were reported');
        phase('complete');
        result.status = 'passed';
    } catch (error) {
        const code = error?.report?.error_code ?? error?.code ?? 'BrowserError';
        result.failure = { code, message: text(error) };
        if (['WebGpuUnsupported', 'NoWebGpuAdapter', 'SoftwareAdapter'].includes(code)) result.status = 'unsupported';
        if (code === 'Timeout') result.status = 'timeout';
    }
    result.visibility.final = document.visibilityState;
    result.elapsedMs = Math.round(performance.now() - started);
    try {
        const response = await fetch('./result', {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(result), credentials: 'omit',
        });
        check(response.status === 204, `Server returned HTTP ${response.status}`);
        statusLine.textContent = `WebGPU check ${result.status}. ${result.failure?.message ?? 'Result recorded.'} You can close this tab.`;
    } catch (error) {
        statusLine.textContent = `WebGPU check ${result.status}. Could not deliver result: ${text(error)}`;
    }
}

run();
