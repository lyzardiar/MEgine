import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { createMemoryFs } from './memory-fs.mjs';

const maxLine = 256 * 1024;
const maxReply = 1024 * 1024;
const operationTimeout = 120_000;

function fail(code) {
    return new BridgeError(code);
}

class BridgeError extends Error {
    constructor(code) {
        super(code);
        this.code = code;
    }
}

function requestMessage(value) {
    if (value?.op === 'models') return { op: 'models' };
    if (value?.op !== 'chat' || !Array.isArray(value.messages) || !value.messages.length || value.messages.length > 128) throw fail('request');
    if (value.model !== undefined && (typeof value.model !== 'string' || !value.model || value.model.length > 256)) throw fail('model');
    const messages = value.messages.map((message, index) => {
        const role = message?.role;
        if (role !== 'user' && role !== 'assistant' && (role !== 'system' || index !== 0)) throw fail('request');
        if (typeof message.content !== 'string' || !message.content.trim()) throw fail('request');
        return { role, content: message.content };
    });
    const system = messages[0].role === 'system' ? messages.shift().content : undefined;
    if (messages[0]?.role !== 'user' || messages.at(-1)?.role !== 'user') throw fail('request');
    const prompt = messages.length === 1 ? messages[0].content :
        'The following JSON contains the explicit conversation. Continue by answering the final user message.\n' + JSON.stringify(messages);
    return { op: 'chat', model: value.model, system, prompt };
}

function readRequests(input, receive, stop) {
    const decoder = new TextDecoder('utf-8', { fatal: true });
    let pending = Buffer.alloc(0);

    function onData(chunk) {
        const bytes = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
        let start = 0;
        try {
            while (start < bytes.length) {
                const newline = bytes.indexOf(10, start);
                const end = newline < 0 ? bytes.length : newline;
                const part = bytes.subarray(start, end);
                if (pending.length + part.length > maxLine) throw fail('request');
                pending = Buffer.concat([pending, part]);
                if (newline < 0) return;
                const value = JSON.parse(decoder.decode(pending));
                pending = Buffer.alloc(0);
                if (!receive(value)) return;
                start = newline + 1;
            }
        } catch (error) {
            stop(error instanceof BridgeError ? error.code : 'request');
        }
    }

    const cancel = () => stop('cancel');
    input.on('data', onData);
    input.once('end', cancel);
    input.once('close', cancel);
    input.once('error', cancel);
    if (input.readableEnded || input.destroyed) cancel();
    return () => {
        input.pause();
        input.off('data', onData);
        input.off('end', cancel);
        input.off('close', cancel);
        input.off('error', cancel);
    };
}

function childEnvironment() {
    const env = { COPILOT_TELEMETRY_DISABLED: 'true' };
    for (const key of ['PATH', 'PATHEXT', 'HOME', 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA', 'COPILOT_HOME', 'GH_CONFIG_DIR', 'SystemRoot', 'SYSTEMDRIVE', 'WINDIR', 'ComSpec', 'TEMP', 'TMP', 'TMPDIR', 'LANG', 'XDG_CONFIG_HOME', 'XDG_RUNTIME_DIR', 'DBUS_SESSION_BUS_ADDRESS']) {
        const value = process.env[key];
        if (value !== undefined) env[key] = value;
    }
    return env;
}

function sessionOptions(request, cwd, provider) {
    return {
        model: request.model,
        ...(request.system === undefined ? {} : { systemMessage: { mode: 'append', content: request.system } }),
        workingDirectory: cwd,
        availableTools: [],
        excludedTools: ['builtin:*', 'mcp:*', 'custom:*'],
        includedBuiltinAgents: [],
        enableConfigDiscovery: false,
        skipCustomInstructions: true,
        enableOnDemandInstructionDiscovery: false,
        enableFileHooks: false,
        enableHostGitOperations: false,
        enableSkills: false,
        enableSessionStore: false,
        enableSessionTelemetry: false,
        enableFileChangeTracking: false,
        enableCitations: false,
        infiniteSessions: { enabled: false },
        memory: { enabled: false },
        skipEmbeddingRetrieval: true,
        embeddingCacheStorage: 'in-memory',
        permissionMode: 'manual',
        onPermissionRequest: () => ({ kind: 'reject' }),
        createSessionFsProvider: () => provider,
        streaming: true,
    };
}

function bounded(task, milliseconds) {
    let timer;
    const timeout = new Promise(resolve => {
        timer = setTimeout(() => resolve(false), milliseconds);
    });
    const attempt = Promise.resolve().then(task).then(() => true, () => false);
    return Promise.race([attempt, timeout]).finally(() => clearTimeout(timer));
}

export async function runBridge({ input, emit, importSdk = () => import('@github/copilot-sdk'), timeoutMs = operationTimeout }) {
    let client;
    let session;
    let unsubscribe, unsubscribeMessages;
    let stopped;
    let phase = 'setup';
    let finishStop;
    let acceptRequest;
    let received = false;
    const stopSignal = new Promise(resolve => { finishStop = resolve; });
    const requestSignal = new Promise(resolve => { acceptRequest = resolve; });
    const stop = code => {
        if (stopped !== undefined) return;
        stopped = code;
        finishStop(null);
    };
    const active = () => {
        if (stopped !== undefined) throw fail(stopped);
    };
    const detach = readRequests(input, value => {
        if (received) {
            stop(value?.op === 'cancel' ? 'cancel' : 'request');
            return false;
        }
        const request = requestMessage(value);
        received = true;
        acceptRequest(request);
        return true;
    }, stop);
    const timer = setTimeout(() => stop('timeout'), timeoutMs);

    async function execute(request) {
        const sdk = await importSdk();
        active();
        const cwd = process.cwd();
        const conventions = process.platform === 'win32' ? 'windows' : 'posix';
        const sessionStatePath = path.join(cwd, '.megine-copilot-session');
        client = new sdk.CopilotClient({
            mode: 'empty',
            useLoggedInUser: true,
            workingDirectory: cwd,
            env: childEnvironment(),
            logLevel: 'none',
            sessionFs: {
                initialCwd: cwd,
                sessionStatePath,
                conventions,
                capabilities: { sqlite: false, binary: false, readFileRange: false },
            },
        });
        await client.start();
        active();

        phase = 'auth';
        const auth = await client.getAuthStatus();
        active();
        if (!auth?.isAuthenticated || !['user', 'gh-cli'].includes(auth.authType)) throw fail('auth');

        phase = 'request';
        if (request.model !== undefined || request.op === 'models') {
            const catalog = await client.listModels();
            active();
            const models = catalog.filter(model => model.policy?.state !== 'disabled' && typeof model.id === 'string' && typeof model.name === 'string' && model.id && model.name)
                .map(({ id, name }) => ({ id, name }));
            if (request.op === 'models') return { type: 'models', models };
            if (!models.some(model => model.id === request.model)) throw fail('model');
        }

        const provider = createMemoryFs(cwd, conventions);
        session = await client.createSession(sessionOptions(request, cwd, provider));
        active();
        phase = 'blocked';
        await session.rpc.tools.initializeAndValidate();
        active();
        const [{ tools }, { sources }] = await Promise.all([
            session.rpc.tools.getCurrentMetadata(),
            session.rpc.instructions.getSources(),
        ]);
        active();
        if (!Array.isArray(tools) || tools.length || !Array.isArray(sources) || sources.length) throw fail('blocked');

        phase = 'request';
        // The SDK returns one authoritative event even when a reply spans reasoning boundaries.
        // Keep only root text and grouping keys, never reasoning or tool metadata.
        const chunks = [];
        let recorded = 0;
        unsubscribeMessages = session.on('assistant.message', event => {
            const data = event?.data;
            if (stopped !== undefined || event?.agentId || !(data?.chunkCount > 1)) return;
            const { apiCallId, originatingMessageId, chunkCount, chunkIndex, content } = data;
            if (typeof content !== 'string' || chunks.length >= 512 || (recorded += Buffer.byteLength(content)) > maxReply) {
                stop('request');
                return;
            }
            chunks.push({ apiCallId, originatingMessageId, chunkCount, chunkIndex, content });
        });
        let streamed = 0;
        unsubscribe = session.on('assistant.message_delta', event => {
            const text = event?.data?.deltaContent;
            if (stopped !== undefined || event?.agentId || typeof text !== 'string' || !text) return;
            streamed += Buffer.byteLength(text);
            if (streamed > maxReply) {
                stop('request');
                return;
            }
            emit({ type: 'delta', text });
        });
        const result = await session.sendAndWait({ prompt: request.prompt, agentMode: 'interactive' }, timeoutMs + 1000);
        active();
        const data = result?.data;
        let text = data?.content;
        if (data?.chunkCount > 1) {
            const group = chunks.filter(c => c.apiCallId === data.apiCallId && c.originatingMessageId === data.originatingMessageId)
                .sort((a, b) => a.chunkIndex - b.chunkIndex);
            if (group.length !== data.chunkCount || group.some((c, i) => c.chunkIndex !== i || c.chunkCount !== group.length)
                || group[data.chunkIndex]?.content !== text) throw fail('request');
            text = group.map(c => c.content).join('');
        }
        if (typeof text !== 'string' || Buffer.byteLength(text) > maxReply) throw fail('request');
        return { type: 'text', text };
    }

    try {
        const request = await Promise.race([requestSignal, stopSignal]);
        if (request && stopped === undefined) {
            const response = await Promise.race([execute(request), stopSignal]);
            if (response && stopped === undefined) emit(response);
        }
        if (stopped !== undefined && stopped !== 'cancel') emit({ type: 'error', code: stopped });
    } catch (error) {
        if (stopped !== 'cancel') emit({ type: 'error', code: stopped ?? (error instanceof BridgeError ? error.code : phase) });
    } finally {
        clearTimeout(timer);
        detach();
        unsubscribe?.();
        unsubscribeMessages?.();
        if (session && stopped !== undefined) await bounded(() => session.abort(), 1000);
        if (client) {
            const clean = stopped === undefined && await bounded(async () => {
                if (session) await session.disconnect();
                const errors = await client.stop();
                if (errors?.length) throw fail('setup');
            }, 2000);
            if (!clean) await bounded(() => client.forceStop(), 2000);
        }
    }
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
    for (const key of ['COPILOT_GITHUB_TOKEN', 'GH_TOKEN', 'GITHUB_TOKEN', 'COPILOT_CLI_PATH', 'NODE_DEBUG']) delete process.env[key];
    await runBridge({
        input: process.stdin,
        emit: value => process.stdout.write(JSON.stringify(value) + '\n'),
    });
    await new Promise(resolve => process.stdout.write('', resolve));
    process.exit(0);
}
