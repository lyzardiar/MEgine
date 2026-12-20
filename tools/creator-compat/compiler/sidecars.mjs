import { randomUUID } from 'node:crypto';
import { lstatSync, mkdirSync, readFileSync, renameSync, unlinkSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { sha256 } from './bundle.mjs';

const limit = 8 * 1024 * 1024;

// Keep source locations outside Library/Cache, which is staged into players.
// Never follow a project-supplied link to store a map or its compilation stamp.
function localDirectory(project, create) {
  let dir = project;
  for (const name of ['Library', 'CreatorSourceMaps']) {
    dir = path.join(dir, name);
    if (create) {
      try { mkdirSync(dir); } catch (error) { if (error.code !== 'EEXIST') throw error; }
    }
    const info = lstatSync(dir, { throwIfNoEntry: false });
    if (!info?.isDirectory() || info.isSymbolicLink()) return;
  }
  return dir;
}
function regular(file) {
  const stat = lstatSync(file, { throwIfNoEntry: false });
  return !stat || (stat.isFile() && stat.nlink === 1 && stat.size <= limit);
}

export function loadSidecar(project, id) {
  if (!/^(?:stamp|[0-9a-f]{64})$/.test(id)) return;
  try {
    const dir = localDirectory(project, false);
    if (!dir) return;
    const file = path.join(dir, id + '.json');
    if (regular(file)) return readFileSync(file, 'utf8');
  } catch { /* A clean checkout or corrupt cache is always a miss. */ }
}

export function publishSidecar(project, id, text) {
  if (!/^(?:stamp|[0-9a-f]{64})$/.test(id) || Buffer.byteLength(text) > limit) return false;
  try {
    const dir = localDirectory(project, true);
    if (!dir) return false;
    const file = path.join(dir, id + '.json');
    if (!regular(file)) return false;
    if (loadSidecar(project, id) === text) return true;
    const tmp = file + '.tmp-' + randomUUID();
    writeFileSync(tmp, text, { flag: 'wx' });
    try {
      if (dir !== localDirectory(project, false) || !regular(file)) return false;
      renameSync(tmp, file);
      return true;
    } finally {
      try { unlinkSync(tmp); } catch (error) { if (error.code !== 'ENOENT') throw error; }
    }
  } catch { return false; } // Debug metadata is optional. Keep Play available.
}

// Retire only a map which the replaced JS authenticated. Existing VMs keep
// their own frozen mapping in memory. Leave every unrelated file untouched.
export function retireMap(project, previous) {
  const expected = /^\/\/ TS mappings sha256=([a-f0-9]{64})$/m.exec(previous)?.[1];
  if (!expected) return;
  const id = sha256(previous);
  try {
    const map = JSON.parse(loadSidecar(project, id));
    if (map.version !== 1 || map.sha256 !== id || sha256(JSON.stringify(map.modules)) !== expected) return;
    const dir = localDirectory(project, false);
    if (!dir) return;
    const file = path.join(dir, id + '.json');
    if (regular(file)) unlinkSync(file);
  } catch { /* Interrupted/missing debug maps need no recovery. */ }
}
