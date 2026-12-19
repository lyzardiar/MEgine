'use strict';

const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const {previewRecord, recordPath} = require('../preview-record.cjs');

function fixture(t) {
    const evidence = path.resolve(__dirname, '../../../tmp/docs-artifacts/E471/preview-records');
    fs.mkdirSync(evidence, {recursive:true});
    const root = fs.mkdtempSync(path.join(evidence, 'project-'));
    const record = path.join(root,recordPath);
    fs.mkdirSync(path.dirname(record), {recursive:true});
    t.after(() => {
        assert.equal(path.dirname(root),evidence);
        fs.rmSync(root,{force:true,recursive:true});
    });
    const name = 'assets/脚本/Fire Effect.ts';
    const url = pathToFileURL(path.join(root,name)).href;
    const external = pathToFileURL(path.join(root,'assets-other','Editor.ts')).href;
    const imports = [url,external,'cc',url.replace(/ts$/,'d.ts')].map(value => ({value}));
    const module = {chunkId:'abc', mTimestamp:{uuid:'uuid-1',mtime:1300.25}};
    function publish(value) {
        const modules = {'cce:/internal/x/prerequisite-imports':{imports}};
        if (value) modules[url] = value;
        fs.writeFileSync(record,JSON.stringify({modules}));
    }
    return {root,record,verify:previewRecord(root),name,publish,module};
}

test('a missing prerequisite fails even on first play, then a fixed script can run', async t => {
    const {record,verify,publish,module,name} = fixture(t);
    await assert.rejects(verify([]), /unavailable/);
    publish(null);
    await assert.rejects(verify([]), /脚本\/Fire Effect\.ts/);
    publish(module);
    await verify([{name}]);
    await verify([]);
    publish({chunkId:null});
    await assert.rejects(verify([]), /did not compile/);
    fs.writeFileSync(record, '{"modules":');
    await assert.rejects(verify([]), /unavailable/);
    publish(module);
    await verify([{name}]);
});

test('an omitted changed script cannot be hidden by a valid scene or an empty import list', async t => {
    const {record,verify,name} = fixture(t);
    fs.writeFileSync(record, '{"modules":{}}');
    await assert.rejects(verify([{name}]), /Fire Effect/);
    fs.writeFileSync(record, '{"modules":null}');
    await assert.rejects(verify([]), /Invalid Creator/);
});

test('rejects a linked packer cache and an oversized record before parsing', async t => {
    const {root,record,verify} = fixture(t);
    const dir = path.dirname(record);
    fs.rmdirSync(dir);
    const other = path.join(root,'other');
    fs.mkdirSync(other);
    fs.symlinkSync(other,dir,process.platform === 'win32' ? 'junction' : 'dir');
    try { await assert.rejects(verify([]), /Linked/); }
    finally { fs.unlinkSync(dir); }
    fs.mkdirSync(dir);
    fs.writeFileSync(record, '');
    fs.truncateSync(record, 64 * 1024 * 1024 + 1);
    await assert.rejects(verify([]), /oversized/);
});

test('the compiled version must have both the expected script identity and the precise mtime', async t => {
    const {verify,publish,module,name} = fixture(t);
    publish(module);
    const expected = {name,uuid:'uuid-1',mtime:1300.25};
    await verify([expected]);
    await assert.rejects(verify([{...expected,mtime:1300.26}]), {code:'STALE_PREVIEW'});
    await assert.rejects(verify([{...expected,uuid:'uuid-2'}]), {code:'STALE_PREVIEW'});
});
