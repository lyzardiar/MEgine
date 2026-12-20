import { projectTypes } from './type-context.mjs';

// Use the original definitions for type inference and the masked input to
// identify executable call sites. Omitted code must not create dependencies.
export function inspectInstanceCalls(ts, sources, resolve, classes, report) {
  if (!classes.size) return;
  const types = projectTypes(ts, sources, resolve);
  const missing = new Map();
  const names = new Set();
  for (const [id, selected] of classes) {
    const file = types.file(id);
    const declaration = file.statements.find(node =>
      ts.isClassDeclaration(node) && node.name?.text === selected.className);
    const kept = new Set(selected.members);
    for (const method of declaration.members) {
      if (!ts.isMethodDeclaration(method) || !method.body ||
          ts.isPrivateIdentifier(method.name) || kept.has(method.name.text) ||
          method.modifiers?.some(m => m.kind === ts.SyntaxKind.StaticKeyword)) continue;
      names.add(method.name.text);
      missing.set(method, { file: id, className: selected.className, method: method.name.text });
    }
  }
  if (!missing.size) return;

  for (const [id, { input }] of sources) {
    const file = types.file(id);
    if (!file) continue;
    function inspect(expr) {
      while (ts.isParenthesizedExpression(expr) || ts.isAsExpression(expr) ||
             ts.isNonNullExpression(expr) || ts.isTypeAssertionExpression(expr)) expr = expr.expression;
      const key = ts.isPropertyAccessExpression(expr) ? expr.name :
        ts.isElementAccessExpression(expr) && ts.isStringLiteralLike(expr.argumentExpression) ?
          expr.argumentExpression : undefined;
      if (!key || !names.has(key.text)) return;
      const start = key.getStart(file);
      if (input[start] !== file.text[start]) return;
      const symbol = types.checker.getSymbolAtLocation(key);
      const method = symbol?.valueDeclaration;
      const candidate = missing.get(method);
      if (!candidate) return;
      // localCalls already handles calls on the same class's own this.
      if (expr.expression.kind === ts.SyntaxKind.ThisKeyword && method.parent ===
          ts.findAncestor(expr, ts.isClassLike)) return;
      const at = file.getLineAndCharacterOfPosition(start);
      report({ ...candidate, location: id + ':' + (at.line + 1) + ':' + (at.character + 1) });
    }
    function visit(node) {
      if (ts.isCallExpression(node)) inspect(node.expression);
      ts.forEachChild(node, visit);
    }
    visit(file);
  }
}
