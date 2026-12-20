import { creatorProperties } from './property-decorators.mjs';
import { localCalls } from './local-calls.mjs';

// Preserve the source offsets consumed by TypeScript's source-map writer.
// The returned text goes through the normal compiler, never through eval.
export function projectClass(ts, id, source, selection, published, inspect) {
  function invalid(message) { throw new Error(id + ': ' + message); }
  const { className, members, mode, instanceName, heritage = false, followThisCalls = false, ccclass, declarations = [], objectKeys } = selection ?? {};
  const identifier = name => typeof name === 'string' && ts.isIdentifierText(name, ts.ScriptTarget.Latest);
  const binding = name => identifier(name) && ts.stringToToken(name) === undefined &&
    !['arguments', 'eval', 'exports', 'module', 'require'].includes(name);
  const valuesOnly = mode === 'declarations';
  if (valuesOnly) {
    if (Object.keys(selection).some(name => !['mode', 'declarations', 'objectKeys'].includes(name))) {
      invalid('A declaration projection accepts only mode, declarations and objectKeys');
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
  if (typeof followThisCalls !== 'boolean') invalid('Expected boolean followThisCalls');
  if (typeof heritage !== 'boolean') invalid('Invalid projection heritage');
  if (ccclass !== undefined && (!heritage || mode === 'defaultInstance' ||
      typeof ccclass !== 'string' || !ccclass.trim() || ccclass.length > 256)) {
    invalid('Projected ccclass requires a class export, heritage and a nonempty registration name');
  }
  if (!Array.isArray(declarations) || declarations.some(name => !binding(name) ||
      name === className || name === instanceName) || new Set(declarations).size !== declarations.length) {
    invalid('Expected unique top-level declaration names');
  }
  const helpers = new Set(declarations);
  const tables = new Map();
  if (objectKeys !== undefined) {
    if (!objectKeys || typeof objectKeys !== 'object' || Array.isArray(objectKeys)) {
      invalid('Expected a table of keys for selected declarations');
    }
    for (const [name, keys] of Object.entries(objectKeys)) {
      if (!helpers.has(name) || !Array.isArray(keys) || keys.length === 0 ||
          keys.some(key => typeof key !== 'string' || !key || key === '__proto__') ||
          new Set(keys).size !== keys.length) {
        invalid('Expected unique object keys for a selected declaration: ' + name);
      }
      tables.set(name, new Set(keys));
    }
  }
  const omitted = new Map();
  const included = new Set();
  const safeMember = name => identifier(name) && !['prototype', '__proto__'].includes(name);
  const wanted = new Set();
  for (const name of members ?? []) {
    if (!safeMember(name)) {
      invalid('Invalid projection member name');
    }
    if (wanted.has(name)) invalid('Duplicate projection member ' + name);
    wanted.add(name);
  }

  // A host may implement the final I/O step while the original class keeps
  // request construction, validation and response dispatch. Do not let such
  // declarations silently suppress typos or explicitly requested members.
  const { hostMethods = [] } = selection;
  if (!Array.isArray(hostMethods) || (hostMethods.length && !followThisCalls) ||
      hostMethods.some(name => !safeMember(name) || name === 'constructor' || wanted.has(name)) ||
      new Set(hostMethods).size !== hostMethods.length) {
    invalid('Expected unique hostMethods outside members with followThisCalls enabled');
  }
  const hosted = new Set(hostMethods);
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
  // Keep the authored object, delimiters and locations. Omitted initializers
  // and their value-only imports must not pull in the rest of the game.
  function keepTable(statement, name, initializer) {
    if (!initializer || !ts.isObjectLiteralExpression(initializer)) {
      at(statement.getStart(file), 'Expected a direct object literal for ' + name);
    }
    const keys = tables.get(name);
    const seen = new Set();
    const skipped = new Set();
    omitted.set(name, skipped);
    const scanner = ts.createScanner(ts.ScriptTarget.Latest, true, ts.LanguageVariant.Standard, source);
    ranges.push([statement.getStart(file), initializer.getStart(file) + 1]);
    for (const property of initializer.properties) {
      if (!ts.isPropertyAssignment(property) || !(ts.isIdentifier(property.name) ||
          ts.isStringLiteral(property.name) || ts.isNumericLiteral(property.name))) {
        at(property.getStart(file), 'Expected a static property assignment in ' + name);
      }
      const key = property.name.text;
      if (key === '__proto__' || seen.has(key)) {
        at(property.getStart(file), 'Invalid or duplicate object key in ' + name + ': ' + key);
      }
      seen.add(key);
      if (!keys.has(key)) {
        skipped.add(key);
        continue;
      }
      scanner.setTextPos(property.end);
      const comma = scanner.scan() === ts.SyntaxKind.CommaToken;
      ranges.push([property.getStart(file), comma ? scanner.getTextPos() : property.end]);
    }
    for (const key of keys) {
      if (!seen.has(key)) invalid('Missing object key ' + name + '.' + key);
    }
    ranges.push([initializer.end - 1, statement.end]);
  }
  const classes = [];
  const exported = new Map();
  function addExport(node, name, local = name) {
    if (!identifier(name) || ['__esModule', '__proto__', 'default'].includes(name) ||
        (mode === 'namedClass' && name === className) || exported.has(name)) {
      at(node.getStart(file), 'Invalid or duplicate projected export ' + name);
    }
    exported.set(name, local);
  }
  // A helper can be published separately at the bottom of a source file.
  // Keep only its own local specifier. In particular, a re-export with the
  // same name must never pull another module into a projected component.
  function keepExports(statement) {
    const clause = statement.exportClause;
    if (statement.isTypeOnly || statement.moduleSpecifier || !clause || !ts.isNamedExports(clause)) return;
    const kept = clause.elements.filter(spec => !spec.isTypeOnly && helpers.has((spec.propertyName ?? spec.name).text));
    if (!kept.length) return;
    ranges.push([statement.getStart(file), clause.getStart(file) + 1]);
    const scanner = ts.createScanner(ts.ScriptTarget.Latest, true, ts.LanguageVariant.Standard, source);
    for (const spec of kept) {
      addExport(spec, spec.name.text, (spec.propertyName ?? spec.name).text);
      scanner.setTextPos(spec.end);
      const comma = scanner.scan() === ts.SyntaxKind.CommaToken;
      ranges.push([spec.getStart(file), comma ? scanner.getTextPos() : spec.end]);
    }
    ranges.push([clause.end - 1, statement.end]);
  }
  for (const statement of file.statements) {
    if (ts.isClassDeclaration(statement) && statement.name?.text === className) classes.push(statement);
    // Only explicitly selected, standalone value declarations. In particular,
    // never retain a sibling initializer from a multi-variable statement.
    if (helpers.size) {
      if (ts.isExportDeclaration(statement)) keepExports(statement);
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
        if (statement.modifiers?.some(m => m.kind === ts.SyntaxKind.ExportKeyword)) addExport(statement, name);
        included.add(name);
        if (tables.has(name)) keepTable(statement, name, variable?.declarations[0].initializer);
        else keep(statement);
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
  for (const [name, local] of exported) published?.set(name, omitted.get(local));
  if (valuesOnly) {
    if (!exported.size) invalid('Select at least one exported value declaration');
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
  // Preserve only the requested class identity. Do not execute decorator
  // expressions or pull in the other classes on the original page.
  if (ccclass !== undefined) {
    const decorators = (ts.getDecorators(declaration) ?? []).map(d => d.expression).filter(expr => {
      const target = ts.isCallExpression(expr) ? expr.expression : expr;
      return /^(?:cc\.)?(?:_decorator\.)?ccclass$/.test(target.getText(file));
    });
    if (decorators.length !== 1) at(declaration.getStart(file), 'Expected a single @ccclass registration');
    const decorator = decorators[0];
    const args = ts.isCallExpression(decorator) ? decorator.arguments : [];
    if (args.length > 1 || (args.length && !ts.isStringLiteralLike(args[0])) ||
        (args[0]?.text || className) !== ccclass) {
      at(decorator.getStart(file), 'Expected literal @ccclass registration ' + ccclass);
    }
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
  const isStatic = node => !!node.modifiers?.some(mod => mod.kind === ts.SyntaxKind.StaticKeyword);
  if (followThisCalls || inspect) {
    const calls = localCalls(ts, file, declaration, wanted, followThisCalls, hosted);
    if (hosted.size) {
      const called = new Set(calls.map(call => call.method));
      for (const name of hosted) {
        if (!called.has(name)) invalid('Host method has no selected direct call: ' + name);
      }
    }
    for (const name of wanted) {
      if (!safeMember(name)) invalid('Invalid referenced member ' + name);
    }
    inspect?.({
      file: id, className, requested: members.length, members: [...wanted],
      added: [...wanted].slice(members.length),
      omittedCalls: calls.filter(call => !wanted.has(call.method)).map(call =>
        hosted.has(call.method) ? { ...call, hostProvided: true } : call),
    }, {
      name: mode === 'namedClass' ? className : 'default',
      // A class exposes static methods. A singleton exposes instance methods.
      omitted: new Set(declaration.members.filter(member =>
        ts.isMethodDeclaration(member) && member.body && member.name?.text &&
        isStatic(member) === (mode !== 'defaultInstance') &&
        !wanted.has(member.name.text)).map(member => member.name.text)),
    });
  }
  const isProperty = creatorProperties(ts, file);
  const found = new Map();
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
    let start = member.getStart(file);
    if (ts.isPropertyDeclaration(member) || ts.isAccessor(member)) {
      for (const decorator of ts.getDecorators(member) ?? []) {
        if (!isProperty(decorator)) continue;
        ranges.push([start, decorator.getStart(file)]);
        start = decorator.end;
      }
    }
    ranges.push([start, member.end]);
  }
  for (const name of wanted) {
    if (!found.has(name)) invalid('Missing projection member ' + className + '.' + name);
  }

  published?.set(mode === 'namedClass' ? className : 'default', undefined);
  const parts = retain(source, ranges);
  if (ccclass !== undefined) {
    parts.push('require("cc")._decorator.ccclass(' + JSON.stringify(ccclass) + ')(' + className + ');\n');
  }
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
