import { createHash } from 'node:crypto';
import { Buffer } from 'node:buffer';
import { compileGraph } from './graph.mjs';
import { validateLayout } from './bindings.mjs';
import { createClock } from '../runtime/clock.mjs';
import { createNodes } from '../runtime/nodes.mjs';
import { createTweens } from '../runtime/tween.mjs';
import { createSystem } from '../runtime/system.mjs';
import { createBehaviour } from '../runtime/behaviour.mjs';

const engineHooks = new Set(['fields', 'reloadState', 'onAwake', 'onEnable', 'onStart', 'onUpdate',
  'onDisable', 'onDestroy', 'onCanvasClick', 'prototype', 'constructor', '__proto__', 'node']);
const builtins = ['Promise', 'setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'console', 'performance', 'localStorage', 'globalThis'];
const spelling = /^[a-zA-Z_$][a-zA-Z_$0-9]{0,63}$/;

function field(name) {
  if (typeof name !== 'string' || !spelling.test(name) || engineHooks.has(name)) {
    throw new Error('Invalid or reserved script field ' + JSON.stringify(name));
  }
}

function checkGlobals(ts, globals) {
  if (!Array.isArray(globals) || globals.length > 128 || new Set(globals).size !== globals.length) {
    throw new Error('Expected a unique list of global bindings');
  }
  for (const key of globals) {
    field(key);
    if (builtins.includes(key) || ['scope', 'values', 'require', 'exports', 'module', 'arguments', 'eval',
      'Object', 'String', 'Error', 'undefined', 'await'].includes(key) || ts.stringToToken(key) !== undefined) {
      throw new Error('Reserved global binding ' + key);
    }
  }
}

const safeResourcePath = s => typeof s === 'string' && Buffer.byteLength(s) <= 512 &&
    !/[\\:\u0000-\u001f\u007f]/.test(s) && s.split('/').every(p => p && p !== '.' && p !== '..');

export function validateResourceRoots(roots) {
  if (roots !== undefined && (!Array.isArray(roots) || roots.some(r => !safeResourcePath(r)) ||
      roots.length > 512 || new Set(roots).size !== roots.length)) {
    throw new Error('Expected unique SpriteFrame resource roots');
  }
}

// Project resource tables are data. Keep the native image reference separate
// from atlas metadata, and let a behaviour carry only its own resource roots.
function spriteResources(resources, roots) {
  if (!resources || Array.isArray(resources) || typeof resources !== 'object') throw new Error('Invalid SpriteFrame map');
  validateResourceRoots(roots);
  const frames = Object.create(null), atlases = Object.create(null), frameNames = Object.create(null);
  const skeletons = Object.create(null), clips = new Map();
  for (const [key, ref] of Object.entries(resources)) {
    const i = key.lastIndexOf('/');
    if (i < 1 || !safeResourcePath(key) || (ref?.atlas !== true && !key.endsWith('/spriteFrame')) ||
        (ref?.atlas !== undefined && typeof ref.atlas !== 'boolean') ||
        !safeResourcePath(ref?.spritePath) || !ref.spritePath.startsWith('assets/') ||
        typeof ref.spriteGuid !== 'string' || !ref.spriteGuid || !Number.isSafeInteger(ref.spriteSliceId ?? 0) ||
        ref.spriteSliceId < 0) throw new Error('Invalid SpriteFrame ' + key);
    if (ref.atlasRoot !== undefined && (!ref.atlas || ref.spine !== undefined ||
        !safeResourcePath(ref.atlasRoot) || !key.startsWith(ref.atlasRoot + '/'))) {
      throw new Error('Invalid atlas root for ' + key);
    }
    const path = ref.atlasRoot ?? key.slice(0, i), name = key.slice(path.length + 1);
    if (ref.spine !== undefined) {
      const { fps, loop, duration } = ref.spine ?? {};
      const slash = path.lastIndexOf('/');
      if (!ref.atlas || slash < 1 || !/^\d{3}$/.test(name) ||
          !Number.isInteger(fps) || fps < 1 || fps > 60 || typeof loop !== 'boolean' ||
          !Number.isFinite(duration) || duration <= 0) throw new Error('Invalid Spine frame ' + key);
      let clip = clips.get(path);
      if (!clip) {
        clip = { fps, loop, duration, indices: new Set() };
        clips.set(path, clip);
      }
      if (fps !== clip.fps || loop !== clip.loop || duration !== clip.duration) {
        throw new Error('Inconsistent Spine metadata for ' + key);
      }
      clip.indices.add(Number(name));
    }
    if (roots && !roots.some(root => key === root || key.startsWith(root + '/'))) continue;
    const { spritePath, spriteGuid, spriteSliceId = 0 } = ref;
    frames[key] = { spritePath, spriteGuid, spriteSliceId };
    if (ref.atlasRoot !== undefined) frameNames[key] = name;
    if (ref.atlas) (atlases[path] ??= []).push(name);
  }
  for (const [path, { fps, duration, loop, indices }] of clips) {
    // Rust samples uniformly over the actual duration and drops the terminal
    // pose only for loops. Match its f32 rounding at half-frame boundaries.
    const ticks = Math.round(Math.fround(Math.fround(duration) * fps));
    if (indices.size < 2 || indices.size !== ticks + (loop ? 0 : 1) ||
        [...indices].some(i => i >= indices.size)) throw new Error('Invalid Spine frame sequence ' + path);
    // A root can select an individual SpriteFrame. Never publish a partial clip.
    if (!atlases[path] || (roots && !roots.some(root => path === root || path.startsWith(root + '/')))) continue;
    if (atlases[path].length !== indices.size) throw new Error('Mixed Spine and atlas frames ' + path);
    atlases[path].sort();
    const slash = path.lastIndexOf('/');
    const animations = skeletons[path.slice(0, slash)] ??= Object.create(null);
    animations[path.slice(slash + 1)] = { loop, duration, ticks };
  }
  return { resources: frames, atlases, skeletons, frameNames };
}

function metadata(settings, graph, resources) {
  const { className, bindings, shortcuts = {}, clips = {}, controls = [], deferred = {} } = settings;
  if (!className || typeof className !== 'string' || className.length > 256) throw new Error('Invalid className');
  if (!Array.isArray(bindings) || bindings.length > 256) throw new Error('Invalid component bindings');
  if (!Array.isArray(controls) || bindings.length + controls.length > 256) throw new Error('Invalid controls');
  // Supplement the original fields only with native generated controls which
  // the importer resolves by the creator component and local control ID.
  for (const { type, target } of controls) {
    if (!['Node', 'Sprite', 'Label', 'RichText', 'UIOpacity'].includes(type) ||
        !Number.isSafeInteger(target?.generatedBy) || target.generatedBy < 0 ||
        !Number.isInteger(target.key) || target.key < 0 || target.key > 65535) {
      throw new Error('Invalid generated control target');
    }
  }
  const allBindings = [...bindings, ...controls.map(({ name, type }) => ({ name, type }))];
  const handlers = settings.handlers ?? [];
  const callback = ({ className, handlers }) => ({ className, handlers });
  const mountedHandlers = (settings.mountedHandlers ?? []).map(callback);
  const dynamicHandlers = (settings.dynamicHandlers ?? []).map(callback);
  const names = new Set(Object.keys(deferred));
  if (dynamicHandlers.length) names.add('creatorButton');
  if (handlers.length || mountedHandlers.length) {
    for (const relay of ['creatorReceiver', 'creatorData', 'creatorHandler']) names.add(relay);
  }
  for (const { name, type, layout } of allBindings) {
    field(name);
    if (names.has(name)) throw new Error('Duplicate binding ' + name);
    names.add(name);
    if (type === 'Layout' || layout !== undefined) {
      if (!['Node', 'Layout'].includes(type)) throw new Error('Unexpected layout on ' + name);
      validateLayout(layout, name);
    }
    if (!['Node', 'Layout', 'Sprite', 'Label', 'RichText', 'sp.Skeleton', 'UIOpacity'].includes(type)) {
      throw new Error('Unsupported binding type ' + type);
    }
    if (type === 'sp.Skeleton' && !Object.hasOwn(clips, name)) throw new Error('Missing clip for ' + name);
  }
  for (const [name, clip] of Object.entries(clips)) {
    if (!bindings.some(item => item.name === name && item.type === 'sp.Skeleton') ||
        !clip?.animation || typeof clip.animation !== 'string' || !Number.isFinite(clip.seconds) ||
        clip.seconds <= 0 || typeof clip.loop !== 'boolean') {
      throw new Error('Invalid clip for ' + name);
    }
  }
  const scenes = settings.sceneBindings ?? [];
  if (!Array.isArray(scenes) || scenes.length > 256 || new Set(scenes).size !== scenes.length) {
    throw new Error('Expected unique scene bindings');
  }
  for (const name of scenes) {
    field(name);
    if (names.has(name)) throw new Error('Duplicate scene binding ' + name);
  }
  for (const [key, name] of Object.entries(shortcuts)) {
    field(name);
    if (!/^[a-zA-Z0-9]+$/.test(key) || names.has(name)) throw new Error('Invalid shortcut ' + key);
  }
  const sceneBindings = [...new Set([...scenes, ...Object.values(shortcuts)])];
  if (sceneBindings.length + names.size > 256) throw new Error('Too many script fields');
  const audioClips = settings.audioClips ?? {};
  if (typeof audioClips !== 'object' || Array.isArray(audioClips) || Object.keys(audioClips).length > 256) {
    throw new Error('Invalid AudioClip binding table');
  }
  const sprites = spriteResources(resources, settings.resourceRoots);
  const targets = new Set(allBindings.filter(b => b.type === 'Node').map(b => b.name));
  for (const [path, target] of Object.entries(audioClips)) {
    if (!safeResourcePath(path) || !targets.has(target) || Object.hasOwn(sprites.resources, path) ||
        Object.hasOwn(sprites.atlases, path) || Object.hasOwn(sprites.skeletons, path)) {
      throw new Error('Invalid or ambiguous AudioClip binding ' + path);
    }
  }
  const deps = Object.fromEntries(Object.entries(graph.modules).map(([id, { deps }]) => [id, deps]));
  return { entry: graph.entry, className, bindings: allBindings, handlers, mountedHandlers, dynamicHandlers, shortcuts, sceneBindings, clips, deps,
    audioClips, ...sprites };
}

export function sha256(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

// We never evaluate application code on the developer's machine at compile time.
// ES2016 lowers async/await into generators using the per-instance Promise.
// The generated behaviour has no JS module, fs, Node, or Creator runtime imports.
export function bundle(ts, root, settings, resources = {}) {
  const { entry, redirects, projections, strictProjectionImports, globals = [] } = settings;
  checkGlobals(ts, globals);
  const graph = compileGraph(ts, {
    root, entry, redirects, projections, strictProjectionImports,
    sourceMap: true, maxModules: 1024, maxBytes: 8 * 1024 * 1024,
  });
  const spec = metadata(settings, graph, resources);
  const chunks = [];
  const modules = [];
  let symbolBudget = 8192;
  let nextLine = 2; // The generated-file checksum occupies line 1.
  function append(text) {
    text = text.replaceAll('\r\n', '\n');
    if (!text.endsWith('\n')) text += '\n';
    chunks.push(text);
    nextLine += text.match(/[\n\r\u2028\u2029]/g).length;
  }
  append([
    ...[createClock, createNodes, createTweens, createSystem, createBehaviour].map(fn => fn.toString()),
    'function makeModules(scope) {',
    '  const { ' + builtins.join(', ') + ' } = scope;',
    // Older entries can supply an explicit window. Otherwise use the same
    // instance-local object as globalThis, including while importing modules.
    ...(globals.includes('window') ? [] : ['  const window = globalThis;']),
    ...globals.map(name => '  let ' + name + ';'),
    '  return {connect(values) {',
    ...globals.map(name => '    if (!Object.hasOwn(values, "' + name + '")) throw new Error("Missing global ' +
      name + '");\n    ' + name + ' = values.' + name + ';'),
    '  }, factories: {',
  ].join('\n'));
  for (const id of graph.files) {
    const { code, map, symbols, sourceHash, partial } = graph.modules[id];
    append('    [' + JSON.stringify(id) + ']: function(module, exports, require) {');
    const firstLine = nextLine;
    append(code);
    if (map) {
      const section = { firstLine, lastLine: nextLine - 1, source: map.sources[0], map };
      // Optional editor metadata. The native Player only needs factory code.
      const entries = symbols.slice(0, symbolBudget);
      symbolBudget -= entries.length;
      modules.push({ ...section, sourceHash, partial, symbols: entries });
    }
    append('    },');
  }
  // Keep optional navigation data from crowding out debugger mappings in a
  // large project. Reserve the sidecar header before adding the bundle hash.
  if (Buffer.byteLength(JSON.stringify(modules)) > 8 * 1024 * 1024 - 256) {
    for (const m of modules) {
      delete m.symbols;
      delete m.sourceHash;
      delete m.partial;
    }
  }
  append([
    '  }};',
    '}',
    // A type-only edit may shift TS line numbers without changing emitted JS.
    '// TS mappings sha256=' + sha256(JSON.stringify(modules)),
    'export default createBehaviour(JSON.parse(' + JSON.stringify(JSON.stringify(spec)) + '), makeModules);',
  ].join('\n'));
  const code = chunks.join('');
  const output = '// Generated by MEngine creator-compat v1 sha256=' + sha256(code) + '\n' + code;
  if (Buffer.byteLength(output) > 4 * 1024 * 1024) throw new Error('Compiled behaviour exceeds 4 MiB');
  const check = ts.createSourceFile('output.js', output, ts.ScriptTarget.ESNext, false, ts.ScriptKind.JS);
  if (check.parseDiagnostics.length) {
    throw new Error('Generated script syntax error: ' + check.parseDiagnostics[0].messageText);
  }
  return { output, files: graph.files, sourceMap: { version: 1, sha256: sha256(output), modules } };
}

export function checkGenerated(raw, file) {
  // Git can check out every line as CRLF. Mixed endings must still match
  // the original checksum byte-for-byte, including legacy runtime text.
  if (raw.includes('\r\n') && !/(?<!\r)\n/.test(raw)) raw = raw.replaceAll('\r\n', '\n');
  const header = /^\/\/ Generated by MEngine creator-compat v1 sha256=([a-f0-9]{64})\n/.exec(raw);
  if (!header || sha256(raw.slice(header[0].length)) !== header[1]) {
    throw new Error('Refusing to replace a modified or unrecognized script ' + file +
      '. Preserve your changes and edit the TypeScript under CreatorScripts/.');
  }
}
