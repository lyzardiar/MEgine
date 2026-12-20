import { readFileSync } from 'node:fs';
import path from 'node:path';

// The audit needs the original types, including type-only imports erased by
// transpilation. Restrict TypeScript to the sources already admitted by the
// graph and a fixed set of declarations from the tool's own compiler.
const base = '/project/';
const libraries = ['es5', 'es2015.core', 'es2015.collection', 'es2015.iterable', 'es2015.promise'];

export function projectTypes(ts, sources, resolve) {
  const options = {
    target: ts.ScriptTarget.ES2016, module: ts.ModuleKind.CommonJS,
    experimentalDecorators: true, noLib: true, types: [], noEmit: true,
  };
  const files = new Map();
  for (const [id, { source }] of sources) {
    if (id.endsWith('.ts')) files.set(base + id, source);
  }
  const dir = path.dirname(ts.getDefaultLibFilePath(options));
  for (const library of libraries) {
    const name = 'lib.' + library + '.d.ts';
    files.set('/library/' + name, readFileSync(path.join(dir, name), 'utf8'));
  }
  const host = {
    fileExists: name => files.has(name),
    readFile: name => files.get(name),
    getSourceFile(name, target) {
      if (files.has(name)) return ts.createSourceFile(name, files.get(name), target, true);
    },
    resolveModuleNames(names, containing) {
      return names.map(name => {
        if (!containing.startsWith(base)) return;
        const id = resolve(name, containing.slice(base.length));
        if (id && files.has(base + id)) return { resolvedFileName: base + id, extension: ts.Extension.Ts };
      });
    },
    getDefaultLibFileName: () => '/library/lib.es5.d.ts',
    getCurrentDirectory: () => base,
    getCanonicalFileName: name => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => '\n',
    writeFile() { throw new Error('The script audit is read-only'); },
  };
  const program = ts.createProgram([...files.keys()], options, host);
  return {
    checker: program.getTypeChecker(),
    file: id => program.getSourceFile(base + id),
    id: file => file.fileName.startsWith(base) ? file.fileName.slice(base.length) : undefined,
  };
}
