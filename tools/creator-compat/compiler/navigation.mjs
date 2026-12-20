// Read TypeScript's existing pre-emit tree. It already reflects the selected
// class members, with the original line offsets preserved by projectClass.
export function declarations(ts, file) {
  const result = [];
  function add(node, name) {
    if (result.length === 512 || !name || name.length > 180) return;
    const line = file.getLineAndCharacterOfPosition(node.getStart(file)).line + 1;
    result.push({ name, line });
  }
  for (const stmt of file.statements) {
    if (stmt.modifiers?.some(m => m.kind === ts.SyntaxKind.DeclareKeyword)) continue;
    if (ts.isFunctionDeclaration(stmt) && stmt.body && stmt.name) add(stmt.name, stmt.name.text);
    const exported = stmt.modifiers?.some(m => m.kind === ts.SyntaxKind.ExportKeyword);
    if (exported && ts.isEnumDeclaration(stmt)) {
      add(stmt.name, stmt.name.text);
      for (const member of stmt.members) {
        if (ts.isIdentifier(member.name)) add(member.name, stmt.name.text + '.' + member.name.text);
      }
    }
    if (ts.isVariableStatement(stmt)) {
      for (const decl of stmt.declarationList.declarations) {
        if (decl.initializer && ts.isIdentifier(decl.name) &&
            (exported || ts.isArrowFunction(decl.initializer) || ts.isFunctionExpression(decl.initializer))) {
          add(decl.name, decl.name.text);
          if (exported && ts.isObjectLiteralExpression(decl.initializer)) {
            for (const prop of decl.initializer.properties) {
              if (ts.isPropertyAssignment(prop) &&
                  (ts.isArrowFunction(prop.initializer) || ts.isFunctionExpression(prop.initializer)) &&
                  (ts.isIdentifier(prop.name) || ts.isNumericLiteral(prop.name))) {
                add(prop.name, decl.name.text + '.' + prop.name.text);
              }
            }
          }
        }
      }
    }
    if (!ts.isClassDeclaration(stmt) || !stmt.name) continue;
    const owner = stmt.name.text;
    add(stmt.name, owner);
    for (const member of stmt.members) {
      if (ts.isConstructorDeclaration(member) && member.body) {
        add(member, owner + '.constructor');
      } else if (member.name && ts.isIdentifier(member.name) &&
          (member.body || (ts.isPropertyDeclaration(member) && member.initializer))) {
        const prefix = ts.isGetAccessor(member) ? 'get ' : ts.isSetAccessor(member) ? 'set ' : '';
        add(member.name, prefix + owner + '.' + member.name.text);
      }
    }
  }
  return result;
}
