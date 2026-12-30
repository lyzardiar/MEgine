import assert from 'node:assert/strict';
import { PassThrough } from 'node:stream';
import test from 'node:test';
import { runBridge } from './bridge.mjs';
import { createMemoryFs } from './memory-fs.mjs';

const login = { isAuthenticated: true, authType: 'user' };
const question = { op: 'chat', messages: [{ role: 'user', content: 'Explain Ω' }] };

function fixture(overrides = {}) {
    const input = new PassThrough();
    const output = [];
    const calls = [];
    let delta, message;
    let resolveStarted;
    const started = new Promise(resolve => { resolveStarted = resolve; });
    const session = {
        rpc: {
            tools: {
                initializeAndValidate: async () => {},
                getCurrentMetadata: async () => ({ tools: overrides.tools ?? [] }),
            },
            instructions: { getSources: async () => ({ sources: overrides.sources ?? [] }) },
        },
        on(name, handler) {
            if (name === 'assistant.message') { message = handler; return () => {}; }
            assert.equal(name, 'assistant.message_delta');
            delta = handler;
            return () => calls.push('unsubscribe');
        },
        async sendAndWait(options) {
            calls.push(['send', options]);
            resolveStarted();
            if (overrides.pending) return new Promise(() => {});
            delta({ data: { deltaContent: '✓' } });
            delta({ agentId: 'child', data: { deltaContent: 'ignored' } });
            if (overrides.parts) {
                for (const event of overrides.parts) message(event);
                return overrides.parts.at(-1);
            }
            return { data: { content: '✓ all' } };
        },
        async disconnect() { calls.push('disconnect'); },
        async abort() { calls.push('abort'); },
    };

    class CopilotClient {
        constructor(options) { calls.push(['client', options]); }
        async start() {
            if (overrides.startError) throw new Error('private raw error');
        }
        async getAuthStatus() { return overrides.auth ?? login; }
        async listModels() { return [{ id: 'm1', name: 'Model 1', extra: 'internal' }, { id: 'disabled', name: 'Disabled', policy: { state: 'disabled' } }]; }
        async createSession(options) {
            calls.push(['session', options]);
            return session;
        }
        async stop() { calls.push('stop'); }
        async forceStop() { calls.push('forceStop'); }
    }

    const done = runBridge({
        input, emit: value => output.push(value), importSdk: async () => ({ CopilotClient }),
        timeoutMs: overrides.timeoutMs ?? 1000,
    });

    return { input, output, calls, started, done, write: value => input.write(JSON.stringify(value) + '\n') };
}

test('chat sends just the explicit text and emits delta plus one final result', async () => {
    const f = fixture();
    const bytes = Buffer.from(JSON.stringify(question) + '\r\n');
    f.input.write(bytes.subarray(0, bytes.length - 6));
    f.input.write(bytes.subarray(bytes.length - 6));
    await f.done;
    assert.deepEqual(f.output, [{ type: 'delta', text: '✓' }, { type: 'text', text: '✓ all' }]);
    const client = f.calls.find(call => call[0] === 'client')[1];
    assert.equal(client.mode, 'empty');
    assert.equal(client.useLoggedInUser, true);
    assert.deepEqual(client.sessionFs.capabilities, { sqlite: false, binary: false, readFileRange: false });
    for (const key of ['GH_TOKEN', 'GITHUB_TOKEN', 'COPILOT_GITHUB_TOKEN']) assert.equal(Object.hasOwn(client.env, key), false);
    const session = f.calls.find(call => call[0] === 'session')[1];
    assert.deepEqual(session.availableTools, []);
    assert.equal(session.enableConfigDiscovery, false);
    assert.equal(session.skipCustomInstructions, true);
    assert.equal(session.enableSessionStore, false);
    assert.deepEqual(session.onPermissionRequest(), { kind: 'reject' });
    assert.equal(typeof session.createSessionFsProvider().appendFile, 'function');
    assert.deepEqual(f.calls.find(call => call[0] === 'send')[1], { prompt: question.messages[0].content, agentMode: 'interactive' });
    assert.deepEqual(f.calls.slice(-3), ['unsubscribe', 'disconnect', 'stop']);
});

test('joins only complete root message chunks from the final request', async () => {
    const first = { data: { content: 'Hello ', apiCallId: 'a', originatingMessageId: 'm', chunkIndex: 0, chunkCount: 2 } };
    const last = { data: { ...first.data, content: 'world', chunkIndex: 1 } };
    const other = { data: { ...first.data, apiCallId: 'b' } };
    for (const [parts, terminal] of [
        [[first, { ...first, agentId: 'child' }, other, last], { type: 'text', text: 'Hello world' }],
        [[other, last], { type: 'error', code: 'request' }],
        [[first, first, last], { type: 'error', code: 'request' }],
    ]) {
        const f = fixture({ parts });
        f.write(question);
        await f.done;
        assert.deepEqual(f.output.at(-1), terminal);
    }
});

test('uses the fixed system message and includes only explicit role-tagged history', async () => {
    const f = fixture();
    f.write({
        op: 'chat', model: 'm1', messages: [
            { role: 'system', content: 'Return one line.' },
            { role: 'user', content: 'Original' },
            { role: 'assistant', content: 'Answer' },
            { role: 'user', content: 'Continue' },
        ],
    });
    await f.done;
    const session = f.calls.find(call => call[0] === 'session')[1];
    assert.deepEqual(session.systemMessage, { mode: 'append', content: 'Return one line.' });
    assert.equal(session.model, 'm1');
    const [{ prompt }] = f.calls.find(call => call[0] === 'send').slice(1);
    assert.deepEqual(JSON.parse(prompt.slice(prompt.indexOf('\n') + 1)), [
        { role: 'user', content: 'Original' },
        { role: 'assistant', content: 'Answer' },
        { role: 'user', content: 'Continue' },
    ]);
});

test('models lists only public fields and never creates a session', async () => {
    const f = fixture();
    f.write({ op: 'models' });
    await f.done;
    assert.deepEqual(f.output, [{ type: 'models', models: [{ id: 'm1', name: 'Model 1' }] }]);
    assert.equal(f.calls.some(call => call[0] === 'session'), false);
});

test('disabled models cannot be selected by ID', async () => {
    const f = fixture();
    f.write({ ...question, model: 'disabled' });
    await f.done;
    assert.deepEqual(f.output, [{ type: 'error', code: 'model' }]);
    assert.equal(f.calls.some(call => call[0] === 'session'), false);
});

test('unknown model and malformed input fail without sending', async () => {
    const unknown = fixture();
    unknown.write({ ...question, model: 'missing' });
    await unknown.done;
    assert.deepEqual(unknown.output, [{ type: 'error', code: 'model' }]);
    assert.equal(unknown.calls.some(call => call[0] === 'session'), false);
    const invalid = fixture();
    invalid.input.write(Buffer.from([0xff, 0x0a]));
    await invalid.done;
    assert.deepEqual(invalid.output, [{ type: 'error', code: 'request' }]);
    assert.deepEqual(invalid.calls, []);
});

test('startup failure is redacted and environment credentials are rejected', async () => {
    const failed = fixture({ startError: true });
    failed.write(question);
    await failed.done;
    assert.deepEqual(failed.output, [{ type: 'error', code: 'setup' }]);
    const unauthenticated = fixture({ auth: { isAuthenticated: true, authType: 'env' } });
    unauthenticated.write(question);
    await unauthenticated.done;
    assert.deepEqual(unauthenticated.output, [{ type: 'error', code: 'auth' }]);
    assert.equal(unauthenticated.calls.some(call => call[0] === 'session'), false);
});

test('active tools or instruction sources block the model before send', async () => {
    for (const overrides of [{ tools: [{ name: 'shell' }] }, { sources: [{ content: 'project instructions' }] }]) {
        const f = fixture(overrides);
        f.write(question);
        await f.done;
        assert.deepEqual(f.output, [{ type: 'error', code: 'blocked' }]);
        assert.equal(f.calls.some(call => call[0] === 'send'), false);
    }
});

test('cancel and EOF abort an active request without a terminal error', async () => {
    for (const cancel of [f => f.write({ op: 'cancel' }), f => f.input.end()]) {
        const f = fixture({ pending: true });
        f.write(question);
        await f.started;
        cancel(f);
        await f.done;
        assert.deepEqual(f.output, []);
        assert.deepEqual(f.calls.slice(-3), ['unsubscribe', 'abort', 'forceStop']);
    }
});

test('operation timeout emits only its public error and aborts the active request', async () => {
    const f = fixture({ pending: true, timeoutMs: 70 });
    f.write(question);
    await f.started;
    await f.done;
    assert.deepEqual(f.output, [{ type: 'error', code: 'timeout' }]);
    assert.deepEqual(f.calls.slice(-3), ['unsubscribe', 'abort', 'forceStop']);
});

test('memory filesystem scopes paths and supports transcript operations', async () => {
    const fs = createMemoryFs('C:\\blank', 'windows');
    await fs.writeFile('C:\\blank\\session\\events', 'α');
    await fs.appendFile('c:\\BLANK\\SESSION\\events', '\nβ');
    assert.equal(await fs.readFile('C:\\blank\\session\\events'), 'α\nβ');
    assert.equal((await fs.stat('C:\\blank\\session\\events')).size, 5);
    assert.deepEqual(await fs.readdirWithTypes('C:\\blank\\session'), [{ name: 'events', type: 'file' }]);
    assert.equal(await fs.exists('C:\\blank\\..\\project\\secret'), false);
    await assert.rejects(fs.writeFile('C:\\project\\secret', 'x'), { code: 'ENOENT' });
    await fs.rename('C:\\blank\\session', 'C:\\blank\\moved');
    assert.equal(await fs.readFile('C:\\blank\\moved\\events'), 'α\nβ');
    await assert.rejects(fs.rm('C:\\blank\\moved', false, false), { code: 'ENOTEMPTY' });
    await fs.rm('C:\\blank\\moved', true, false);
    assert.deepEqual(await fs.readdir('C:\\blank'), []);
    await assert.rejects(fs.writeFile('C:\\blank\\full', 'x'.repeat(16 * 1024 * 1024 + 1)), { code: 'ENOSPC' });
});
