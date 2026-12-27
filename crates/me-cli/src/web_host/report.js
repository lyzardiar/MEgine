(() => {
    const element = (id) => document.getElementById(id);
    const eventName = 'mengine:launch-report';
    const reportName = '__MENGINE_LAUNCH_REPORT__';
    const steps = {
        preflight: [5, '正在检测浏览器 WebGPU 环境'],
        manifest_fetch: [12, '正在读取构建清单'],
        wasm_init: [25, '正在初始化 Wasm 运行时'],
        asset_preload: [40, '正在预加载关键资产'],
        gpu_init: [38, '正在连接 WebGPU 设备'],
        scene_restore: [92, '正在恢复启动场景与脚本'],
        first_frame: [98, '正在提交首帧'],
    };
    const errors = {
        FileProtocolUnsupported: ['无法直接打开 Web 包', '请在包目录运行 python -m http.server 8080，再访问 http://127.0.0.1:8080/。'],
        InsecureContext: ['页面未使用安全上下文', '请通过 HTTPS、localhost 或 127.0.0.1 访问。'],
        WebGpuUnsupported: ['当前浏览器不支持 WebGPU', '请使用启用了 WebGPU 的 Chrome、Edge 或 Safari。'],
        NoWebGpuAdapter: ['未找到 WebGPU 适配器', '请检查显卡驱动和浏览器 GPU 设置。'],
        DeviceRequestFailed: ['WebGPU 运行时初始化失败', '请检查诊断详情并重新加载。'],
        ManifestFetchFailed: ['构建清单加载失败', '请检查静态服务目录和构建清单版本。'],
        AssetMissing: ['关键运行资产缺失', '请将完整构建包部署到同一目录。'],
        AssetIntegrityMismatch: ['资产完整性校验未通过', '请核对部署包和缓存中的文件版本。'],
        SceneLoadFailed: ['启动场景恢复失败', '请检查场景并重新运行 me-cli build。'],
        ScriptInitFailed: ['游戏脚本初始化失败', '请查看脚本路径和调用栈。'],
        WebGpuDeviceLost: ['WebGPU 设备连接已断开', '请重新加载页面恢复。'],
    };
    const embedded = window.__MENGINE_SINGLE__;
    delete window.__MENGINE_SINGLE__;
    const params = new URLSearchParams(embedded?.params ?? location.search);
    let hudVisible = params.get('hud') === '1';
    let current;
    let loaded = 0;
    let total = 0;
    let deferred = '';
    const initial = {
        schema_version: 1, role: 'Player', platform: 'webgpu', backend: 'None',
        session_id: globalThis.crypto?.randomUUID?.() ?? String(Date.now()),
        status: 'Booting', boot_stage: 'preflight', engine_version: '', build_id: '', project_name: '',
        startup_scene: '', adapter_info: null, surface_format: null, render_format: null,
        canvas_size_css: [0, 0], target_size: [0, 0], dpr: 1, viewport_locked: false,
        rendered_frames: 0, fixed_steps: 0, ui_click_count: 0, boot_ms: null, error_code: null,
        message: null, failed_asset: null, error_detail: null, gpu_errors: [],
    };

    function freeze(value) {
        if (value && typeof value === 'object' && !Object.isFrozen(value)) {
            for (const child of Object.values(value)) freeze(child);
            Object.freeze(value);
        }
        return value;
    }

    function updateHud() {
        const hud = element('me-hud');
        hud.hidden = !hudVisible || current.status !== 'Ready';
        const [width, height] = current.target_size;
        hud.textContent = [current.backend, width + ' × ' + height, 'DPR ' + current.dpr, deferred].filter(Boolean).join(' · ');
    }

    function render(report) {
        element('me-boot-overlay').hidden = report.status !== 'Booting';
        const error = element('me-error-overlay');
        error.hidden = report.status !== 'Failed';
        if (report.status === 'Booting') {
            const [base, label] = steps[report.boot_stage] ?? steps.preflight;
            const percent = report.boot_stage === 'asset_preload' && total > 0 ? 40 + Math.floor(45 * Math.min(loaded / total, 1)) : base;
            element('me-boot-stage-label').textContent = label;
            element('me-boot-pct').textContent = percent + '%';
            element('me-boot-bar').setAttribute('aria-valuenow', percent);
            element('me-boot-fill').style.width = percent + '%';
            element('me-boot-bytes-label').textContent = report.boot_stage === 'asset_preload'
                ? (loaded / 1048576).toFixed(2) + ' / ' + (total / 1048576).toFixed(2) + ' MiB · BLAKE3 verified' : '';
        } else if (report.status === 'Failed') {
            const [title, guide] = errors[report.error_code] ?? errors.DeviceRequestFailed;
            error.dataset.errorCode = report.error_code;
            error.dataset.bootStage = report.boot_stage;
            element('me-ime-proxy').value = '';
            element('me-error-title').textContent = title;
            element('me-error-guide').textContent = guide;
            element('me-error-detail-box').textContent = JSON.stringify({
                code: report.error_code, stage: report.boot_stage, message: report.message, ...report.error_detail,
            }, null, 2);
            element('me-error-reload-btn').focus();
        }
        updateHud();
    }

    function publish(update) {
        current = freeze({ ...initial, ...current, ...update });
        render(current);
        dispatchEvent(new CustomEvent(eventName, { detail: current }));
        if (current.status === 'Ready') console.info('[MENGINE_WEB_REPORT] ' + JSON.stringify(current));
        if (current.status === 'Failed') console.error('[MENGINE_WEB_REPORT] ' + JSON.stringify(current));
    }

    Object.defineProperty(window, reportName, { get: () => current });
    // The runtime emits its own terminal event if the device is lost after startup.
    addEventListener(eventName, ({ detail }) => {
        if (detail?.status === 'Failed' && current.status === 'Ready' && detail.session_id === current.session_id) {
            current = freeze(detail);
            render(current);
        }
    });
    Object.defineProperty(window, '__MENGINE_WEB_HOST__', { configurable: true, value: Object.freeze({
        publish, embedded,
        progress(verified, bytes) { loaded = verified; total = bytes; render(current); },
        deferred(complete, count) { deferred = 'Deferred: ' + complete + '/' + count; updateHud(); },
    }) });

    element('me-error-reload-btn').addEventListener('click', () => location.reload());
    element('me-error-copy-btn').addEventListener('click', async (event) => {
        const button = event.currentTarget;
        try {
            await navigator.clipboard.writeText(JSON.stringify(current));
            button.textContent = '已复制';
        } catch {
            const diagnostic = document.createElement('textarea');
            diagnostic.value = JSON.stringify(current);
            diagnostic.readOnly = true;
            element('me-error-detail-box').replaceChildren(diagnostic);
            diagnostic.select();
            button.textContent = '请按 Ctrl/Cmd+C 复制';
        }
    });
    addEventListener('keydown', (event) => {
        if (event.key === 'F3' && current.status === 'Ready') {
            event.preventDefault();
            hudVisible = !hudVisible;
            updateHud();
        }
    });

    publish(initial);
    const code = (embedded?.protocol ?? location.protocol) === 'file:' ? 'FileProtocolUnsupported'
        : !window.isSecureContext ? 'InsecureContext' : !navigator.gpu ? 'WebGpuUnsupported' : null;
    if (code) {
        publish({ status: 'Failed', error_code: code, message: errors[code][0], error_detail: { url: location.href } });
        return;
    }
    if (embedded) return;
    const script = document.createElement('script');
    script.type = 'module';
    script.src = './mengine-web-host.js';
    script.addEventListener('error', () => publish({
        status: 'Failed', boot_stage: 'wasm_init', error_code: 'DeviceRequestFailed',
        message: '无法加载浏览器宿主模块', error_detail: { gpu_reason: 'Host module load failed', url: script.src },
    }));
    document.body.append(script);
})();
