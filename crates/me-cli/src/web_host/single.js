async function read(path) {
    const entry = files.get(path);
    if (!entry) throw new Error('Missing embedded file ' + path);
    const [compressed, data] = entry;
    let bytes;
    if (Uint8Array.fromBase64) bytes = Uint8Array.fromBase64(data);
    else {
        const raw = atob(data);
        bytes = new Uint8Array(raw.length);
        for (let i = 0; i < raw.length; ++i) bytes[i] = raw.charCodeAt(i);
    }
    if (!compressed) return bytes;
    // Stream views of the decoded buffer without copying it into a Blob.
    let offset = 0;
    const stream = new ReadableStream({
        pull(controller) {
            const end = Math.min(offset + 64 * 1024, bytes.length);
            controller.enqueue(bytes.subarray(offset, end));
            offset = end;
            if (offset === bytes.length) controller.close();
        },
    }).pipeThrough(new DecompressionStream('gzip'));
    return new Uint8Array(await new Response(stream).arrayBuffer());
}

// Each mount owns its document, module graph, Wasm instance, input hooks and animation loop.
export function mount(container, options = {}) {
    if (container?.nodeType !== 1) throw new TypeError('mount requires a container element');
    const params = new URLSearchParams();
    for (const [key, value] of Object.entries(options)) {
        if (value != null) params.set(key, typeof value === 'boolean' ? Number(value) : value);
    }
    const frame = container.ownerDocument.createElement('iframe');
    frame.title = 'MEngine Web Player';
    frame.style.cssText = 'display:block;width:100%;height:100%;border:0';
    frame.allowFullscreen = true;
    let resolve, reject;
    const ready = new Promise((ok, fail) => { resolve = ok; reject = fail; });
    let stopped = false;
    let url;
    function release() {
        if (url) URL.revokeObjectURL(url);
        url = undefined;
    }
    function start() {
        if (stopped) return;
        try {
            const child = frame.contentWindow;
            const doc = frame.contentDocument;
            if (doc?.URL !== 'about:srcdoc') throw new Error('MEngine requires a same-origin srcdoc frame');
            child.__MENGINE_SINGLE__ = { manifest, read, params: params.toString(), protocol: location.protocol };
            child.addEventListener('mengine:launch-report', function receive({ detail }) {
                if (detail !== child.__MENGINE_LAUNCH_REPORT__ || detail.status === 'Booting') return;
                child.removeEventListener('mengine:launch-report', receive);
                if (detail.status === 'Ready') resolve(detail);
                else reject(Object.assign(new Error(detail.message || detail.error_code), { report: detail }));
            });
            release();
            url = URL.createObjectURL(new Blob([runtime], { type: 'text/javascript' }));
            const script = doc.createElement('script');
            script.type = 'module';
            script.src = url;
            script.onload = () => {
                release();
                if (!child.__MENGINE_LAUNCH_REPORT__) reject(new Error('MEngine host did not start'));
            };
            script.onerror = () => {
                release();
                reject(new Error('MEngine host module failed to load. Check script-src for blob: support.'));
            };
            doc.body.append(script);
        } catch (error) {
            release();
            reject(error);
        }
    }
    function destroy() {
        if (stopped) return;
        stopped = true;
        frame.removeEventListener('load', start);
        frame.remove();
        release();
        reject(new DOMException('MEngine mount was destroyed', 'AbortError'));
    }
    frame.addEventListener('load', start);
    frame.srcdoc = html;
    container.append(frame);
    return { frame, ready, destroy };
}
