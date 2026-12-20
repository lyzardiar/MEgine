// Creator @property describes serialized fields. The importer reads it from
// the original file. A projected class does not retain top-level destructuring
// helpers, and evaluating the decorator options could load omitted code.
export function creatorProperties(ts, file) {
  const sources = new Set();
  const aliases = new Set();
  for (const node of file.statements) {
    if (!ts.isImportDeclaration(node) || node.moduleSpecifier.text !== 'cc' ||
        !node.importClause || node.importClause.isTypeOnly) continue;
    const bindings = node.importClause.namedBindings;
    if (!bindings) continue;
    if (ts.isNamespaceImport(bindings)) {
      sources.add(bindings.name.text + '._decorator');
    } else {
      for (const item of bindings.elements) {
        if (!item.isTypeOnly && (item.propertyName ?? item.name).text === '_decorator') {
          sources.add(item.name.text);
        }
      }
    }
  }
  for (const node of file.statements) {
    if (!ts.isVariableStatement(node) || !(node.declarationList.flags & ts.NodeFlags.Const)) continue;
    for (const binding of node.declarationList.declarations) {
      if (!ts.isObjectBindingPattern(binding.name) || !binding.initializer ||
          !sources.has(binding.initializer.getText(file))) continue;
      for (const part of binding.name.elements) {
        if (ts.isIdentifier(part.name) && !part.dotDotDotToken && !part.initializer &&
            (part.propertyName ?? part.name).text === 'property') aliases.add(part.name.text);
      }
    }
  }
  return decorator => {
    const expr = decorator.expression;
    const fn = ts.isCallExpression(expr) ? expr.expression : expr;
    if (ts.isIdentifier(fn)) return aliases.has(fn.text);
    return ts.isPropertyAccessExpression(fn) && fn.name.text === 'property' &&
      sources.has(fn.expression.getText(file));
  };
}
