import { SourceMap } from 'node:module';

// Inspect only static uses of a module-level require left in the output
// by TypeScript. Type-only and unused imports have already disappeared.
export function projectedReads(ts, file, deps, projections, reads) {
  const imports = new Map();
  for (const statement of file.statements) {
    if (!ts.isVariableStatement(statement)) continue;
    for (const binding of statement.declarationList.declarations) {
      let call = binding.initializer;
      if (!ts.isIdentifier(binding.name) || !call || !ts.isCallExpression(call)) continue;
      if (ts.isIdentifier(call.expression) && ['__importDefault', '__importStar'].includes(call.expression.text)
          && call.arguments.length === 1) call = call.arguments[0];
      if (!ts.isCallExpression(call) || !ts.isIdentifier(call.expression) || call.expression.text !== 'require'
          || call.arguments.length !== 1 || !ts.isStringLiteralLike(call.arguments[0])) continue;
      const id = deps[call.arguments[0].text];
      if (Object.hasOwn(projections, id)) imports.set(binding.name.text, { id, binding, uses: [] });
    }
  }
  if (!imports.size) return;

  // A handwritten require or a namespace can be shadowed. Skip an ambiguous
  // binding instead of rejecting a legitimate local variable with that name.
  function shadow(name, declaration) {
    if (ts.isIdentifier(name)) {
      const match = imports.get(name.text);
      if (match && declaration !== match.binding) imports.delete(name.text);
    } else if (ts.isBindingPattern(name)) {
      for (const elem of name.elements) if (elem.name) shadow(elem.name, declaration);
    }
  }
  function property(node) {
    if (ts.isPropertyAccessExpression(node)) return node.name.text;
    if (ts.isElementAccessExpression(node) && (ts.isStringLiteralLike(node.argumentExpression) || ts.isNumericLiteral(node.argumentExpression))) {
      return node.argumentExpression.text;
    }
  }
  function visit(node, parent, container) {
    if (node.name && (ts.isParameter(node) || ts.isVariableDeclaration(node) ||
        ts.isFunctionDeclaration(node) || ts.isFunctionExpression(node) || ts.isClassLike(node))) {
      shadow(node.name, node);
    }
    if (node.expression && ts.isIdentifier(node.expression)) {
      const match = imports.get(node.expression.text);
      if (match) {
        const name = property(node);
        if (name !== undefined && name !== '__esModule') {
          const pos = file.getLineAndCharacterOfPosition(node.getStart(file));
          const key = parent?.expression === node ? property(parent) : undefined;
          const called = key !== undefined && container?.expression === parent && ts.isCallExpression(container);
          match.uses.push({ name, key, called, file: file.fileName, ...pos });
        }
      }
    }
    ts.forEachChild(node, child => visit(child, node, parent));
  }
  visit(file);
  for (const { id, uses } of imports.values()) {
    for (const use of uses) reads.push({ id, ...use });
  }
}

function location(use, modules) {
  const { file, line, character } = use;
  const map = modules[file].map;
  if (map) {
    const original = new SourceMap(map).findEntry(line, character);
    if (original?.originalLine != null) {
      return file + ':' + (original.originalLine + 1) + ':' + (original.originalColumn + 1);
    }
  }
  return file + ':' + (line + 1) + ':' + (character + 1) + ' (emitted JS)';
}

// A projected method may also be supplied by the host. Keep this
// diagnostic separate from required exports and excluded table keys.
export function inspectProjectedCalls(reads, exports, modules, report) {
  for (const use of reads) {
    const api = exports.get(use.id);
    if (use.called && api?.name === use.name && api.omitted.has(use.key)) {
      report({ location: location(use, modules), file: use.id, name: use.name, method: use.key });
    }
  }
}

export function checkProjectedReads(reads, published, modules) {
  for (const use of reads) {
    const { id, name, key } = use;
    if (!published.get(id)?.has(name)) {
      throw new Error(location(use, modules) + ' reads missing export ' + name + ' from projected module ' + id);
    }
    const removed = published.get(id).get(name);
    if (key !== undefined && removed?.has(key)) {
      throw new Error(location(use, modules) + ' reads excluded key ' + name + '.' + key + ' from projected module ' + id);
    }
  }
}
