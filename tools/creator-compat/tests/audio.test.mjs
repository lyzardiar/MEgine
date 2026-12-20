import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import test from 'node:test';
import ts from 'typescript';
import { prepareComponent } from '../compiler/project.mjs';

function fixture(t, launch = `
      const emitter = page.node.addComponent(AudioSource);
      if (page.node.getComponent('cc.AudioSource') !== emitter || AudioSource.maxAudioChannel < 1) throw Error('audio component');
      resources.load('sound/pop', (err, clip) => {
        if (err || clip.name !== 'pop' || !(clip instanceof AudioClip)) throw (err || Error('invalid clip'));
        if (!(clip instanceof Asset) || clip.addRef().refCount !== 1 || clip.decRef().refCount !== 0)
          throw Error('bad immutable clip ref count');
        if (clip.duration !== .25) throw Error('bad duration');
        emitter.playOneShot(clip, .75);
        resources.load('sound/pop', AudioClip, (error, again) => {
          if (error || clip !== again || clip.getDuration() !== .5) throw Error('not the current clip');
          emitter.playOneShot(again);
          emitter.scheduleOnce(() => { throw Error('dead emitter'); }, .2);
          emitter.destroy();
          if (emitter.isValid || page.node.getComponent(AudioSource)) throw Error('still mounted');
        });
      });
      resources.load('missing', AudioClip, (error, clip) => {
        if (!error || clip !== null) throw Error('missing audio accepted');
        console.log('missing');
      });
`) {
  const dir = mkdtempSync(path.join(tmpdir(), 'me-audio-compat-'));
  t.after(() => rmSync(dir, { recursive:true, force:true }));
  const uuid = '10be8b5b-99b3-4ec4-9ef4-b002be4eaaca';
  writeFileSync(path.join(dir, 'Sound.ts.meta'), JSON.stringify({ uuid }));
  writeFileSync(path.join(dir, 'Sound.ts'), `
    import { Asset, Component, AudioClip, AudioSource, resources, _decorator } from 'cc';
    @_decorator.ccclass('Sound') export class Sound extends Component {}
    export function launch(page) {
      ${launch}
    }
  `);
  return (audioClips = { 'sound/pop':'effect' }) => prepareComponent(ts, dir, {
    source:'Sound.ts', className:'Sound', script:'scripts/Sound.js', entry:'Sound.ts',
    controls:[{ name:'effect', type:'Node', target:{ generatedBy:1, key:8 } }], audioClips,
  }, [{ __type__:'cc.Node', _components:[{ __id__:1 }] }, { __type__:uuid, node:{ __id__:0 } }]);
}

test('pooled one-shots resolve typed and inferred clips against the current native callback', async t => {
  const { output } = fixture(t)();
  const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
  const entity = { lo:7, hi:1 }, effect = { lo:8, hi:1 }, calls = [], log = [], page = { effect };
  const call = (hook, frame) => api[hook].call(page, {
    entity, getNodeInfo:id => ({ name:'node'+id.lo, active:true, children:[] }),
    audio:{ getClipDuration2D(id) { assert.deepEqual(id,effect); return frame === 1 ? .25 : .5; },
      playOneShot2D(id, gain) { calls.push([frame,id,gain]); return true; } },
    log:{info:s => log.push(s)},
  }, .1);
  for (const hook of ['onAwake','onEnable','onStart']) call(hook, 0);
  assert.deepEqual(calls, []);
  for (let i=1;i<=6;++i) call('onUpdate', i);
  assert.deepEqual(calls, [[1,effect,.75],[2,effect,1]]);
  assert.deepEqual(log, ['[Sound] missing']);
  call('onDestroy', 7);
});

test('failed native audio loads stay uncached and retry against the new binding', async t => {
  const { output } = fixture(t, `
    resources.load('sound/pop', (err, clip) => {
      if (!err || clip !== null) throw Error('expected unavailable clip');
      console.log(err.message);
      page.scheduleOnce(() => {
        if (resources.get('sound/pop')) throw Error('failed load entered cache');
        resources.load('sound/pop', AudioClip, (err, valid) => {
          if (err || valid !== resources.get('sound/pop')) throw (err || Error('not cached'));
          page.node.addComponent(AudioSource).playOneShot(valid);
          page.scheduleOnce(() => {
            if (resources.get('sound/pop')) throw Error('stale scene binding');
            resources.load('sound/pop', (err, next) => {
              if (err || valid === next) throw (err || Error('stale clip'));
              page.node.addComponent(AudioSource).playOneShot(next);
            });
          }, .05);
        });
      }, .05);
    });
    resources.load('missing', AudioClip, (err) => console.log(err.message));`)();
  const api = (await import('data:text/javascript;base64,' + Buffer.from(output).toString('base64'))).default;
  const calls = [], logs = [];
  const entity = { lo:7, hi:1 }, page = { effect: { lo:8, hi:1 } };
  const call = (hook, frame) => api[hook].call(page, {
    entity, getNodeInfo:id => ({ name:'node'+id.lo, active:true, children:[] }),
    audio:{ getClipDuration2D: () => frame > 1 ? .25 : null,
      playOneShot2D(id) { calls.push(id.hi); return true; } },
    log:{info:s => logs.push(s)},
  }, .1);
  for (const hook of ['onAwake','onEnable','onStart']) call(hook, 0);
  call('onUpdate', 1);
  assert.deepEqual(logs, ['[Sound] Unavailable native AudioClip for sound/pop (AudioSource field effect)',
    '[Sound] No imported AudioClip for missing']);
  page.effect = { lo:8, hi:2 };
  for (let i=2; i<=6; ++i) {
    if (calls.length) page.effect = { lo:8, hi:3 };
    call('onUpdate', i);
  }
  assert.deepEqual(calls, [2,3]);
  call('onDestroy', 7);
});

test('audio keys require safe resource names and a declared node field', t => {
  const prepare = fixture(t);
  for (const invalid of [{ '../escape':'effect' }, { 'a':'unknown' }, { 'a':'constructor' }, [], 'bad']) {
    assert.throws(() => prepare(invalid), /AudioClip binding/);
  }
});
