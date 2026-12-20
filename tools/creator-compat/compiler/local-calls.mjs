// Follow only calls whose receiver is lexically this. An arrow retains
// that receiver. Nested functions, object methods and classes do not.
export function localCalls(ts, file, declaration, wanted, follow, hostMethods) {
  const methods = new Map();
  const members = new Map();
  const isStatic = node => node.modifiers?.some(m => m.kind === ts.SyntaxKind.StaticKeyword) ?? false;
  for (const member of declaration.members) {
    const name = ts.isConstructorDeclaration(member) ? 'constructor' : member.name?.text;
    if (name === undefined) continue;
    if (!members.has(name)) members.set(name, []);
    members.get(name).push(member);
    if (ts.isMethodDeclaration(member) && member.body && !ts.isPrivateIdentifier(member.name)) {
      methods.set(name, isStatic(member));
    }
  }

  function unwrap(expr) {
    while (ts.isParenthesizedExpression(expr) || ts.isAsExpression(expr) ||
           ts.isTypeAssertionExpression(expr) || ts.isNonNullExpression(expr) ||
           ts.isSatisfiesExpression(expr)) expr = expr.expression;
    return expr;
  }
  const calls = [];
  // A Set visits appended members once, including in recursive call graphs.
  for (const caller of wanted) {
    for (const member of members.get(caller) ?? []) {
      const visit = node => {
        if (ts.isClassLike(node) || (ts.isFunctionLike(node) && !ts.isArrowFunction(node)) ||
            ts.isTypeNode(node) || ts.isDecorator(node)) return;
        if (ts.isCallExpression(node)) {
          const expr = unwrap(node.expression);
          const key = ts.isPropertyAccessExpression(expr) ? expr.name :
            ts.isElementAccessExpression(expr) && ts.isStringLiteralLike(expr.argumentExpression)
              ? expr.argumentExpression : null;
          if (key && unwrap(expr.expression).kind === ts.SyntaxKind.ThisKeyword &&
              methods.get(key.text) === isStatic(member)) {
            const pos = file.getLineAndCharacterOfPosition(key.getStart(file));
            calls.push({ caller, method: key.text, line: pos.line + 1, column: pos.character + 1 });
            if (follow && !hostMethods?.has(key.text)) wanted.add(key.text);
          }
        }
        ts.forEachChild(node, visit);
      };
      if (member.initializer) visit(member.initializer);
      for (const parameter of member.parameters ?? []) if (parameter.initializer) visit(parameter.initializer);
      if (member.body) visit(member.body);
    }
  }
  return calls;
}
