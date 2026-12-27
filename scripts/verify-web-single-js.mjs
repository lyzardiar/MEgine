import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdir, mkdtemp, readFile, realpath, rm, stat, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const artifacts = fileURLToPath(new URL("../tmp/docs-artifacts/", import.meta.url));
const { positionals: [input, ...extra], values } = parseArgs({
    options: { out: { type: "string" }, "require-module-probe": { type: "boolean" }, "scrollbar-probe": { type: "boolean" } },
    allowPositionals: true,
});
assert(input && !extra.length, "Usage: node scripts/verify-web-single-js.mjs <file.js> [--out <evidence-directory>] [--require-module-probe] [--scrollbar-probe]");
const output = resolve(values.out ?? join(artifacts, "web-single-js", randomUUID()));
const options = { width: 640, height: 360, dpr: 1, frames: 3 };
const peerOptions = { ...options, width: 320, height: 180, frames: 2 };
const resizedTarget = [480, 270];
const scrollbarPoints = { top: [272, 60], middle: [272, 140], end: [272, 200], contentMarker: [110, 110] };
const sampleFrames = 120;
const moduleProbeExpected = "static-cycle-dynamic-ok";
const missingScene = `assets/__me_web_single_js_${randomUUID()}.scene`;
const html = `<!doctype html>
<html lang="en"><meta charset="utf-8"><title>MEngine single JS smoke test</title>
<link rel="icon" href="data:,"><style>
body{margin:0;overflow:hidden}
#game{width:${options.width}px;height:${options.height}px}
#peer{position:absolute;top:0;left:0;width:${peerOptions.width}px;height:${peerOptions.height}px}
#peer:empty{pointer-events:none}
</style>
<main id="game"></main><div id="peer"></div>
<script type="module">
import { mount } from './game.js';
const slots = Object.fromEntries(['game', 'peer'].map(id => [id, { container: document.getElementById(id) }]));
function destroy(slot) {
    const { frame } = slot.handle;
    slot.previous = frame;
    slot.handle.destroy();
    slot.handle.destroy();
    return !frame.isConnected && !frame.contentWindow && !slot.container.querySelector('iframe');
}
globalThis.smoke = { mount, slots, destroy };
</script></html>`;
const countBrowserReads = `(() => {
    let limitsReads = 0, canvasRectReads = 0;
    const gpu = globalThis.GPUDevice?.prototype;
    const limits = gpu && Object.getOwnPropertyDescriptor(gpu, 'limits');
    const canvas = globalThis.HTMLCanvasElement?.prototype;
    const rect = Object.getOwnPropertyDescriptor(Element.prototype, 'getBoundingClientRect');
    if (!limits?.get || !limits.configurable || !canvas || !rect?.value) return;
    Object.defineProperty(gpu, 'limits', { ...limits, get() {
        limitsReads++;
        return Reflect.apply(limits.get, this, []);
    } });
    Object.defineProperty(canvas, 'getBoundingClientRect', { ...rect, value: function() {
        if (this.id === 'me-canvas') canvasRectReads++;
        return Reflect.apply(rect.value, this, []);
    } });
    Object.defineProperty(globalThis, '__meSmokeBrowserReads', { value: () => ({ limitsReads, canvasRectReads }) });
})()`;

function inside(root, path) {
    const fromRoot = relative(root, path);
    return fromRoot && !isAbsolute(fromRoot) && fromRoot.split(/[\\/]/, 1)[0] !== "..";
}

assert(inside(artifacts, output), "--out must be below tmp/docs-artifacts");
await mkdir(artifacts, { recursive: true });
const evidenceRoot = await realpath(artifacts);
let evidenceParent = evidenceRoot;
for (const segment of relative(artifacts, dirname(output)).split(sep).filter(Boolean)) {
    const directory = join(evidenceParent, segment);
    await mkdir(directory, { recursive: true });
    evidenceParent = await realpath(directory);
    assert(inside(evidenceRoot, evidenceParent), "Evidence parent resolves outside tmp/docs-artifacts");
}
await mkdir(output);
const receipt = { status: "failed", exit: 1, options, cases: {}, requests: { html: 0, js: 0, unexpectedLocal: 0, blockedExternal: 0, interceptionErrors: 0 } };

async function browserPath() {
    const installRoots = [process.env.ProgramFiles, process.env["ProgramFiles(x86)"], process.env.LOCALAPPDATA].filter(Boolean);
    const installs = ["Google/Chrome/Application/chrome.exe", "Microsoft/Edge/Application/msedge.exe"];
    const binaries = process.platform === "win32" ? ["chrome.exe", "msedge.exe", "chromium.exe"] : ["chrome", "google-chrome", "chromium", "chromium-browser", "msedge"];
    const known = installRoots.flatMap(root => installs.map(name => join(root, name)));
    const onPath = (process.env.PATH ?? "").split(process.platform === "win32" ? ";" : ":").filter(isAbsolute)
        .flatMap(dir => binaries.map(name => join(dir, name)));
    const results = await Promise.all([...known, ...onPath].map(async candidate => (await stat(candidate).catch(() => null))?.isFile() ? candidate : null));
    const browser = results.find(Boolean);
    assert(browser, "Chrome, Chromium or Edge was not found");
    return browser;
}

async function until(read, message, timeout = 15000) {
    const end = Date.now() + timeout;
    do {
        const value = await read();
        if (value) return value;
        await delay(75);
    } while (Date.now() < end);
    throw new Error(message);
}

async function pageSocket(profile, processExited) {
    return until(async () => {
        assert(!processExited(), "Chromium exited before DevTools became available");
        const [port] = (await readFile(join(profile, "DevToolsActivePort"), "utf8").catch(() => "")).split(/\r?\n/);
        if (!/^\d{1,5}$/.test(port)) return;
        const endpoint = `127.0.0.1:${port}`;
        const response = await fetch(`http://${endpoint}/json/list`, { signal: AbortSignal.timeout(2000) }).catch(() => null);
        if (!response?.ok) return;
        const targets = await response.json().catch(() => []);
        const url = targets.find(target => target.type === "page" && target.url === "about:blank")?.webSocketDebuggerUrl;
        if (typeof url === "string" && url.startsWith(`ws://${endpoint}/devtools/page/`)) return url;
    }, "Chromium did not expose a loopback DevTools page");
}

async function connect(url, onEvent) {
    const socket = new WebSocket(url);
    const pending = new Map();
    const disconnected = () => {
        for (const { finish } of pending.values()) finish(new Error("DevTools connection closed"));
    };
    socket.addEventListener("close", disconnected);
    socket.addEventListener("error", disconnected);
    try {
        await until(() => socket.readyState !== WebSocket.CONNECTING, "DevTools WebSocket handshake timed out", 5000);
        assert.equal(socket.readyState, WebSocket.OPEN, "DevTools WebSocket did not open");
    } catch (error) {
        socket.close();
        throw error;
    }
    let serial = 0;
    socket.addEventListener("message", ({ data }) => {
        const { id, result, error, method, params } = JSON.parse(data);
        const request = pending.get(id);
        if (request) request.finish(error ? Object.assign(new Error(`DevTools ${request.method} failed (${error.code})`), { code: error.code }) : null, result);
        if (method) onEvent(method, params);
    });
    return {
        close: () => socket.close(),
        call(method, params = {}, timeout = 10000) {
            return new Promise((done, fail) => {
                assert.equal(socket.readyState, WebSocket.OPEN, "DevTools connection is unavailable");
                const id = ++serial;
                const timer = setTimeout(() => finish(new Error(`DevTools ${method} timed out`)), timeout);
                function finish(error, result) {
                    clearTimeout(timer);
                    pending.delete(id);
                    if (error) fail(error);
                    else done(result);
                }
                pending.set(id, { finish, method });
                try {
                    socket.send(JSON.stringify({ id, method, params }));
                } catch {
                    finish(new Error(`DevTools ${method} could not be sent`));
                }
            });
        },
    };
}

async function evaluate(cdp, expression, timeout) {
    const reply = await cdp.call("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }, timeout);
    assert(!reply.exceptionDetails, "Browser JavaScript evaluation failed");
    return reply.result.value;
}

async function startCase(cdp, name, settings) {
    const state = await evaluate(cdp, `(async () => {
        const { mount, slots } = globalThis.smoke;
        const slot = slots[${JSON.stringify(name)}];
        const { container, previous } = slot;
        const start = performance.now();
        const handle = mount(container, ${JSON.stringify(settings)});
        slot.handle = handle;
        const frameOk = handle.frame instanceof HTMLIFrameElement && container.contains(handle.frame);
        const newFrame = handle.frame !== previous;
        const promiseOk = typeof handle.ready?.then === 'function';
        const toEvidence = report => report && ({
            schema_version: report.schema_version, status: report.status, backend: report.backend, platform: report.platform,
            boot_stage: report.boot_stage, target_size: report.target_size, canvas_size_css: report.canvas_size_css,
            dpr: report.dpr, rendered_frames: report.rendered_frames, fixed_steps: report.fixed_steps,
            viewport_locked: report.viewport_locked, boot_ms: report.boot_ms,
            error_code: report.error_code, missing_scene_matches: report.failed_asset === ${JSON.stringify(missingScene)},
            fallback_adapter: report.adapter_info?.is_fallback_adapter, gpu_error_count: report.gpu_errors?.length,
            diagnostic: report.status === 'Failed' ? [report.message, report.error_detail?.gpu_reason] : undefined,
        });
        let report, rejected = false;
        try { report = await handle.ready; }
        catch (error) { rejected = true; report = error?.report; }
        const mountToReadyMs = performance.now() - start;
        const session = report?.session_id;
        const sessionPresent = typeof session === 'string' && session.length > 0;
        const newSession = session !== slot.session;
        slot.session = session;
        const canvas = handle.frame.contentDocument?.querySelector('canvas');
        return { frameOk, newFrame, promiseOk, sessionPresent, newSession, rejected, mountToReadyMs, report: toEvidence(report),
            frameSize: [handle.frame.clientWidth, handle.frame.clientHeight],
            canvasSize: canvas ? [canvas.width, canvas.height] : null };
    })()`, 60000);
    if (state.report?.diagnostic) {
        state.report.diagnostic = [...new Set(state.report.diagnostic.filter(value => typeof value === "string"))]
            .map(value => value.replace(/[a-z]+:\/\/[^\s"'<>]+/gi, "[URL]").replace(/[a-z]:\\[^\s"'<>]+/gi, "[path]").slice(0, 2400));
        for (const diagnostic of state.report.diagnostic) {
            const error = /Error while parsing WGSL:\s*:(\d+):(\d+)\s+error:\s*([^\r\n]+)/i.exec(diagnostic);
            if (!error) continue;
            const [, line, column, message] = error;
            const label = /ShaderModuleDescriptor\s+"+([^"\r\n]+)/.exec(diagnostic)?.[1];
            state.report.wgslError = { line: Number(line), column: Number(column), message, label };
            break;
        }
    }
    return state;
}

function checkReady(state, settings = options, locked = true) {
    assert(state.frameOk && state.promiseOk && state.newFrame, "mount() did not attach a new iframe with a ready promise");
    assert(!state.rejected && state.report?.status === "Ready", `Expected Ready, received ${state.report?.status ?? "no report"} (${state.report?.error_code ?? "no code"} at ${state.report?.boot_stage ?? "unknown stage"})`);
    const report = state.report;
    assert(state.sessionPresent && state.newSession, "Launch session is missing or was reused");
    assert.equal(report.schema_version, 1);
    assert.equal(report.platform, "webgpu");
    assert.equal(report.backend, "BrowserWebGpu");
    assert.equal(report.boot_stage, "running");
    assert.equal(report.error_code, null);
    assert.equal(typeof report.fallback_adapter, "boolean", "WebGPU adapter receipt is missing");
    assert.equal(report.gpu_error_count, 0);
    const size = [settings.width, settings.height];
    for (const actual of [report.target_size, report.canvas_size_css, state.frameSize, state.canvasSize]) assert.deepEqual(actual, size);
    assert.equal(report.dpr, settings.dpr);
    assert.equal(report.viewport_locked, locked);
    assert.equal(report.rendered_frames, 1);
    assert.equal(report.fixed_steps, settings.frames);
}

async function destroyCase(cdp, name) {
    const clean = await evaluate(cdp, `globalThis.smoke.destroy(globalThis.smoke.slots[${JSON.stringify(name)}])`);
    assert.equal(clean, true, "destroy() did not detach the iframe or could not be called twice");
}

async function advance(cdp, name, frames, renderedBefore, stepsBefore) {
    const state = await evaluate(cdp, `(async () => {
        const slot = globalThis.smoke.slots[${JSON.stringify(name)}];
        const { frame } = slot.handle;
        const child = frame.contentWindow;
        const count = child.__meSmokeBrowserReads;
        const before = count?.();
        const start = child.performance.now();
        const report = await child.__MENGINE_ADVANCE_FRAMES__(${frames});
        const elapsedMs = child.performance.now() - start;
        const after = count?.();
        return {
            connected: frame.isConnected, sessionMatches: report.session_id === slot.session,
            status: report.status, backend: report.backend, rendered: report.rendered_frames,
            steps: report.fixed_steps, gpuErrors: report.gpu_errors.length, elapsedMs,
            limitsBefore: before?.limitsReads, limitsAfter: after?.limitsReads,
            canvasRectBefore: before?.canvasRectReads, canvasRectAfter: after?.canvasRectReads,
        };
    })()`, 60000);
    assert(state.connected && state.sessionMatches, "Frame advance used a detached iframe or another launch session");
    assert.equal(state.status, "Ready");
    assert.equal(state.backend, "BrowserWebGpu");
    assert.equal(state.gpuErrors, 0);
    assert.equal(state.rendered, renderedBefore + frames);
    assert.equal(state.steps, stepsBefore + frames);
    assert(Number.isFinite(state.elapsedMs) && state.elapsedMs >= 0, "Frame advance timing was unavailable");
    for (const [before, after] of [[state.limitsBefore, state.limitsAfter], [state.canvasRectBefore, state.canvasRectAfter]]) {
        assert(Number.isSafeInteger(before) && before >= 0 && Number.isSafeInteger(after) && after >= before, "A browser read counter was unavailable or regressed");
    }
    return { frames, ...state, limitsDelta: state.limitsAfter - state.limitsBefore, canvasRectDelta: state.canvasRectAfter - state.canvasRectBefore };
}

async function readback(cdp, points = {}) {
    const result = await evaluate(cdp, `(async () => {
        const child = globalThis.smoke.slots.game.handle.frame.contentWindow;
        const { width, height, rgba8 } = await child.__MENGINE_CAPTURE_RGBA8__();
        const hash = new Uint8Array(await child.crypto.subtle.digest('SHA-256', rgba8));
        const sha256 = Array.from(hash, byte => byte.toString(16).padStart(2, '0')).join('');
        const pixels = Object.fromEntries(Object.entries(${JSON.stringify(points)}).map(([name, [x, y]]) => {
            const index = (y * width + x) * 4;
            return [name, Array.from(rgba8.subarray(index, index + 4))];
        }));
        return { width, height, bytes: rgba8.byteLength, sha256, pixels, nonzero: rgba8.some(byte => byte !== 0) };
    })()`, 60000);
    assert.deepEqual([result.width, result.height, result.bytes], [options.width, options.height, options.width * options.height * 4]);
    assert(/^[a-f0-9]{64}$/.test(result.sha256), "WebGPU RGBA readback did not produce a SHA-256 digest");
    return result;
}

async function scrollbarProbe(cdp, remount, evidence) {
    const targetsCanvas = await evaluate(cdp, `(() => {
        const slot = globalThis.smoke.slots.game;
        const { frame } = slot.handle;
        const child = frame.contentDocument;
        const canvas = child.getElementById('me-canvas');
        slot.events = [];
        for (const type of ['pointerdown', 'pointerup', 'pointermove']) {
            canvas.addEventListener(type, event => { if (event.isTrusted) slot.events.push(event.type); }, { capture: true });
        }
        return Object.values(${JSON.stringify(scrollbarPoints)}).every(([x, y]) =>
            document.elementFromPoint(x, y) === frame && child.elementFromPoint(x, y) === canvas);
    })()`);
    assert.equal(targetsCanvas, true, "The scrollbar fixture coordinates do not hit the player canvas");
    const mouse = (type, [x, y], fields) => cdp.call("Input.dispatchMouseEvent", { type, x, y, pointerType: "mouse", ...fields });
    const press = { button: "left", buttons: 1, clickCount: 1 };
    const release = { button: "left", buttons: 0, clickCount: 1 };
    let rendered = remount.report.rendered_frames;
    let steps = remount.report.fixed_steps;
    const tick = async () => {
        const report = await advance(cdp, "game", 1, rendered, steps);
        rendered = report.rendered;
        steps = report.steps;
    };
    await mouse("mouseMoved", scrollbarPoints.middle);
    await mouse("mousePressed", scrollbarPoints.middle, press);
    await mouse("mouseReleased", scrollbarPoints.middle, release);
    await tick();
    evidence.clicked = await readback(cdp, scrollbarPoints);
    await mouse("mousePressed", scrollbarPoints.middle, press);
    await tick();
    await mouse("mouseMoved", scrollbarPoints.end, { button: "left", buttons: 1 });
    await tick();
    await mouse("mouseReleased", scrollbarPoints.end, release);
    await tick();
    evidence.dragged = await readback(cdp, scrollbarPoints);
    evidence.trustedEvents = await evaluate(cdp, "globalThis.smoke.slots.game.events");
    const before = remount.firstFrameRgba.pixels;
    const clicked = evidence.clicked.pixels;
    const dragged = evidence.dragged.pixels;
    const track = before.middle;
    const handle = before.top;
    assert.notDeepEqual(track, handle, "The fixture had no visible scrollbar handle");
    assert.deepEqual([clicked.top, clicked.middle, clicked.end], [track, handle, track], "Track click did not move the scrollbar handle");
    assert.notDeepEqual(clicked.contentMarker, before.contentMarker, "Track click did not scroll the content marker");
    assert.deepEqual([dragged.middle, dragged.end], [track, handle], "Dragging the handle did not scroll to the expected position");
    for (const type of ["pointerdown", "pointerup"]) assert.equal(evidence.trustedEvents.filter(event => event === type).length, 2);
    assert(evidence.trustedEvents.includes("pointermove"), "Chromium did not deliver a trusted pointer move");
}

async function waitForResizedFrame(cdp, afterFrame) {
    return until(async () => {
        const state = await evaluate(cdp, `(async () => {
            const slot = globalThis.smoke.slots.game;
            const report = await slot.handle.frame.contentWindow.__MENGINE_ADVANCE_FRAMES__(0);
            return { rendered: report.rendered_frames, targetSize: report.target_size, cssSize: report.canvas_size_css,
                sessionMatches: report.session_id === slot.session, status: report.status, viewportLocked: report.viewport_locked };
        })()`);
        assert(state.sessionMatches && state.status === "Ready" && state.viewportLocked === false, "Responsive mount lost its unlocked launch session");
        if (state.rendered > afterFrame && resizedTarget.every((value, index) => state.targetSize[index] === value && state.cssSize[index] === value)) return state;
    }, "Responsive mount did not render the resized viewport");
}

async function moduleProbe(cdp) {
    return evaluate(cdp, `(async () => {
        const child = globalThis.smoke.slots.game.handle.frame.contentWindow;
        if (typeof child.__ME_MODULE_PROBE__ !== 'function') return { present: false };
        try { return { present: true, matched: await child.__ME_MODULE_PROBE__() === ${JSON.stringify(moduleProbeExpected)} }; }
        catch { return { present: true, matched: false, rejected: true }; }
    })()`, 15000);
}

async function abortCase(cdp) {
    return evaluate(cdp, `(async () => {
        const { mount, slots, destroy } = globalThis.smoke;
        const slot = slots.game;
        slot.handle = mount(slot.container, ${JSON.stringify(options)});
        const attached = slot.container.contains(slot.handle.frame);
        const result = slot.handle.ready.then(() => false, error => error?.name === 'AbortError');
        const destroyed = destroy(slot);
        return { attached, destroyed, abortError: await result };
    })()`);
}

let server, profile, browser, browserExit, exited = false, cdp;
try {
    assert(/\.m?js$/i.test(input), "The input must be a .js or .mjs module");
    const payload = await readFile(input).catch(error => { throw new Error(`Cannot read the JS module (${error.code})`); });
    assert(payload.length, "The JS module is empty");
    receipt.bundle = { bytes: payload.length, sha256: createHash("sha256").update(payload).digest("hex") };
    const executable = await browserPath();
    profile = await mkdtemp(join(await realpath(output), "profile-"));
    server = createServer((request, response) => {
        response.setHeader("Cache-Control", "no-store");
        if (request.method === "GET" && request.url === "/") {
            receipt.requests.html++;
            response.writeHead(200, { "Content-Type": "text/html; charset=utf-8" }).end(html);
        } else if (request.method === "GET" && request.url === "/game.js") {
            receipt.requests.js++;
            response.writeHead(200, { "Content-Type": "text/javascript; charset=utf-8", "Content-Length": payload.length }).end(payload);
        } else {
            receipt.requests.unexpectedLocal++;
            response.writeHead(404).end();
        }
    });
    const listening = once(server, "listening");
    server.listen(0, "127.0.0.1");
    await listening;
    const origin = `http://127.0.0.1:${server.address().port}`;
    browser = spawn(executable, ["--headless=new", `--user-data-dir=${profile}`, "--remote-debugging-address=127.0.0.1",
        "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-background-networking",
        "--disable-component-update", "--disable-sync", "--no-proxy-server", "--mute-audio", "--enable-unsafe-webgpu",
        "--ignore-gpu-blocklist", "about:blank"], { stdio: "ignore", windowsHide: true });
    browserExit = new Promise(done => {
        const finish = () => { exited = true; done(true); };
        browser.once("error", finish);
        browser.once("exit", finish);
    });
    cdp = await connect(await pageSocket(profile, () => exited), (method, params) => {
        if (method !== "Fetch.requestPaused") return;
        const { requestId, request } = params;
        const local = request.url.startsWith(origin + "/");
        if (!local) receipt.requests.blockedExternal++;
        void (local ? cdp.call("Fetch.continueRequest", { requestId }) : cdp.call("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" }))
            .catch(() => { receipt.requests.interceptionErrors++; });
    });
    receipt.browser = (await cdp.call("Browser.getVersion")).product;
    await cdp.call("Page.enable");
    await cdp.call("Page.addScriptToEvaluateOnNewDocument", { source: countBrowserReads });
    await cdp.call("Fetch.enable", { patterns: [{ urlPattern: "http://*" }, { urlPattern: "https://*" }] });
    await cdp.call("Emulation.setDeviceMetricsOverride", { width: options.width, height: options.height, deviceScaleFactor: options.dpr, mobile: false });
    const navigation = await cdp.call("Page.navigate", { url: origin + "/" });
    assert(!navigation.errorText, "Chromium could not load the loopback fixture");
    await until(async () => {
        try {
            return await evaluate(cdp, `typeof globalThis.smoke?.mount === 'function'`);
        } catch (error) {
            if (error.code !== -32000) throw error;
        }
    }, "The test page could not import mount() from the single JS module");
    const first = receipt.cases.first = await startCase(cdp, "game", options);
    checkReady(first);
    const { data } = await cdp.call("Page.captureScreenshot", { format: "png", fromSurface: true });
    const screenshot = Buffer.from(data, "base64");
    assert(screenshot.length > 24 && screenshot.subarray(0, 8).equals(Buffer.from("89504e470d0a1a0a", "hex")), "Chromium did not capture a PNG");
    assert.deepEqual([screenshot.readUInt32BE(16), screenshot.readUInt32BE(20)], [options.width, options.height]);
    await writeFile(join(output, "first-frame.png"), screenshot);
    first.screenshot = "first-frame.png";
    first.limitsSample = await advance(cdp, "game", sampleFrames, first.report.rendered_frames, first.report.fixed_steps);
    first.moduleProbe = await moduleProbe(cdp);
    if (values["require-module-probe"]) assert(first.moduleProbe.present, "Project did not register __ME_MODULE_PROBE__");
    if (first.moduleProbe.present) assert(first.moduleProbe.matched, "The static, cyclic and dynamic module probe failed");

    const peer = receipt.cases.peer = await startCase(cdp, "peer", peerOptions);
    checkReady(peer, peerOptions);
    peer.isolated = await evaluate(cdp, `(() => {
        const { game, peer } = globalThis.smoke.slots;
        const a = game.handle.frame;
        const b = peer.handle.frame;
        return a.isConnected && b.isConnected && a !== b && a.contentWindow !== b.contentWindow
            && a.contentDocument !== b.contentDocument && game.session !== peer.session;
    })()`);
    assert.equal(peer.isolated, true, "The two mounted players did not have separate documents and launch sessions");
    peer.concurrentAdvance = await advance(cdp, "peer", 2, peer.report.rendered_frames, peer.report.fixed_steps);
    first.whilePeerAdvances = await advance(cdp, "game", 0, first.limitsSample.rendered, first.limitsSample.steps);
    await destroyCase(cdp, "game");
    first.destroyed = true;
    peer.advanceAfterFirstDestroyed = await advance(cdp, "peer", 3, peer.concurrentAdvance.rendered, peer.concurrentAdvance.steps);
    await destroyCase(cdp, "peer");
    peer.destroyed = true;

    const remount = receipt.cases.remount = await startCase(cdp, "game", options);
    checkReady(remount);
    remount.firstFrameRgba = await readback(cdp, values["scrollbar-probe"] ? scrollbarPoints : undefined);
    if (values["scrollbar-probe"]) await scrollbarProbe(cdp, remount, remount.scrollbar = {});
    await destroyCase(cdp, "game");
    remount.destroyed = true;

    const invalid = receipt.cases.invalidScene = await startCase(cdp, "game", { ...options, scene: missingScene });
    assert(invalid.frameOk && invalid.promiseOk && invalid.rejected && invalid.report?.status === "Failed", "An unknown scene did not reject ready with a Failed report");
    assert.equal(invalid.report.error_code, "AssetMissing");
    assert.equal(invalid.report.boot_stage, "asset_preload");
    assert.equal(invalid.report.rendered_frames, 0);
    assert.equal(invalid.report.missing_scene_matches, true);
    await destroyCase(cdp, "game");
    invalid.destroyed = true;
    const aborted = receipt.cases.aborted = await abortCase(cdp);
    assert(aborted.attached && aborted.destroyed && aborted.abortError, "Destroying a new mount did not detach it and reject ready with AbortError");
    const responsive = receipt.cases.responsive = await startCase(cdp, "game", {});
    checkReady(responsive, { ...options, frames: 0 }, false);
    await evaluate(cdp, `void Object.assign(globalThis.smoke.slots.game.container.style, {
        width: '${resizedTarget[0]}px', height: '${resizedTarget[1]}px',
    })`);
    responsive.resized = await waitForResizedFrame(cdp, responsive.report.rendered_frames);
    responsive.continues = await waitForResizedFrame(cdp, responsive.resized.rendered);
    await destroyCase(cdp, "game");
    responsive.destroyed = true;
    await delay(200);
    receipt.status = "passed";
} catch (error) {
    receipt.error = error.message;
} finally {
    const cleanup = receipt.cleanup = { browserClosed: !browser, serverClosed: !server, profileRemoved: !profile };
    if (cdp) {
        await cdp.call("Browser.close", {}, 1500).catch(() => {});
        cdp.close();
    }
    if (browser) {
        if (!await Promise.race([browserExit, delay(3000, false, { ref: false })])) {
            if (process.platform === "win32") {
                const kill = spawn("taskkill.exe", ["/PID", String(browser.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
                await Promise.race([once(kill, "exit").catch(() => {}), delay(3000, null, { ref: false })]);
            } else {
                browser.kill("SIGKILL");
            }
            await Promise.race([browserExit, delay(3000, false, { ref: false })]);
        }
        cleanup.browserClosed = exited;
    }
    if (server) {
        await new Promise(done => {
            server.close(() => done());
            server.closeAllConnections();
        });
        cleanup.serverClosed = !server.listening;
    }
    if (profile && cleanup.browserClosed) {
        const root = await realpath(output);
        const path = await realpath(profile).catch(() => null);
        if (path && inside(root, path) && basename(path).startsWith("profile-")) {
            await rm(path, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }).catch(() => {});
        }
        cleanup.profileRemoved = !await stat(profile).then(() => true, error => error.code !== "ENOENT");
    }
    if (!Object.values(cleanup).every(Boolean)) {
        receipt.status = "failed";
        receipt.error ??= "Browser, server or profile cleanup failed";
    }
    const { html, js, unexpectedLocal, blockedExternal, interceptionErrors } = receipt.requests;
    if (receipt.status === "passed" && (html !== 1 || js !== 1 || unexpectedLocal || blockedExternal || interceptionErrors)) {
        receipt.status = "failed";
        receipt.error = "Only the fixture HTML and single JS should require HTTP";
    }
    receipt.exit = Number(receipt.status !== "passed");
    await writeFile(join(output, "receipt.json"), JSON.stringify(receipt, null, 2) + "\n");
}

console.log(`Web single JS smoke: ${receipt.status}${receipt.error ? ` (${receipt.error})` : ""}`);
console.log(join(output, "receipt.json"));
process.exitCode = receipt.exit;
