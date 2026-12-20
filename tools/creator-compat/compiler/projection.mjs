// Preserve the source offsets consumed by TypeScript's source-map writer.
// The returned text goes through the normal compiler, never through eval.
export function projectClass(ts, id, source, selection) {
  function invalid(message) { throw new Error(id + ': ' + message); }
  const { className, members, mode, instanceName, heritage = false, declarations = [] } = selection ?? {};
  const identifier = name => typeof name === 'string' && ts.isIdentifierText(name, ts.ScriptTarget.Latest);
  const binding = name => identifier(name) && ts.stringToToken(name) === undefined &&
    !['arguments', 'eval', 'exports', 'module', 'require'].includes(name);
  const valuesOnly = mode === 'declarations';
  if (valuesOnly) {
    if (Object.keys(selection).some(name => name !== 'mode' && name !== 'declarations')) {
      invalid('A declaration projection accepts only mode and declarations');
    }
    if (!Array.isArray(declarations) || !declarations.length) invalid('Expected a nonempty declarations list');
  } else {
    if (!binding(className)) invalid('Invalid projection className');
    if (!['namedClass', 'defaultClass', 'defaultInstance'].includes(mode)) invalid('Invalid projection mode');
    if (!Array.isArray(members) || !members.length) invalid('Expected a nonempty members list');
  }
  if (instanceName !== undefined &&
      (mode !== 'defaultInstance' || !binding(instanceName) || instanceName === className)) {
    invalid('Invalid projection instanceName');
  }
  if (typeof heritage !== 'boolean') invalid('Invalid projection heritage');
  if (!Array.isArray(declarations) || declarations.some(name => !binding(name) ||
      name === className || name === instanceName) || new Set(declarations).size !== declarations.length) {
    invalid('Expected unique top-level declaration names');
  }
  const helpers = new Set(declarations);
  const included = new Set();
  const wanted = new Set();
  for (const name of members ?? []) {
    if (!identifier(name) || ['prototype', '__proto__'].includes(name)) {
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
  let exportedValue = false;
  for (const statement of file.statements) {
    if (ts.isClassDeclaration(statement) && statement.name?.text === className) classes.push(statement);
    // Only explicitly selected, standalone value declarations. In particular,
    // never retain a sibling initializer from a multi-variable statement.
    if (helpers.size) {
      const variable = ts.isVariableStatement(statement) ? statement.declarationList : null;
      const names = variable ? variable.declarations.map(d => d.name.text) : [statement.name?.text];
      const name = names.find(n => helpers.has(n));
      if (name) {
        const supported = (variable && (variable.flags & (ts.NodeFlags.Const | ts.NodeFlags.Let)) &&
            names.length === 1 && variable.declarations[0].initializer) ||
          (ts.isFunctionDeclaration(statement) && statement.body) || ts.isEnumDeclaration(statement);
        if (!supported || statement.modifiers?.some(m => m.kind === ts.SyntaxKind.DefaultKeyword ||
            m.kind === ts.SyntaxKind.DeclareKeyword)) {
          at(statement.getStart(file), 'Expected one initialized let, const, concrete function or enum for ' + name);
        }
        if (included.has(name)) at(statement.getStart(file), 'Duplicate top-level declaration ' + name);
        if (statement.modifiers?.some(m => m.kind === ts.SyntaxKind.ExportKeyword)) exportedValue = true;
        included.add(name);
        keep(statement);
      }
    }
    if (!ts.isImportDeclaration(statement) || !statement.importClause) continue;
    const { name, namedBindings } = statement.importClause;
    const names = name ? [name.text] : [];
    if (namedBindings) {
      if (ts.isNamespaceImport(namedBindings)) names.push(namedBindings.name.text);
      else for (const element of namedBindings.elements) names.push(element.name.text);
    }
    if (names.includes(className) || names.includes(instanceName) || names.some(n => helpers.has(n))) {
      at(statement.getStart(file), 'Import conflicts with projection binding');
    }
    // Leave value-use analysis and type-only import elision to transpileModule.
    if (names.length) keep(statement);
  }
  for (const name of helpers) {
    if (!included.has(name)) invalid('Missing top-level declaration ' + name);
  }
  if (valuesOnly) {
    if (!exportedValue) invalid('Select at least one directly exported value declaration');
    return retain(source, ranges).join('');
  }
  if (classes.length !== 1) invalid('Expected exactly one top-level class ' + className);
  const declaration = classes[0];
  const abstract = node => node.modifiers?.some(mod =>
    mod.kind === ts.SyntaxKind.AbstractKeyword || mod.kind === ts.SyntaxKind.DeclareKeyword);
  if (declaration.modifiers?.some(mod => mod.kind === ts.SyntaxKind.DeclareKeyword) ||
      (abstract(declaration) && mode === 'defaultInstance')) {
    at(declaration.getStart(file), 'Cannot project an ambient class or instantiate an abstract class');
  }
  // Preserve runtime inheritance only when requested. Implements clauses,
  // class decorators and old export modifiers are intentionally not run.
  const base = declaration.heritageClauses?.find(c => c.token === ts.SyntaxKind.ExtendsKeyword);
  if (heritage) {
    if (!base) invalid('Expected a base class for ' + className);
    keep(base);
  }
  for (const token of declaration.getChildren(file)) {
    if ([ts.SyntaxKind.ClassKeyword, ts.SyntaxKind.OpenBraceToken, ts.SyntaxKind.CloseBraceToken]
      .includes(token.kind)) keep(token);
  }
  keep(declaration.name);
  const found = new Map();
  const isStatic = node => !!node.modifiers?.some(mod => mod.kind === ts.SyntaxKind.StaticKeyword);
  const paired = (a, b) => isStatic(a) === isStatic(b) &&
    ((ts.isGetAccessorDeclaration(a) && ts.isSetAccessorDeclaration(b)) ||
     (ts.isSetAccessorDeclaration(a) && ts.isGetAccessorDeclaration(b)));
  function checkSuper(node) {
    if (node.kind === ts.SyntaxKind.SuperKeyword) {
      at(node.getStart(file), 'Selecting super requires heritage: true');
    }
    if (!ts.isClassLike(node)) ts.forEachChild(node, checkSuper);
  }
  for (const member of declaration.members) {
    const ctor = ts.isConstructorDeclaration(member);
    if (!member.name && !ctor) continue;
    if (member.name && ts.isComputedPropertyName(member.name)) {
      at(member.getStart(file), 'Computed member names cannot be matched statically');
    }
    const name = ctor ? 'constructor' : member.name.text;
    if (!wanted.has(name)) continue;
    const previous = found.get(name);
    if (found.has(name) && (!previous || !paired(previous, member))) {
      at(member.getStart(file), 'Duplicate or overloaded member ' + name);
    }
    const callable = ctor || ts.isMethodDeclaration(member) || ts.isGetAccessorDeclaration(member) ||
      ts.isSetAccessorDeclaration(member);
    if ((name === 'constructor' && !ctor) || abstract(member) ||
        !(ts.isPropertyDeclaration(member) || (callable && member.body))) {
      at(member.getStart(file), 'Expected a concrete class member for ' + name);
    }
    if (!heritage) checkSuper(member);
    found.set(name, previous ? null : member);
    keep(member);
  }
  for (const name of wanted) {
    if (!found.has(name)) invalid('Missing projection member ' + className + '.' + name);
  }

  const parts = retain(source, ranges);
  if (mode === 'namedClass') parts.push('export { ' + className + ' };\n');
  else if (mode === 'defaultClass') parts.push('export default ' + className + ';\n');
  else if (instanceName) {
    parts.push('const ' + instanceName + ' = new ' + className + '();\nexport default ' + instanceName + ';\n');
  } else parts.push('export default new ' + className + '();\n');
  return parts.join('');
}

function retain(source, ranges) {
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
  return parts;
}
