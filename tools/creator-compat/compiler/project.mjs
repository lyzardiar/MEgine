import { lstatSync, readFileSync, realpathSync, renameSync, writeFileSync, unlinkSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
import path from 'node:path';
import { bundle, checkGenerated } from './bundle.mjs';
import { publishSidecar } from './sidecars.mjs';
import { scanBindings, scanFields } from './bindings.mjs';

const MiB = 1024 * 1024;
const settingsFile = 'ProjectSettings/CreatorScripts.json';
const resourcesFile = 'Migration/script-resources.json';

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
  const { source, className, ownerComponent, sceneFields = [], script, ...runtime } = options;
  scriptPath(script);
  if (!source.endsWith('.ts')) throw new Error('Expected a component .ts source');
  const { uuid } = json(read(root, source + '.meta', 65536));
  const scan = scanBindings(ts, { source: read(root, source, 4 * MiB), uuid, objects, className, ownerComponent });
  const settings = { ...runtime, script, className, source, bindings: scan.bindings };
  const compiled = compileComponent(ts, root, settings, {});
  const sidecar = '(\n    schema_version: 2,\n    guid: ((' + scan.guidBytes.join(', ') +
    ')),\n    importer: Script,\n)\n';
  const behaviour = {
    ownerComponent: scan.ownerComponent, script, guidBytes: scan.guidBytes, sceneFields,
    entityFields: scan.bindings.map(({ name, sourceNode }) => ({ name, target: { reference: name, sourceNode } })),
  };
  return { settings, behaviour, sidecar, ...compiled };
}

function compileComponent(ts, root, settings, resources) {
  const { bindings, source, className } = settings;
  const fields = scanFields(ts, read(root, source, 4 * MiB), className);
  if (fields.size !== bindings.length || bindings.some(({ name, type }) => fields.get(name) !== type)) {
    throw new Error('Serialized properties changed in ' + source + '. Rebind the component before building.');
  }
  const result = bundle(ts, root, settings, resources);
  if (!result.files.includes(source)) throw new Error('Entry does not load component ' + source);
  return result;
}

export function compileProject(ts, folder) {
  const project = rootPath(folder);
  const root = rootPath(path.join(project, 'CreatorScripts'));
  const { schemaVersion, components } = json(read(project, settingsFile, MiB));
  if (schemaVersion !== 1 || !Array.isArray(components) || !components.length || components.length > 64) {
    throw new Error('Unsupported or empty ' + settingsFile);
  }
  const table = regular(project, resourcesFile, 4 * MiB, true);
  const resources = table ? json(readFileSync(table, 'utf8')) : {};
  const seen = new Set();
  let modules = 0;
  const changes = [];
  const maps = new Map();
  // Build everything before touching a generated file. Each publication is
  // atomic and guarded against concurrent modifications and hand-edited JS.
  for (const settings of components) {
    const filename = 'assets/' + scriptPath(settings.script);
    if (seen.has(filename.toLowerCase())) throw new Error('Duplicate output ' + filename);
    seen.add(filename.toLowerCase());
    const dest = regular(project, filename, 4 * MiB);
    const previous = readFileSync(dest, 'utf8');
    checkGenerated(previous, filename);
    const { output, files, sourceMap } = compileComponent(ts, root, settings, resources);
    maps.set(sourceMap.sha256, JSON.stringify(sourceMap));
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
  for (const [id, text] of maps) publishSidecar(project, id, text);
  return { modules, components: components.length, changed: changes.length };
}
