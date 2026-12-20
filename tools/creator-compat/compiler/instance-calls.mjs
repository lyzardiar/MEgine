import { inspectLocalUses } from './omitted-locals.mjs';
import { projectTypes } from './type-context.mjs';

// Infer types from original declarations. Check only expressions in retained
// code. This is an advisory pass, never an instruction to run an initializer.
export function inspectMemberUses(ts, sources, resolve, classes, onCall, onState, onLocal) {
  if (!classes.size && !onLocal) return;
  const types = projectTypes(ts, sources, resolve);
  if (onLocal) inspectLocalUses(ts, types, sources, onLocal);
  if (!onCall && !onState) return;
  const missing = new Map();
  const names = new Set();
  for (const [id, selected] of classes) {
    const file = types.file(id);
    const declaration = file.statements.find(node =>
      ts.isClassDeclaration(node) && node.name?.text === selected.className);
    const kept = new Set(selected.members);
    for (const member of declaration.members) {
      const name = member.name?.text;
      if (!name || ts.isPrivateIdentifier(member.name) || kept.has(name)) continue;
      const base = { file: id, className: selected.className };
      if (onCall && ts.isMethodDeclaration(member) && member.body &&
          !member.modifiers?.some(m => m.kind === ts.SyntaxKind.StaticKeyword)) {
        missing.set(member, { ...base, method: name });
      } else if (onState && ((ts.isPropertyDeclaration(member) && member.initializer) ||
          (ts.isAccessor(member) && member.body))) {
        missing.set(member, { ...base, field: name, kind: ts.isAccessor(member) ? 'accessor' : 'initializer' });
      } else continue;
      names.add(name);
    }
  }
  if (!missing.size) return;

  function called(node) {
    let parent = node.parent;
    while (ts.isParenthesizedExpression(parent) || ts.isAsExpression(parent) ||
           ts.isNonNullExpression(parent) || ts.isTypeAssertionExpression(parent) ||
           ts.isSatisfiesExpression(parent)) {
      node = parent;
      parent = node.parent;
    }
    return ts.isCallExpression(parent) && parent.expression === node;
  }

  for (const [id, { input }] of sources) {
    const file = types.file(id);
    if (!file) continue;
    function inspect(expr, key) {
      if (!names.has(key.text)) return;
      const start = key.getStart(file);
      if (input[start] !== file.text[start]) return;
      const declaration = types.checker.getSymbolAtLocation(key)?.valueDeclaration;
      const candidate = missing.get(declaration);
      if (!candidate) return;
      if (candidate.method) {
        if (!called(expr)) return;
        // localCalls already handles calls on the same class's own this.
        if (expr.expression.kind === ts.SyntaxKind.ThisKeyword && declaration.parent ===
            ts.findAncestor(expr, ts.isClassLike)) return;
      }
      const at = file.getLineAndCharacterOfPosition(start);
      const report = candidate.method ? onCall : onState;
      report({ ...candidate, location: id + ':' + (at.line + 1) + ':' + (at.character + 1) });
    }
    function visit(node) {
      if (ts.isPropertyAccessExpression(node)) inspect(node, node.name);
      if (ts.isElementAccessExpression(node) && ts.isStringLiteralLike(node.argumentExpression)) {
        inspect(node, node.argumentExpression);
      }
      ts.forEachChild(node, visit);
    }
    visit(file);
  }
}
