'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {EventEmitter} = require('node:events');
const {watchScripts, scriptUrl, scriptSync} = require('../script-changes.cjs');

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

function compiler(t, refresh, tick, verify) {
    const {queue, event} = fake();
    const bus = new EventEmitter();
    const calls = [];
    let clock = 0;
    queue.validate = async () => ({mtime:1300.25});
    const message = {
        addBroadcastListener: bus.on.bind(bus),
        removeBroadcastListener: bus.off.bind(bus),
        async request(pkg, method, url) {
            assert.equal(pkg, 'asset-db');
            calls.push([method,url]);
            if (method === 'query-ready') return true;
            if (method === 'is-busy') return false;
            if (method === 'query-asset-info') return {uuid:'asset',url};
            if (method === 'refresh' || method === 'refresh-asset') return refresh(bus, url, event);
            assert.fail(method);
        },
    };
    const sync = scriptSync({Message:message}, 'fake', {
        changes:queue, now:() => clock, timeout:500, verify,
        pause:async ms => {clock += ms; tick?.(bus,clock);},
    });
    t.after(() => {
        sync.close();
        assert.deepEqual(bus.eventNames(), []);
    });
    return {event, calls, sync, bus, queue, now:() => clock};
}

test('refresh waits for the preview build and the project completion event, not just the editor', async t => {
    const f = compiler(t, (bus,url) => {
        bus.emit('asset-db:asset-change','asset',{url});
        bus.emit('programming:compile-start','project');
        bus.emit('programming:pack-build-end','editor');
        return null;
    }, (bus,clock) => {
        if (clock === 60) bus.emit('programming:pack-build-end','preview');
        if (clock === 120) bus.emit('programming:compiled','project');
    });
    const checks = [];
    await f.sync.flush(() => assert.fail('Nothing to import'));
    assert.deepEqual(f.calls, []);
    f.event('change','a.ts');
    assert.deepEqual(await f.sync.flush(() => checks.push(f.now())), {refreshed:1,reconciled:false});
    assert.deepEqual(checks,[0,120]);
    assert.deepEqual(f.queue.snapshot().urls, []);
});

test('a missing preview keeps the work pending and a later event allows retry', async t => {
    let first = true;
    const f = compiler(t, (bus,url) => {
        if (first) bus.emit('asset-db:asset-change','asset',{url});
        first = false;
        return null;
    });
    f.event('change','bug.ts');
    await assert.rejects(f.sync.flush(() => {}), /not ready/);
    assert.equal(f.queue.snapshot().urls.length, 1);
    f.bus.emit('programming:pack-build-end','preview');
    await f.sync.flush(() => {});
    assert.deepEqual(f.queue.snapshot().urls, []);
});

test('import rejection or an edit during import keeps changed scripts pending', async t => {
    let n = 0;
    const f = compiler(t, (_bus,_url,edit) => {
        if (++n === 1) return false;
        if (n === 2) edit('change','b.ts');
        return null;
    });
    f.event('change','a.ts');
    await assert.rejects(f.sync.flush(() => {}), /could not refresh/);
    let guards = 0;
    await assert.rejects(f.sync.flush(() => {
        if (++guards === 2) throw new Error('New unsaved edit');
    }), /unsaved/);
    assert.equal(f.queue.snapshot().urls.length, 2);
    assert.equal((await f.sync.flush(() => {})).refreshed, 2);
    f.event('rename', null);
    assert.equal((await f.sync.flush(() => {})).reconciled, true);
    assert.equal(f.calls.filter(([name]) => name === 'refresh').length, 1);
});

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
    assert.deepEqual(await queue.validate('db://assets/A.ts'), {mtime:fs.statSync(path.join(assets,'A.ts')).mtimeMs});
    assert.equal(await queue.validate('db://assets/gone.ts'), null);
    await assert.rejects(queue.validate('db://assets/dir.ts'), /Expected a script file/);
    await assert.rejects(queue.validate('db://assets/link/B.ts'), /Linked/);
    await assert.rejects(queue.validate('db://assets/../other/B.ts'), /Invalid/);
    await assert.rejects(queue.validate('file://root/B.ts'), /Invalid/);
    queue.close();
});

test('Play checks a cold build, keeps a rejected edit pending, and accepts its replacement', async t => {
    const checks = [];
    let broken = true;
    const f = compiler(t, () => null, null, async expected => {
        checks.push(expected);
        if (broken) throw new Error('Creator did not compile assets/Game.ts');
    });
    await f.sync.flush(() => {});
    assert.deepEqual(checks,[]);
    await assert.rejects(f.sync.flush(() => {}, true), /Game\.ts/);
    f.event('change','Game.ts');
    await assert.rejects(f.sync.flush(() => {}, true), /Game\.ts/);
    assert.equal(f.queue.snapshot().urls.length, 1);
    assert.deepEqual(checks[1], [{name:'assets/Game.ts',uuid:'asset',mtime:1300.25}]);
    broken = false;
    f.event('change','Game.ts');
    assert.equal((await f.sync.flush(() => {}, true)).refreshed,1);
    assert.equal(f.queue.snapshot().urls.length,0);
});

test('renaming just the enclosing directory refreshes the project once', async t => {
    const f = compiler(t, () => null);
    f.event('rename','Art/a.png');
    f.event('rename','Art/a.png.meta');
    f.event('rename','UI/Panel.prefab');
    await f.sync.flush(() => {});
    assert.deepEqual(f.calls, []);
    f.event('rename','game/battle.old');
    f.event('rename','game/battle');
    assert.equal((await f.sync.flush(() => {})).reconciled,true);
    assert.equal(f.calls.filter(([method]) => method === 'refresh').length,1);
    assert.equal(f.queue.snapshot().full,false);
});

test('a late compile broadcast and an older preview record both block acknowledgement', async t => {
    let verified = 0;
    const f = compiler(t, () => null, (bus, clock) => {
        if (clock === 60) {
            bus.emit('asset-db:asset-change','asset',{url:'db://assets/A.ts'});
            bus.emit('programming:compile-start','project');
        }
        if (clock === 180) bus.emit('programming:pack-build-end','preview');
        if (clock === 240) bus.emit('programming:compiled','project');
    }, async expected => {
        if (!expected.length) return;
        assert.ok(f.now() >= 240);
        if (!verified++) throw Object.assign(new Error('Still packing'), {code:'STALE_PREVIEW'});
    });
    f.event('change','A.ts');
    await f.sync.flush(() => {}, true);
    assert.equal(f.now(),300);
    assert.equal(verified,2);
    assert.equal(f.calls.filter(([name]) => name === 'refresh-asset').length,1);
    assert.equal(f.queue.snapshot().urls.length,0);
});

test('a stale receipt never clears pending edits, and a second write during verification is reimported', async t => {
    let state = 0;
    const f = compiler(t, () => null, null, async expected => {
        if (!expected.length) return;
        if (state === 1) {
            f.event('change','A.ts');
            state = 2;
        } else if (state === 2) return;
        throw Object.assign(new Error('Old A.ts'), {code:'STALE_PREVIEW'});
    });
    f.event('change','A.ts');
    await assert.rejects(f.sync.flush(() => {}), /Old A\.ts/);
    assert.equal(f.queue.snapshot().urls.length, 1);
    state = 1;
    assert.equal((await f.sync.flush(() => {})).refreshed,2);
    assert.equal(f.queue.snapshot().urls.length,0);
});