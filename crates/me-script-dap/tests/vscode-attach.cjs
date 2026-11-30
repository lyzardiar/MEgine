const assert = require("node:assert/strict");
const fs = require("node:fs");
const vscode = require("vscode");

function bounded(promise, label) {
    let timer;
    const expiration = new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error(`Timed out: ${label}`)), 12000);
    });
    return Promise.race([promise, expiration]).finally(() => clearTimeout(timer));
}

exports.run = async function () {
    const type = "mengine-js";
    const registered = process.env.MENGINE_DAP_REGISTERED === "1";
    const receipt = { version: vscode.version, type, registered, messages: [] };
    const subscriptions = [];
    try {
        const folder = vscode.workspace.workspaceFolders[0];
        const source = vscode.Uri.joinPath(folder.uri, "fixture.ts");
        subscriptions.push(vscode.debug.registerDebugAdapterTrackerFactory(type, {
            createDebugAdapterTracker(session) {
                assert.equal(session.type, type);
                receipt.debugServer = session.configuration.debugServer;
                return {
                    onWillReceiveMessage(message) {
                        if (message.type === "request") {
                            receipt.messages.push(`request:${message.command}`);
                        }
                    },
                    onDidSendMessage(message) {
                        if (message.type === "response") {
                            receipt.messages.push(`response:${message.command}:${message.success}`);
                        } else if (message.type === "event") {
                            receipt.messages.push(`event:${message.event}:${message.body?.reason ?? ""}`);
                        }
                    },
                };
            },
        }));

        let start;
        let end;
        const started = new Promise(resolve => { start = resolve; });
        const ended = new Promise(resolve => { end = resolve; });
        subscriptions.push(vscode.debug.onDidStartDebugSession(start), vscode.debug.onDidTerminateDebugSession(end));
        if (registered) {
            vscode.debug.addBreakpoints([new vscode.SourceBreakpoint(new vscode.Location(source, new vscode.Position(0, 0)))]);
        }
        try {
            receipt.startResult = await bounded(vscode.debug.startDebugging(folder, "Attach to MEngine Editor"), "startDebugging");
        } catch (error) {
            const message = "Configured debug type 'mengine-js' is not supported.";
            if (registered || !String(error).includes(message)) {
                throw error;
            }
            receipt.rejection = message;
            receipt.startResult = false;
        }
        assert.equal(receipt.startResult, registered);
        if (registered) {
            const session = await bounded(started, "debug session attach");
            receipt.sessionType = session.type;
            receipt.localRootResolved = vscode.Uri.file(session.configuration.localRoot).fsPath === folder.uri.fsPath;
            assert.equal(session.type, type);
            assert.equal(receipt.localRootResolved, true);
            const threads = await bounded(session.customRequest("threads"), "threads");
            assert.deepEqual(threads.threads, [{ id: 1, name: "MEngine Script Main" }]);
            const evaluation = await bounded(session.customRequest("evaluate", { expression: "rawDelta", context: "watch" }), "evaluate");
            assert.equal(evaluation.result, "0.5");
            await bounded(session.customRequest("terminate"), "terminate");
            const afterTerminate = await bounded(session.customRequest("threads"), "threads after terminate");
            assert.deepEqual(afterTerminate.threads, threads.threads);
            await bounded(vscode.debug.stopDebugging(session), "disconnect");
            assert.equal((await bounded(ended, "close session")).id, session.id);
        } else {
            assert.equal(vscode.debug.activeDebugSession, undefined);
            assert.deepEqual(receipt.messages, []);
        }
    } catch (error) {
        receipt.error = String(error.stack ?? error);
        throw error;
    } finally {
        fs.writeFileSync(process.env.MENGINE_DAP_VSCODE_RECEIPT, JSON.stringify(receipt));
        subscriptions.forEach(subscription => subscription.dispose());
    }
};
