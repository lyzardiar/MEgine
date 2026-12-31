function decodeHdr(bytes) {
    const blockBytes = 8192 * 8;
    if (!bytes.length || bytes.length % 8 !== 0) throw new Error('Invalid embedded HDR byte length');
    const scratch = new Uint8Array(Math.min(blockBytes, bytes.length));
    for (let start = 0; start < bytes.length; start += blockBytes) {
        const end = Math.min(start + blockBytes, bytes.length);
        const count = (end - start) / 8;
        scratch.set(bytes.subarray(start, end));
        for (let lane = 0; lane < 4; lane++) {
            const plane = lane * count * 2;
            let value = 0;
            for (let index = 0; index < count; index++) {
                value = (value + (scratch[plane + index] | (scratch[plane + count + index] << 8))) & 65535;
                const offset = start + index * 8 + lane * 2;
                bytes[offset] = value;
                bytes[offset + 1] = value >>> 8;
            }
        }
    }
}

async function read(path, signal, expectedBytes) {
    signal?.throwIfAborted();
    let entry = files.get(path);
    if (!entry) throw new Error('Missing embedded file ' + path);
    if (entry[0] === 'ref') {
        const source = entry[1];
        entry = typeof source === 'string' && files.get(source);
        if (!entry || entry[0] === 'ref' || [path, source].some(name => name.startsWith('pkg/') || name.endsWith('.mscene.bin'))
            || source.endsWith('.environment.rgba16f') !== path.endsWith('.environment.rgba16f')) {
            throw new Error('Invalid embedded file reference ' + path);
        }
    }
    const [codec, data] = entry;
    const hdr = codec === 'hdr-rgba16f-delta';
    if (hdr ? !path.endsWith('.environment.rgba16f') : codec !== true && codec !== false) throw new Error('Invalid embedded file codec ' + path);
    let bytes;
    if (Uint8Array.fromBase64) bytes = Uint8Array.fromBase64(data);
    else {
        const raw = atob(data);
        bytes = new Uint8Array(raw.length);
        for (let i = 0; i < raw.length; ++i) bytes[i] = raw.charCodeAt(i);
    }
    if (codec === false) return bytes;
    // Stream views of the decoded buffer without copying it into a Blob.
    let offset = 0;
    const source = new ReadableStream({
        pull(controller) {
            const end = Math.min(offset + 64 * 1024, bytes.length);
            controller.enqueue(bytes.subarray(offset, end));
            offset = end;
            if (offset === bytes.length) controller.close();
        },
    });
    const inflater = new DecompressionStream('gzip');
    // Read errors are reported by the inflater. Retain the pipe promise for cleanup.
    const piping = source.pipeTo(inflater.writable, { signal }).catch(() => {});
    const reader = inflater.readable.getReader();
    const invalidLength = (detail) => Object.assign(new RangeError('Embedded file length differs from the manifest'), detail);
    let raw;
    let written = 0;
    let done = false;
    try {
        while (true) {
            const entry = await reader.read();
            signal?.throwIfAborted();
            if (entry.done) { done = true; break; }
            const end = written + entry.value.length;
            if (end > expectedBytes) throw invalidLength({ actualBytesAtLeast: end });
            raw ??= new Uint8Array(expectedBytes);
            raw.set(entry.value, written);
            written = end;
        }
        if (written !== expectedBytes) throw invalidLength({ actualBytes: written });
    } finally {
        if (!done) await reader.cancel(signal?.reason).catch(() => {});
        reader.releaseLock();
        await piping;
        // Cancelling the inflater can settle the pipe before the source closes.
        if (!done) await source.cancel(signal?.reason).catch(() => {});
    }
    raw ??= new Uint8Array(0);
    if (hdr) decodeHdr(raw);
    return raw;
}

// Each mount owns its document, module graph, Wasm instance, input hooks and animation loop.
export function mount(container, options = {}) {
    if (container?.nodeType !== 1) throw new TypeError('mount requires a container element');
    const storageUrl = new URL(options.storageBase ?? import.meta.url, container.ownerDocument.baseURI);
    const storageBase = ['http:', 'https:'].includes(storageUrl.protocol) ? storageUrl.origin + storageUrl.pathname : undefined;
    const params = new URLSearchParams();
    for (const [key, value] of Object.entries(options)) {
        if (key !== 'storageBase' && value != null) params.set(key, typeof value === 'boolean' ? Number(value) : value);
    }
    const frame = container.ownerDocument.createElement('iframe');
    frame.title = 'MEngine Web Player';
    frame.style.cssText = 'display:block;width:100%;height:100%;border:0';
    frame.allowFullscreen = true;
    let resolve, reject;
    const ready = new Promise((ok, fail) => { resolve = ok; reject = fail; });
    let stopped = false;
    const lifetime = new AbortController();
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
            Object.defineProperty(child, '__MENGINE_SAVE_STORAGE_BASE__', { value: storageBase });
            child.__MENGINE_SINGLE__ = { manifest, read, params: params.toString(), protocol: location.protocol, signal: lifetime.signal };
            child.addEventListener('mengine:launch-report', function receive({ detail }) {
                if (detail !== child.__MENGINE_LAUNCH_REPORT__ || detail.status === 'Booting') return;
                child.removeEventListener('mengine:launch-report', receive);
                if (detail.status === 'Ready') resolve(detail);
                else reject(Object.assign(new Error(detail.message || detail.error_code), { report: detail }));
            });
            release();
            url = URL.createObjectURL(new Blob([runtime], { type: 'text/javascript' }));
            const script = doc.createElement('script');
            script.src = url;
            script.onload = () => {
                release();
                if (!child.__MENGINE_LAUNCH_REPORT__) reject(new Error('MEngine host did not start'));
            };
            script.onerror = () => {
                release();
                reject(new Error('MEngine host script failed to load. Check script-src for blob: support.'));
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
        lifetime.abort();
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
