import { lstatSync, readFileSync, realpathSync, renameSync, writeFileSync, unlinkSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
import path from 'node:path';
import { bundle, checkGenerated, sha256, validateResourceRoots } from './bundle.mjs';
import { retireMap } from './sidecars.mjs';
import { compileGraph } from './graph.mjs';
import { cache, snapshot } from './cache.mjs';
import { runtimeButtonNodes, scanClicks, validateHandlers } from './clicks.mjs';
import { scanBindings, scanFields } from './bindings.mjs';

const MiB = 1024 * 1024;
const settingsFile = 'ProjectSettings/CreatorScripts.json';
const resourcesFile = 'ProjectSettings/CreatorResources.json';
const legacyResourcesFile = 'Migration/script-resources.json';
const spriteSettings = 'ProjectSettings/ScriptSprites.json';

function rootPath(folder) {
  if (!lstatSync(folder).isDirectory()) throw new Error('Expected local directory ' + folder);
  return realpathSync.native(folder);
}
function regular(root, name, max, optional = false) {
  const parts = name.split('/');
  let file = root;
  for (const [i, part] of parts.entries()) {
    if (!part || part.startsWith('.') || /[. ]$|[\\:*?"<>|\x00-\x1f]/.test(part) ||
        /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)/i.test(part)) throw new Error('Unsafe file name ' + name);
    file = path.join(file, part);
    const info = lstatSync(file, { throwIfNoEntry: false });
    if (!info && optional) return;
    if (!info || info.isSymbolicLink() || (i + 1 === parts.length ?
        (!info.isFile() || info.size > max) : !info.isDirectory())) {
      throw new Error('Missing, linked, oversized or invalid input ' + name);
    }
  }
  return file;
}
function read(root, name, max) { return readFileSync(regular(root, name, max), 'utf8'); }
function json(raw) { return JSON.parse(raw.replace(/^\uFEFF/, '')); }
function scriptPath(script) {
  if (typeof script !== 'string' || !/^scripts\/(?:[A-Za-z0-9_-]+\/)*[A-Za-z0-9_-]+\.js$/.test(script)) {
    throw new Error('Expected scripts/.../*.js for the generated behaviour');
  }
  return script;
}

// Called by recipe authors. The native importer rechecks all serialized
// reference paths, metadata and owner IDs when it installs the behaviour.
export function prepareComponent(ts, folder, options, objects) {
  const root = rootPath(folder);
  const { source, className, ownerComponent, layoutFields, sceneFields = [], buttonComponents = [], mountedButtons = [], script, ...runtime } = options;
  scriptPath(script);
  if (!source.endsWith('.ts')) throw new Error('Expected a component .ts source');
  const { uuid } = json(read(root, source + '.meta', 65536));
  const scan = scanBindings(ts, {
    source: read(root, source, 4 * MiB), uuid, objects, className, ownerComponent, layoutFields, deferred: runtime.deferred,
  });
  const clicks = scanClicks(objects, scan.ownerComponent, buttonComponents);
  const handlers = [...new Set(clicks.map(event => event.handler))];
  const settings = { ...runtime, script, className, source, bindings: scan.bindings, handlers,
    sceneBindings: sceneFields.map(field => field.name) };
  const mountedHandlers = [];
  const mountedRelays = [];
  if (!Array.isArray(mountedButtons) || mountedButtons.length > 64) throw new Error('Invalid mounted buttons');
  const buttonIds = new Set(buttonComponents);
  for (const child of mountedButtons) {
    const { source, className, ownerComponent, buttonComponents, deferred = {} } = child;
    if (typeof source !== 'string' || !source.endsWith('.ts')) throw new Error('Expected a mounted component .ts source');
    const { uuid } = json(read(root, source + '.meta', 65536));
    const target = scanBindings(ts, {
      source: read(root, source, 4 * MiB), uuid, objects, className, ownerComponent, deferred,
    });
    if (target.bindings.length) throw new Error('Declare deferred fields for mounted component ' + className);
    if (objects[target.ownerComponent]._enabled === false) throw new Error('Disabled mounted button receiver');
    const events = scanClicks(objects, target.ownerComponent, buttonComponents);
    const handlers = [...new Set(events.map(event => event.handler))];
    mountedHandlers.push({ className, source, handlers, deferred });
    for (const clickEvent of events) {
      if (buttonIds.has(clickEvent.buttonComponent)) throw new Error('Duplicate mounted button');
      buttonIds.add(clickEvent.buttonComponent);
      mountedRelays.push({
        ownerComponent: target.ownerComponent, script, guidBytes: scan.guidBytes, clickEvent,
        entityFields: [{ name: 'creatorReceiver',
          target: { reference: 'node', sourceNode: objects[target.ownerComponent].node.__id__ } }],
      });
    }
  }
  if (buttonIds.size > 256) throw new Error('Too many serialized buttons');
  if (mountedHandlers.length) settings.mountedHandlers = mountedHandlers;
  const compiled = compileComponent(ts, root, settings, {});
  const sidecar = '(\n    schema_version: 2,\n    guid: ((' + scan.guidBytes.join(', ') +
    ')),\n    importer: Script,\n)\n';
  const behaviour = {
    ownerComponent: scan.ownerComponent, script, guidBytes: scan.guidBytes, sceneFields,
    entityFields: [
      ...scan.bindings.map(({ name, sourceNode }) => ({ name, target: { reference: name, sourceNode } })),
      ...(runtime.controls ?? []).map(({ name, target }) => ({ name, target })),
    ],
  };
  const relays = clicks.map(clickEvent => ({
    ownerComponent: scan.ownerComponent, script, guidBytes: scan.guidBytes, clickEvent,
    entityFields: [{ name: 'creatorReceiver',
      target: { reference: 'node', sourceNode: objects[scan.ownerComponent].node.__id__ } }],
  }));
  relays.push(...mountedRelays);
  return { settings, behaviour, relays, sidecar, ...compiled };
}

// Called after prepareComponent for each additional Prefab using the same
// compiled root. The overlay's own script UUID anchors the allowed subtree.
export function prepareRuntimeButtons(ts, folder, prepared, objects, { className, ownerComponent, buttonComponents }) {
  const root = rootPath(folder);
  const target = prepared.settings.dynamicHandlers?.find(entry => entry.className === className);
  if (!target) throw new Error('Undeclared runtime button receiver ' + className);
  const { source, deferred } = target;
  const { uuid } = json(read(root, source + '.meta', 65536));
  const scan = scanBindings(ts, {
    source: read(root, source, 4 * MiB), uuid, objects, className, ownerComponent, deferred,
  });
  if (objects[scan.ownerComponent]._enabled === false) throw new Error('Disabled runtime button receiver');
  if (scan.bindings.length) throw new Error('Unbound runtime button properties in ' + source);
  const nodes = runtimeButtonNodes(objects, scan.ownerComponent, buttonComponents);
  const { script, guidBytes } = prepared.behaviour;
  return nodes.map((sourceNode, index) => ({
    ownerComponent: buttonComponents[index], script, guidBytes,
    entityFields: [{ name: 'creatorButton', target: { reference: 'node', sourceNode } }],
  }));
}

function compileComponent(ts, root, settings, resources) {
  const { bindings, source, className } = settings;
  const text = read(root, source, 4 * MiB);
  const fields = scanFields(ts, text, className, settings.deferred);
  validateHandlers(ts, text, className, settings.handlers ?? []);
  if (fields.size !== bindings.length || bindings.some(({ name, type }) => fields.get(name) !== type)) {
    throw new Error('Serialized properties changed in ' + source + '. Rebind the component before building.');
  }
  const mounted = settings.mountedHandlers ?? [];
  const dynamic = settings.dynamicHandlers ?? [];
  if (!Array.isArray(mounted) || !Array.isArray(dynamic) || mounted.length + dynamic.length > 64) {
    throw new Error('Invalid mounted handlers');
  }
  const delegates = [...mounted, ...dynamic];
  const owners = new Set([className]);
  let count = (settings.handlers ?? []).length;
  for (const child of delegates) {
    const { source, className, handlers, deferred } = child;
    if (typeof className !== 'string' || !className || className.length > 256 || owners.has(className) ||
        typeof source !== 'string' || !source.endsWith('.ts') || !Array.isArray(handlers) || !handlers.length) {
      throw new Error('Invalid or duplicate mounted button receiver ' + className);
    }
    owners.add(className);
    count += handlers.length;
    if (count > 256) throw new Error('Too many mounted button handlers');
    const code = read(root, source, 4 * MiB);
    if (scanFields(ts, code, className, deferred).size) throw new Error('Unbound mounted properties in ' + source);
    validateHandlers(ts, code, className, handlers);
  }
  const result = bundle(ts, root, settings, resources);
  for (const child of delegates) {
    if (!result.files.includes(child.source)) throw new Error('Entry does not load mounted component ' + child.source);
  }
  if (!result.files.includes(source)) throw new Error('Entry does not load component ' + source);
  return result;
}

function configuration(project) {
  const settings = read(project, settingsFile, MiB);
  const table = regular(project, resourcesFile, 4 * MiB, true) ??
    regular(project, legacyResourcesFile, 4 * MiB, true);
  const rows = table ? readFileSync(table, 'utf8') : '{}';
  const resources = json(rows);
  const registry = Object.keys(resources ?? {}).length ? read(project, spriteSettings, 8 * MiB) : null;
  return { id: sha256(JSON.stringify([settings, rows, registry])),
    settings: json(settings), resources, registry: registry === null ? null : json(registry) };
}

// Preparing a recipe happens before the native importer has assigned GUIDs.
// Only an installed project can require its declared roots to resolve.
function requireResourceRoots(components, resources) {
  const missing = new Map();
  for (const component of components) {
    validateResourceRoots(component.resourceRoots);
    for (const root of component.resourceRoots ?? []) missing.set(root, component.className);
  }
  if (!missing.size) return;
  for (const key of Object.keys(resources ?? {})) {
    if (key.length > 512) throw new Error('Invalid SpriteFrame key in ' + resourcesFile);
    missing.delete(key);
    for (let i = key.indexOf('/'); i >= 0; i = key.indexOf('/', i + 1)) {
      missing.delete(key.slice(0, i));
    }
    if (!missing.size) return;
  }
  const [[root, owner]] = missing;
  throw new Error('Missing resource root "' + root + '" for ' + owner +
    '. Restore ' + resourcesFile + ' (legacy: ' + legacyResourcesFile + ') from the matching project or reimport the referenced assets.');
}

// A JS lookup alone cannot pull a texture into the desktop Player. The
// native packer consumes this separate, path + GUID + slice registry.
function requireRegisteredSprites(resources, registry) {
  if (!Object.keys(resources ?? {}).length) return;
  if (registry?.schemaVersion !== 1 || !Array.isArray(registry.sprites) || registry.sprites.length > 65536) {
    throw new Error('Invalid sprite registry in ' + spriteSettings);
  }
  const id = r => JSON.stringify([r?.spritePath, r?.spriteGuid, r?.spriteSliceId ?? 0]);
  const published = new Set(registry.sprites.map(id));
  for (const [name, ref] of Object.entries(resources)) {
    if (!published.has(id(ref))) {
      throw new Error('Invalid SpriteFrame ' + name + ': ' + id(ref) + ' has no matching entry in ' + spriteSettings);
    }
  }
}

function checkedComponents(settings) {
  const { schemaVersion, components } = settings;
  if (schemaVersion !== 1 || !Array.isArray(components) || !components.length || components.length > 64) {
    throw new Error('Unsupported or empty ' + settingsFile);
  }
  return components;
}

// The original project is an explicit, read-only input to the audit. A path
// under assets/ alone is not proof that a migrated script is unchanged.
function compareSources(root, original, sources) {
  const stats = { compared: 0, same: 0, changed: 0, missing: 0, metaSame: 0, pairsSame: 0,
    whole: 0, projectedOnly: 0, outsideAssets: 0 };
  function status(name, max) {
    const local = regular(root, name, max, true);
    const upstream = regular(original, name, max, true);
    if (!upstream) return local ? 'missing-original' : 'missing-both';
    if (!local) return 'missing-local';
    return readFileSync(local).equals(readFileSync(upstream)) ? 'same' : 'changed';
  }
  for (const row of sources) {
    if (!row.file.endsWith('.ts')) continue;
    if (!row.file.startsWith('assets/')) {
      ++stats.outsideAssets;
      continue;
    }
    ++stats.compared;
    const script = status(row.file, 8 * MiB);
    const meta = status(row.file + '.meta', MiB);
    row.comparison = { script, meta };
    if (meta === 'same') ++stats.metaSame;
    if (script === 'same') {
      ++stats.same;
      if (meta === 'same') ++stats.pairsSame;
      if (row.whole.length) ++stats.whole;
      else ++stats.projectedOnly;
    } else if (script === 'changed') ++stats.changed;
    else ++stats.missing;
  }
  return stats;
}

// Inspect the modules reachable from the configured roots without executing
// game code or touching generated scripts, caches, source maps or assets.
// A host may supply omitted methods, so these findings are advisory.
export function auditProject(ts, folder, { source } = {}) {
  const project = rootPath(folder);
  const root = rootPath(path.join(project, 'CreatorScripts'));
  const components = checkedComponents(json(read(project, settingsFile, MiB)));
  // A file can be selected differently by different components. These are
  // compile-time inputs, not evidence of a method having run in Play.
  const files = new Map();
  let omittedCalls = 0, omittedImports = 0, omittedInstances = 0, omittedState = 0, omittedLocals = 0;
  const entries = components.map(({ className, entry, redirects, projections, strictProjectionImports }) => {
    const classes = [], imports = [], instances = [], state = [], locals = [], mappings = [];
    const graph = compileGraph(ts, {
      root, entry, redirects, projections, strictProjectionImports,
      sourceMap: true, maxModules: 1024, maxBytes: 8 * MiB,
      inspectRedirect: item => mappings.push(item),
      inspectLocal: item => { locals.push(item); ++omittedLocals; },
      inspectState: item => { state.push(item); ++omittedState; },
      inspectInstance: item => { instances.push(item); ++omittedInstances; },
      inspectImport: item => { imports.push(item); ++omittedImports; },
      inspectProjection: item => {
        classes.push(item);
        omittedCalls += item.omittedCalls.length;
      },
    });
    for (const file of graph.files) {
      if (!files.has(file)) files.set(file, { file, whole: [], projected: [] });
      const usages = files.get(file);
      (graph.modules[file].partial ? usages.projected : usages.whole).push(className ?? entry);
    }
    return { className, entry, modules: graph.files.length, classes, imports, instances, state, locals, redirects: mappings };
  });
  const sources = [...files.keys()].sort().map(file => files.get(file));
  const report = { entries, sources, modules: files.size, omittedCalls, omittedImports, omittedInstances, omittedState, omittedLocals };
  if (source !== undefined) report.comparison = compareSources(root, rootPath(source), sources);
  return report;
}

function plan(folder) {
  const project = rootPath(folder);
  const root = rootPath(path.join(project, 'CreatorScripts'));
  const { id, settings, resources, registry } = configuration(project);
  const components = checkedComponents(settings);
  requireResourceRoots(components, resources);
  requireRegisteredSprites(resources, registry);
  const seen = new Set();
  const outputs = components.map(settings => {
    const filename = 'assets/' + scriptPath(settings.script);
    if (seen.has(filename.toLowerCase())) throw new Error('Duplicate output ' + filename);
    seen.add(filename.toLowerCase());
    return { settings, filename };
  });
  return { project, root, id, resources, outputs };
}

function checkInputs(project, id, view) {
  if (configuration(project).id !== id ||
      (view && snapshot(rootPath(path.join(project, 'CreatorScripts')), id)?.revision !== view.revision)) {
    throw new Error('TypeScript inputs changed during compilation. Retry Play or Build.');
  }
}

// Recompile from source in memory. Checking only project vs Player would
// accept two identical stale outputs. Do not read the incremental stamp or
// publish JS / source maps, even if a checked file is missing or hand edited.
export function verifyProject(ts, folder, { player } = {}) {
  const { project, root, id, resources, outputs } = plan(folder);
  const packaged = player === undefined ? null : rootPath(player);
  if (packaged) regular(packaged, 'build-manifest.ron', 64 * MiB);
  const view = snapshot(root, id);
  function hash(dir, name, limit) {
    const file = regular(dir, name, limit, true);
    return file ? sha256(readFileSync(file)) : null;
  }
  const entries = outputs.map(({ settings, filename }) => {
    const { files, sourceMap } = compileComponent(ts, root, settings, resources);
    const expected = sourceMap.sha256;
    const editor = hash(project, filename, 4 * MiB);
    const row = { className: settings.className, filename, modules: files.length,
      expected, editor, editorMatches: editor === expected };
    if (packaged) {
      row.player = hash(packaged, filename, 4 * MiB);
      row.playerMatches = row.player === expected;
      const meta = hash(project, filename + '.meta', MiB);
      row.metaMatches = meta !== null && meta === hash(packaged, filename + '.meta', MiB);
    }
    return row;
  });
  checkInputs(project, id, view);
  const mismatches = entries.filter(e => !e.editorMatches ||
    (packaged && (!e.playerMatches || !e.metaMatches))).length;
  return { entries, mismatches };
}

export function compileProject(compiler, folder) {
  const { project, root, id, resources, outputs } = plan(folder);
  const view = snapshot(root, id);
  const incremental = cache(project, view);
  let modules = 0, reused = 0, ts;
  const changes = [];
  const active = new Set();
  const compiled = [];
  // Build everything before touching a generated file. Each publication is
  // atomic and guarded against concurrent modifications and hand-edited JS.
  for (const { settings, filename } of outputs) {
    const dest = regular(project, filename, 4 * MiB);
    const previous = readFileSync(dest, 'utf8');
    checkGenerated(previous, filename);
    const meta = regular(project, filename + '.meta', MiB, true);
    const metadata = meta ? sha256(readFileSync(meta)) : null;
    const hit = incremental.hit(filename, previous, metadata);
    if (hit) {
      active.add(sha256(previous));
      modules += hit;
      reused++;
      continue;
    }
    ts ??= typeof compiler === 'function' ? compiler() : compiler;
    const { output, files, sourceMap } = compileComponent(ts, root, settings, resources);
    active.add(sourceMap.sha256);
    compiled.push({ filename, files, sourceMap, metadata });
    modules += files.length;
    if (previous !== output) changes.push({ dest, filename, previous, output });
  }
  const staged = [];
  try {
    for (const item of changes) {
      const file = item.dest + '.tmp-' + randomUUID();
      writeFileSync(file, item.output, { flag: 'wx' });
      staged.push({ file, ...item });
    }
    if (compiled.length) checkInputs(project, id, view);
    for (const { file, dest, filename, previous, output } of staged) {
      const current = read(project, filename, 4 * MiB);
      if (current === output) continue;
      if (current !== previous) throw new Error('Script changed while compiling ' + filename);
      renameSync(file, dest);
    }
  } finally {
    for (const { file } of staged) {
      try { unlinkSync(file); } catch (error) { if (error.code !== 'ENOENT') throw error; }
    }
  }
  for (const item of compiled) incremental.record(item.filename, item.files, item.sourceMap, item.metadata);
  if (compiled.length) incremental.save();
  for (const { previous } of changes) if (!active.has(sha256(previous))) retireMap(project, previous);
  return { modules, components: outputs.length, changed: changes.length, reused };
}
