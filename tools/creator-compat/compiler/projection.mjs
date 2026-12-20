// Preserve the source offsets consumed by TypeScript's source-map writer.
// The returned text goes through the normal compiler, never through eval.
export function projectClass(ts, id, source, selection) {
  function invalid(message) { throw new Error(id + ': ' + message); }
  const { className, members, mode, instanceName } = selection ?? {};
  const identifier = name => typeof name === 'string' && ts.isIdentifierText(name, ts.ScriptTarget.Latest);
  const binding = name => identifier(name) && ts.stringToToken(name) === undefined &&
    !['arguments', 'eval', 'exports', 'module', 'require'].includes(name);
  if (!binding(className)) invalid('Invalid projection className');
  if (!['namedClass', 'defaultClass', 'defaultInstance'].includes(mode)) invalid('Invalid projection mode');
  if (instanceName !== undefined &&
      (mode !== 'defaultInstance' || !binding(instanceName) || instanceName === className)) {
    invalid('Invalid projection instanceName');
  }
  if (!Array.isArray(members) || !members.length) invalid('Expected a nonempty members list');
  const wanted = new Set();
  for (const name of members) {
    if (!identifier(name) || ['constructor', 'prototype', '__proto__'].includes(name)) {
      invalid('Invalid projection member name');
    }
    if (wanted.has(name)) invalid('Duplicate projection member ' + name);
    wanted.add(name);
  }

  const file = ts.createSourceFile(id, source, ts.ScriptTarget.Latest, false, ts.ScriptKind.TS);
  function at(offset, message) {
    const { line, character } = file.getLineAndCharacterOfPosition(offset);
    throw new Error(id + ':' + (line + 1) + ':' + (character + 1) + ' ' + message);
  }
  for (const d of file.parseDiagnostics) {
    at(d.start, 'TS' + d.code + ' ' + ts.flattenDiagnosticMessageText(d.messageText, '\n'));
  }
  const ranges = [];
  const keep = node => ranges.push([node.getStart(file), node.end]);
  const classes = [];
  for (const statement of file.statements) {
    if (ts.isClassDeclaration(statement) && statement.name?.text === className) classes.push(statement);
    if (!ts.isImportDeclaration(statement) || !statement.importClause) continue;
    const { name, namedBindings } = statement.importClause;
    const names = name ? [name.text] : [];
    if (namedBindings) {
      if (ts.isNamespaceImport(namedBindings)) names.push(namedBindings.name.text);
      else for (const element of namedBindings.elements) names.push(element.name.text);
    }
    if (names.includes(className) || names.includes(instanceName)) {
      at(statement.getStart(file), 'Import conflicts with projection binding');
    }
    // Leave value-use analysis and type-only import elision to transpileModule.
    if (names.length) keep(statement);
  }
  if (classes.length !== 1) invalid('Expected exactly one top-level class ' + className);
  const declaration = classes[0];
  const abstract = node => node.modifiers?.some(mod =>
    mod.kind === ts.SyntaxKind.AbstractKeyword || mod.kind === ts.SyntaxKind.DeclareKeyword);
  if (abstract(declaration)) at(declaration.getStart(file), 'Cannot project an abstract or declared class');
  // Keep the class shell without decorators, export modifiers or heritage.
  for (const token of declaration.getChildren(file)) {
    if ([ts.SyntaxKind.ClassKeyword, ts.SyntaxKind.OpenBraceToken, ts.SyntaxKind.CloseBraceToken]
      .includes(token.kind)) keep(token);
  }
  keep(declaration.name);
  const found = new Set();
  for (const member of declaration.members) {
    if (!member.name) continue;
    if (ts.isComputedPropertyName(member.name)) {
      at(member.getStart(file), 'Computed member names cannot be matched statically');
    }
    const name = member.name.text;
    if (!wanted.has(name)) continue;
    if (found.has(name)) at(member.getStart(file), 'Duplicate or overloaded member ' + name);
    if (abstract(member) || !(ts.isPropertyDeclaration(member) || (ts.isMethodDeclaration(member) && member.body))) {
      at(member.getStart(file), 'Expected a concrete property or method for ' + name);
    }
    found.add(name);
    keep(member);
  }
  for (const name of wanted) {
    if (!found.has(name)) invalid('Missing projection member ' + className + '.' + name);
  }

  // Intentionally replace each UTF-16 code unit, including both halves of
  // surrogate pairs. Keep BOM and all ECMAScript line terminators intact.
  const mask = text => text.replace(/[^\uFEFF\r\n\u2028\u2029]/g, ' ');
  let cursor = 0;
  const parts = [];
  for (const [start, end] of ranges.sort((a, b) => a[0] - b[0])) {
    parts.push(mask(source.slice(cursor, start)), source.slice(start, end));
    cursor = end;
  }
  parts.push(mask(source.slice(cursor)), '\n');
  if (mode === 'namedClass') parts.push('export { ' + className + ' };\n');
  else if (mode === 'defaultClass') parts.push('export default ' + className + ';\n');
  else if (instanceName) {
    parts.push('const ' + instanceName + ' = new ' + className + '();\nexport default ' + instanceName + ';\n');
  } else parts.push('export default new ' + className + '();\n');
  return parts.join('');
}
