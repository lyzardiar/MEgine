'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {EventEmitter} = require('node:events');
const {watchScripts, scriptUrl} = require('../script-changes.cjs');

const evidence = path.resolve(__dirname, '../../../tmp/docs-artifacts/E471/script-changes');

function fake(project = 'Client', limit) {
    const handles = [];
    const queue = watchScripts(project, (root, options, notify) => {
        assert.equal(root, path.join(project, 'assets'));
        assert.equal(options.recursive, true);
        assert.equal(options.persistent, false);
        const handle = Object.assign(new EventEmitter(), {
            notify, closed: 0,
            close() { this.closed++; },
        });
        handles.push(handle);
        return handle;
    }, limit);
    return {queue, handles, event: handles[0].notify};
}

test('script notifications keep Unicode and normalize Windows paths without allowing traversal', () => {
    assert.equal(scriptUrl('脚本\\场景 A\\Hero.ts'), 'db://assets/脚本/场景 A/Hero.ts');
    assert.equal(scriptUrl('Scripts/foo.JS'), 'db://assets/Scripts/foo.JS');
    for (const name of ['C:\\game.ts', '\\foo.js', 'foo.ts.meta', 'file.png', '../x.ts',
        'a/../b.js', 'a//b.js', 'a /b.ts', 'x#.js', 'x?.ts', 'x%20.ts', 'foo\0.ts', null]) {
        assert.equal(scriptUrl(name), null);
    }
});

test('coalesces writes and atomic replacement and never acknowledges a later edit', () => {
    const {queue, event} = fake();
    event('rename', 'Hero.ts.tmp');
    event('change', 'Hero.ts.meta');
    assert.deepEqual(queue.snapshot(), {serial:0, full:false, urls:[]});
    event('rename', 'Hero.ts');
    event('change', 'Hero.ts');
    const first = queue.snapshot();
    assert.deepEqual(first.urls, ['db://assets/Hero.ts']);
    event('change', 'Hero.ts');
    event('rename', 'Level.js');
    queue.confirm(first);
    const next = queue.snapshot();
    assert.deepEqual(next.urls, ['db://assets/Hero.ts', 'db://assets/Level.js']);
    queue.confirm(next);
    assert.deepEqual(queue.snapshot().urls, []);
});

test('bounds the queue, requests reconciliation on lost events and reattaches after errors', () => {
    const {queue, handles, event} = fake('Project', 1);
    event('change', 'A.ts');
    event('rename', 'B.ts');
    const old = queue.snapshot();
    assert.equal(old.full, true);
    assert.deepEqual(old.urls, []);
    event('change', 'B.ts');
    queue.confirm(old);
    assert.equal(queue.snapshot().full, true);
    queue.confirm(queue.snapshot());
    assert.equal(queue.snapshot().full, false);
    event('rename', null);
    assert.equal(queue.snapshot().full, true);
    handles[0].emit('error', new Error('lost events'));
    assert.equal(handles[0].closed, 1);
    queue.confirm(queue.snapshot());
    assert.equal(handles.length, 2);
    handles[1].notify('change', 'C.ts');
    assert.deepEqual(queue.snapshot().urls, ['db://assets/C.ts']);
    queue.close();
    queue.close();
    assert.equal(handles[1].closed, 1);
    assert.throws(() => queue.snapshot(), /closed/);
});

test('rejects linked directories and accepts missing scripts only for reconciliation', async t => {
    fs.mkdirSync(evidence, {recursive:true});
    const root = fs.mkdtempSync(path.join(evidence,'project-'));
    const assets = path.join(root,'assets');
    const link = path.join(assets,'link');
    const outside = path.join(root,'other');
    fs.mkdirSync(assets);
    fs.mkdirSync(outside);
    t.after(() => {
        if (fs.existsSync(link)) fs.unlinkSync(link);
        assert.equal(path.dirname(root), evidence);
        fs.rmSync(root, {recursive:true,force:true});
    });
    const {queue} = fake(root);
    fs.writeFileSync(path.join(assets,'A.ts'), 'const a = 1;');
    fs.mkdirSync(path.join(assets,'dir.ts'));
    fs.symlinkSync(outside,link,process.platform==='win32'?'junction':'dir');
    assert.equal(await queue.validate('db://assets/A.ts'), true);
    assert.equal(await queue.validate('db://assets/gone.ts'), false);
    await assert.rejects(queue.validate('db://assets/dir.ts'), /Expected a script file/);
    await assert.rejects(queue.validate('db://assets/link/B.ts'), /Linked/);
    await assert.rejects(queue.validate('db://assets/../other/B.ts'), /Invalid/);
    await assert.rejects(queue.validate('file://root/B.ts'), /Invalid/);
    queue.close();
});
