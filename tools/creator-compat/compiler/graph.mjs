import { lstatSync, readFileSync, realpathSync } from 'node:fs';
import path from 'node:path';
import { projectedReads, checkProjectedReads, inspectProjectedCalls } from './projected-imports.mjs';
import { inspectMemberUses } from './instance-calls.mjs';
import { projectClass } from './projection.mjs';
import { declarations } from './navigation.mjs';
import { createHash } from 'node:crypto';

const reserved = new Set([...Object.getOwnPropertyNames(Object.prototype), 'prototype']);
const extensions = ['.ts', '.js', '.json'];

// Keep IDs portable even when the build host accepts Windows device names or ADS.
function checkName(name) {
  if (typeof name !== 'string' || !name || name.length > 4096 ||
      /[\x00-\x1f\x7f\\:*?"<>|]/.test(name) ||
      name.split('/').some(part => !part || reserved.has(part) || part.toLowerCase() === 'node_modules' ||
        (part !== '.' && part !== '..' && /[. ]$/.test(part)) ||
        /^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(part))) {
    throw new Error('Unsafe module name ' + JSON.stringify(name));
  }
}

function projectId(name, from) {
  checkName(name);
  const parts = name.split('/');
  if (from === undefined && parts.includes('..')) {
    throw new Error('Invalid project path ' + name);
  }
  const id = path.posix.join(from === undefined ? '.' : path.posix.dirname(from), name);
  if (id === '.' || id === '..' || id.startsWith('../') || /\.d\.ts$/i.test(id)) {
    throw new Error('Invalid project path ' + name);
  }
  return id;
}

function* candidates(id) {
  if (extensions.includes(path.posix.extname(id))) {
    yield id;
    if (id.endsWith('.js')) yield id.slice(0, -3) + '.ts';
    return;
  }
  for (const ext of extensions) yield id + ext;
  for (const ext of extensions) yield id + '/index' + ext;
}

function projectFiles(root) {
  const directory = path.resolve(root);
  if (!lstatSync(directory).isDirectory()) throw new Error('Expected a project directory without symlinks');
  const base = realpathSync.native(directory);
  const directories = new Set();
  return id => {
    let file = base;
    const parts = id.split('/');
    for (const [index, part] of parts.entries()) {
      file = path.join(file, part);
      if (directories.has(file)) continue;
      const stat = lstatSync(file, { throwIfNoEntry: false });
      if (!stat) return;
      if (stat.isSymbolicLink()) throw new Error('Symlink or junction in module path ' + id);
      if (stat.isDirectory()) directories.add(file);
      else if (index !== parts.length - 1) return;
      else {
        if (!stat.isFile()) throw new Error('Expected a regular file for ' + id);
        // Use the actual casing on Windows so differently cased imports share one module.
        const relative = path.relative(base, realpathSync.native(file)).split(path.sep).join('/');
        return { id: projectId(relative), file, size: stat.size };
      }
    }
  };
}

function transpile(ts, id, source, sourceMap) {
  if (id.endsWith('.json')) {
    JSON.parse(source);
    // Parsing at runtime preserves JSON keys such as "__proto__" as data properties.
    return { code: 'module.exports = JSON.parse(' + JSON.stringify(source) + ');\n' };
  }
  let symbols;
  const result = ts.transpileModule(source, {
    transformers: sourceMap ? { before: [() => file => {
      symbols = declarations(ts, file);
      return file;
    }] } : undefined,
    fileName: id,
    reportDiagnostics: true,
    compilerOptions: {
      target: ts.ScriptTarget.ES2016,
      module: ts.ModuleKind.CommonJS,
      experimentalDecorators: true,
      useDefineForClassFields: false,
      esModuleInterop: true,
      allowJs: true,
      sourceMap,
      inlineSources: false,
      newLine: ts.NewLineKind.LineFeed,
    },
  });
  const errors = result.diagnostics.filter(d => d.category === ts.DiagnosticCategory.Error);
  if (errors.length) {
    throw new Error(errors.map(d => {
      const position = d.file && d.start !== undefined ? location(d.file, d.start) : id;
      return position + ' TS' + d.code + ' ' + ts.flattenDiagnosticMessageText(d.messageText, '\n');
    }).join('\n'));
  }
  if (!sourceMap) return { code: result.outputText };
  // A factory is part of a larger file. Its standalone URL would point at the
  // wrong location. Keep only relative source IDs and the v3 mapping data.
  const code = result.outputText.replace(/\/\/# sourceMappingURL=[^\r\n]*\n?$/, '');
  const { names, mappings } = JSON.parse(result.sourceMapText);
  return { code, symbols, map: { version: 3, sources: ['CreatorScripts/' + id], names, mappings } };
}

function location(file, offset) {
  const { line, character } = file.getLineAndCharacterOfPosition(offset);
  return file.fileName + ':' + (line + 1) + ':' + (character + 1);
}

// Only emitted imports can load modules. This excludes type-only imports and
// avoids mistaking strings, comments or unrelated object methods for require().
function dependencies(ts, id, code, resolve, projections, reads) {
  const deps = {};
  const file = ts.createSourceFile(id, code, ts.ScriptTarget.ES2016, false, ts.ScriptKind.JS);
  function visit(node, parent) {
    if (ts.isIdentifier(node) && node.text === 'require' &&
        (parent.name !== node || ts.isShorthandPropertyAssignment(parent))) {
      const at = location(file, node.getStart(file)) + ' (emitted JS)';
      if (!ts.isCallExpression(parent) || parent.expression !== node ||
          parent.arguments.length !== 1 || !ts.isStringLiteralLike(parent.arguments[0])) {
        throw new Error(at + ' Dynamic or indirect require is unsupported');
      }
      const spec = parent.arguments[0].text;
      if (!Object.hasOwn(deps, spec)) {
        try {
          deps[spec] = resolve(spec, id);
        } catch (error) {
          throw new Error(at + ' require(' + JSON.stringify(spec) + ') ' + error.message, { cause: error });
        }
      }
    }
    ts.forEachChild(node, child => visit(child, node));
  }
  visit(file);
  if (reads) projectedReads(ts, file, deps, projections, reads);
  return deps;
}

export function compileGraph(ts, {
  root, entry, redirects = {}, projections = {}, strictProjectionImports = false, externals = ['cc', 'cc/env', '@mengine/creator'],
  maxModules = 4096, maxBytes = 64 * 1024 * 1024, sourceMap = false, inspectProjection, inspectImport, inspectInstance, inspectState, inspectLocal, inspectRedirect,
}) {
  for (const [name, limit] of Object.entries({ maxModules, maxBytes })) {
    if (!Number.isSafeInteger(limit) || limit < 1) throw new Error('Invalid ' + name);
  }
  if (!projections || typeof projections !== 'object' || Array.isArray(projections)) {
    throw new Error('Expected a map of TypeScript class projections');
  }
  if (typeof strictProjectionImports !== 'boolean') throw new Error('Expected boolean strictProjectionImports');
  const selected = new Map();
  for (const [file, selection] of Object.entries(projections)) {
    if (projectId(file) !== file || !file.endsWith('.ts')) throw new Error('Invalid projection path ' + file);
    selected.set(file, selection);
  }
  const lookup = projectFiles(root);
  const aliases = new Map();
  const applied = inspectRedirect ? new Set() : null;
  for (const [key, target] of Object.entries(redirects)) {
    aliases.set(projectId(key), projectId(target));
  }
  const external = new Set(externals.map(name => projectId(name)));
  const queue = new Map();
  const modules = {};
  const reads = strictProjectionImports || inspectImport ? [] : null, published = new Map();
  const classes = new Map();
  const originals = inspectInstance || inspectState || inspectLocal ? new Map() : null;
  const selections = new Map();
  const inspect = inspectImport || originals ? (item, surface) => {
    if (inspectImport) classes.set(item.file, surface);
    if (originals) selections.set(item.file, item);
    inspectProjection?.(item);
  } : inspectProjection;
  let total = 0;

  // Type checking can resolve imports that were removed from the emitted
  // program. Only count aliases followed by actual dependency discovery.
  function redirectTarget(key, discover) {
    if (discover) applied?.add(key);
    return aliases.get(key);
  }

  function enqueue(id, discover = true) {
    const visited = new Set();
    redirect: while (!visited.has(id)) {
      visited.add(id);
      for (const candidate of candidates(id)) {
        if (aliases.has(candidate)) {
          id = redirectTarget(candidate, discover);
          continue redirect;
        }
        if (queue.has(candidate)) return candidate;
        if (!discover) continue;
        const source = lookup(candidate);
        if (!source) continue;
        if (aliases.has(source.id)) {
          id = redirectTarget(source.id, discover);
          continue redirect;
        }
        if (!queue.has(source.id)) {
          if (queue.size >= maxModules) throw new Error('Exceeded maxModules at ' + source.id);
          total += source.size;
          if (total > maxBytes) throw new Error('Exceeded maxBytes at ' + source.id);
          queue.set(source.id, source.file);
        }
        return source.id;
      }
      throw new Error('Cannot resolve project module ' + id);
    }
    throw new Error('Circular redirect for ' + id);
  }

  function resolve(spec, from, discover = true) {
    if (spec === '.' || spec === '..') spec += '/';
    if (spec.endsWith('/')) spec += 'index';
    if (spec.startsWith('db://assets/')) return enqueue(projectId(spec.slice(5)), discover);
    if (spec.startsWith('assets/')) return enqueue(projectId(spec), discover);
    if (spec.startsWith('./') || spec.startsWith('../')) return enqueue(projectId(spec, from), discover);
    checkName(spec);
    if (aliases.has(spec)) return enqueue(redirectTarget(spec, discover), discover);
    if (external.has(spec)) return spec;
    throw new Error('Unsupported bare module ' + spec);
  }

  // Map iteration includes newly enqueued entries, so cycles and deep chains
  // do not recurse into another transpilation or read a file twice.
  const main = enqueue(projectId(entry));
  for (const [id, file] of queue) {
    try {
      const source = readFileSync(file, 'utf8').replace(/^\uFEFF/, '');
      // Read the current original file on each miss. Projected methods keep
      // their authored coordinates and imports still resolve from this ID.
      let input = source;
      if (selected.has(id)) {
        const exports = new Map();
        published.set(id, exports);
        input = projectClass(ts, id, source, selected.get(id), exports, inspect);
      }
      if (originals && id.endsWith('.ts')) {
        const rule = selected.get(id);
        const singleton = rule?.mode === 'defaultInstance' ? rule.instanceName : undefined;
        originals.set(id, { source, input, singleton });
      }
      const emitted = transpile(ts, id, input, sourceMap && id.endsWith('.ts'));
      if (emitted.map) {
        emitted.sourceHash = createHash('sha256').update(source).digest('hex');
        emitted.partial = selected.has(id);
      }
      selected.delete(id);
      const deps = id.endsWith('.json') ? {} : dependencies(ts, id, emitted.code, resolve, projections, reads);
      modules[id] = { ...emitted, deps };
    } catch (error) {
      throw new Error('Compiling ' + id + '\n' + error.message, { cause: error });
    }
  }
  if (selected.size) throw new Error('Unreachable projection ' + [...selected.keys()].join(', '));
  if (strictProjectionImports) checkProjectedReads(reads, published, modules);
  if (inspectImport) inspectProjectedCalls(reads, classes, modules, inspectImport);
  if (originals) {
    // Type-only or erased dependencies outside the admitted graph are unknown.
    // Never discover additional files for type checking.
    inspectMemberUses(ts, originals, (spec, from) => {
      try { return resolve(spec, from, false); } catch { return undefined; }
    }, selections, inspectInstance, inspectState, inspectLocal);
  }
  if (inspectRedirect) {
    for (const [from, to] of aliases) inspectRedirect({ from, to, applied: applied.has(from) });
  }
  return { entry: main, modules, files: [...queue.keys()] };
}
