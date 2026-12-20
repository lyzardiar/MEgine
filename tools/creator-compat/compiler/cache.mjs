import { readdirSync, readFileSync, lstatSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import path from 'node:path';
import { sha256 } from './bundle.mjs';
import { loadSidecar, publishSidecar } from './sidecars.mjs';

const tools = fileURLToPath(new URL('..', import.meta.url));
const identity = value => sha256(JSON.stringify(value));

function compilerIdentity() {
  const files = ['package.json', 'package-lock.json', 'cli.mjs',
    createRequire(import.meta.url).resolve('typescript/package.json')];
  for (const dir of ['compiler', 'runtime']) {
    for (const file of readdirSync(path.join(tools, dir)).sort()) {
      if (file.endsWith('.mjs')) files.push(dir + '/' + file);
    }
  }
  return identity([process.version, process.platform,
    ...files.map(file => [path.basename(file), sha256(readFileSync(path.resolve(tools, file)))])]);
}

// A new .ts can shadow an existing .js or index module. Include the full name
// inventory, but only invalidate users of a module when its contents change.
// This opt-in directory is the importer's bounded copy, not the source project.
export function snapshot(root, configuration) {
  const sources = new Map();
  let entries = 0, bytes = 0;
  function visit(dir, prefix, depth) {
    if (depth > 64) return false;
    for (const name of readdirSync(dir).sort()) {
      if (++entries > 8192) return false;
      const file = path.join(dir, name);
      const info = lstatSync(file);
      if (info.isSymbolicLink()) return false;
      if (info.isDirectory()) {
        if (!visit(file, prefix + name + '/', depth + 1)) return false;
      } else if (/\.(?:ts|js|json)(?:\.meta)?$/i.test(name)) {
        bytes += info.size;
        if (!info.isFile() || bytes > 32 * 1024 * 1024) return false;
        sources.set(prefix + name, sha256(readFileSync(file)));
      }
    }
    return true;
  }
  // Larger trees can still use the normal graph compiler and its own limits.
  if (!visit(root, '', 0)) return null;
  const id = identity([configuration, compilerIdentity(), [...sources.keys()]]);
  return { id, sources, revision: identity([id, ...sources.values()]) };
}

function dependencyKey(view, files) {
  if (!Array.isArray(files) || !files.length || files.length > 1024 ||
      files.some(file => !view.sources.has(file))) return;
  return identity([view.id, ...files.map(file => [file, view.sources.get(file), view.sources.get(file + '.meta')])]);
}

export function cache(project, view) {
  let previous;
  const next = Object.create(null);
  if (view) {
    try { previous = JSON.parse(loadSidecar(project, 'stamp')); } catch { /* Cold start. */ }
  }
  return {
    hit(name, previousJS, metadata) {
      const item = previous?.id === view?.id && previous?.outputs?.[name];
      if (!view || !item || item.js !== sha256(previousJS) || item.meta !== metadata) return;
      const key = dependencyKey(view, item.files);
      if (!key || item.key !== key) return;
      const map = loadSidecar(project, item.js);
      if (!map || item.map !== sha256(map)) return;
      next[name] = item;
      return item.files.length;
    },
    record(name, files, map, metadata) {
      const text = JSON.stringify(map);
      if (!publishSidecar(project, map.sha256, text) || !view) return;
      const key = dependencyKey(view, files);
      if (key) next[name] = { files, key, js: map.sha256, map: sha256(text), meta: metadata };
    },
    save() {
      if (view) publishSidecar(project, 'stamp', JSON.stringify({ id: view.id, outputs: next }));
    },
  };
}
