// A retained method can still call a top-level helper or reference a
// destructured constant which was not retained. Name matching alone would
// mistake parameters and block-scoped locals for the original declaration.
export function inspectLocalUses(ts, types, sources, report) {
  for (const [id, { source, input, singleton }] of sources) {
    if (input === source) continue;
    const file = types.file(id);
    const missing = new Map();
    function record(name) {
      if (!name) return;
      if (ts.isBindingPattern(name)) {
        for (const item of name.elements) record(item.name);
      } else if (ts.isIdentifier(name) && name.text !== singleton &&
                 input[name.getStart(file)] !== source[name.getStart(file)]) {
        const symbol = types.checker.getSymbolAtLocation(name);
        if (symbol) missing.set(symbol, name);
      }
    }
    for (const node of file.statements) {
      if (node.modifiers?.some(mod => mod.kind === ts.SyntaxKind.DeclareKeyword)) continue;
      if (ts.isVariableStatement(node)) {
        for (const decl of node.declarationList.declarations) record(decl.name);
      } else if ((ts.isFunctionDeclaration(node) && node.body) ||
                 ts.isEnumDeclaration(node) || ts.isClassDeclaration(node)) record(node.name);
    }
    if (!missing.size) continue;
    const names = new Set([...missing.values()].map(name => name.text));
    function location(node) {
      const at = file.getLineAndCharacterOfPosition(node.getStart(file));
      return id + ':' + (at.line + 1) + ':' + (at.character + 1);
    }
    function visit(node) {
      if (ts.isTypeNode(node) || ts.isImportDeclaration(node) ||
          ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node)) return;
      if (ts.isIdentifier(node) && names.has(node.text)) {
        const pos = node.getStart(file);
        if (input[pos] !== source[pos]) return;
        const symbol = ts.isShorthandPropertyAssignment(node.parent)
          ? types.checker.getShorthandAssignmentValueSymbol(node.parent)
          : types.checker.getSymbolAtLocation(node);
        const decl = missing.get(symbol);
        if (decl) report({ file: id, name: node.text, location: location(node), declaration: location(decl) });
      }
      ts.forEachChild(node, visit);
    }
    visit(file);
  }
}
