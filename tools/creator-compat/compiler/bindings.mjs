const types = new Map([
  ['Node', 'cc.Node'], ['Layout', 'cc.Layout'], ['Label', 'cc.Label'], ['RichText', 'cc.RichText'],
  ['Sprite', 'cc.Sprite'], ['UIOpacity', 'cc.UIOpacity'], ['sp.Skeleton', 'sp.Skeleton'],
]);

// Creator class IDs retain 5 (or 2 in the short form) hex digits. Every
// remaining group of 12 bits is stored as two base64 characters.
function scriptIdentity(uuid) {
  if (typeof uuid !== 'string' ||
      !/^(?:[a-f\d]{32}|[a-f\d]{8}(?:-[a-f\d]{4}){3}-[a-f\d]{12})$/i.test(uuid)) {
    throw new Error('Expected a full script UUID from .ts.meta');
  }
  const hex = uuid.toLowerCase().replaceAll('-', '');
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const ids = new Set([uuid, uuid.toLowerCase(), hex]);
  for (const prefix of [5, 2]) {
    let id = hex.slice(0, prefix);
    for (let i = prefix; i < hex.length; i += 3) {
      const value = Number.parseInt(hex.slice(i, i + 3), 16);
      id += alphabet[value >> 6] + alphabet[value & 63];
    }
    ids.add(id);
  }
  return { ids, guidBytes: [...Buffer.from(hex, 'hex')] };
}

function reserved(name) {
  return Object.hasOwn(Object.prototype, name) || ['prototype', 'node', '__id__', '__type__'].includes(name);
}

function typeName(text) {
  const name = text.replace(/^cc\./, '');
  return types.has(name) || name === 'Prefab' || name === 'SpriteFrame' ? name : text;
}

function deferredFields(ts, deferred) {
  if (!deferred || typeof deferred !== 'object' || Array.isArray(deferred) ||
      ![Object.prototype, null].includes(Object.getPrototypeOf(deferred))) {
    throw new Error('Expected deferred to be a record of property names and types');
  }
  const identifier = name => typeof name === 'string' && ts.isIdentifierText(name, ts.ScriptTarget.Latest) &&
    !reserved(name);
  const result = new Map();
  for (const name of Reflect.ownKeys(deferred)) {
    const { value, enumerable } = Object.getOwnPropertyDescriptor(deferred, name);
    const array = typeof value === 'string' && value.endsWith('[]');
    const element = array ? value.slice(0, -2) : value;
    if (!enumerable || !identifier(name) || typeof element !== 'string' || !element.split('.').every(identifier)) {
      throw new Error('Invalid deferred property or type for ' + String(name));
    }
    result.set(name, typeName(element) + (array ? '[]' : ''));
  }
  return result;
}

export function scanFields(ts, source, className, deferred = {}) {
  const pending = deferredFields(ts, deferred);
  const file = ts.createSourceFile('component.ts', source, ts.ScriptTarget.Latest, false, ts.ScriptKind.TS);
  function fail(node, message) {
    const pos = file.getLineAndCharacterOfPosition(node.getStart(file));
    throw new Error(className + ':' + (pos.line + 1) + ':' + (pos.character + 1) + ' ' + message);
  }
  if (file.parseDiagnostics.length) {
    const error = file.parseDiagnostics[0];
    const pos = file.getLineAndCharacterOfPosition(error.start);
    throw new Error(className + ':' + (pos.line + 1) + ':' + (pos.character + 1) +
      ' ' + ts.flattenDiagnosticMessageText(error.messageText, '\n'));
  }

  function decorators(node, name) {
    const result = [];
    for (const decorator of ts.getDecorators(node) ?? []) {
      const expr = decorator.expression;
      const call = ts.isCallExpression(expr) ? expr : null;
      const callee = (call?.expression ?? expr).getText(file);
      if ([name, '_decorator.' + name, 'cc._decorator.' + name].includes(callee)) {
        result.push(call?.arguments ?? []);
      }
    }
    if (result.length > 1) fail(node, 'Duplicate @' + name);
    return result[0];
  }

  const matches = [];
  for (const declaration of file.statements) {
    if (!ts.isClassDeclaration(declaration)) continue;
    const args = decorators(declaration, 'ccclass');
    if (!args) continue;
    if (args.length > 1 || (args.length && !ts.isStringLiteralLike(args[0]))) {
      fail(declaration, 'Expected a literal @ccclass name');
    }
    if ((args[0]?.text ?? declaration.name?.text) === className) matches.push(declaration);
  }
  if (matches.length !== 1) throw new Error('Expected exactly one @ccclass for ' + className);

  function entityType(expr) {
    if (ts.isUnionTypeNode(expr)) {
      const members = expr.types.filter(t => t.kind !== ts.SyntaxKind.UndefinedKeyword &&
        !(ts.isLiteralTypeNode(t) && t.literal.kind === ts.SyntaxKind.NullKeyword));
      if (members.length === 1) return entityType(members[0]);
    }
    // Recognize a single homogeneous dimension for explicit deferred
    // fields only. Arrays never become scalar entity references.
    let item;
    if (ts.isArrayTypeNode(expr)) item = expr.elementType;
    else if (ts.isArrayLiteralExpression(expr) && expr.elements.length === 1) item = expr.elements[0];
    else if (ts.isTypeReferenceNode(expr) && expr.typeName.getText(file) === 'Array' &&
        expr.typeArguments?.length === 1) item = expr.typeArguments[0];
    if (item) {
      if (!ts.isTypeReferenceNode(item) && !ts.isIdentifier(item) && !ts.isPropertyAccessExpression(item)) {
        fail(item, 'Unsupported array property type');
      }
      const element = entityType(item);
      if (element.endsWith('[]')) fail(item, 'Nested array property type');
      return element + '[]';
    }
    const name = typeName(expr.getText(file));
    if (!ts.isTypeReferenceNode(expr) && !ts.isIdentifier(expr) && !ts.isPropertyAccessExpression(expr)) {
      fail(expr, 'Unsupported property type ' + name);
    }
    return name;
  }

  const fields = new Map();
  for (const member of matches[0].members) {
    const args = decorators(member, 'property');
    if (!args) {
      if (pending.has(member.name?.text)) fail(member, 'Deferred field requires @property ' + member.name.text);
      if (ts.isPropertyDeclaration(member) && ts.getDecorators(member)?.length) {
        fail(member, 'Unsupported field decorator, expected @property');
      }
      continue;
    }
    if (!ts.isPropertyDeclaration(member) ||
        member.modifiers?.some(m => m.kind === ts.SyntaxKind.StaticKeyword) ||
        !(ts.isIdentifier(member.name) || ts.isStringLiteral(member.name))) {
      fail(member, 'Expected an instance field for @property');
    }
    const name = member.name.text;
    if (!name || fields.has(name) || reserved(name)) {
      fail(member, 'Duplicate or reserved property ' + name);
    }
    if (args.length > 1) fail(member, 'Unexpected @property arguments for ' + name);
    let explicit = args[0];
    if (explicit && ts.isObjectLiteralExpression(explicit)) {
      const options = explicit.properties;
      explicit = undefined;
      for (const option of options) {
        if (!ts.isPropertyAssignment(option) || ts.isComputedPropertyName(option.name)) {
          fail(option, 'Unsupported @property options for ' + name);
        }
        if (option.name.text === 'type') {
          if (explicit) fail(option, 'Ambiguous property type for ' + name);
          explicit = option.initializer;
        }
      }
    }
    const declared = member.type && entityType(member.type);
    const type = explicit ? entityType(explicit) : declared;
    if (!type || (declared && declared !== type)) fail(member, 'Missing or conflicting type for ' + name);
    if (pending.has(name)) {
      if (pending.get(name) !== type) {
        fail(member, 'Deferred property ' + name + ' expected ' + pending.get(name) + ', found ' + type);
      }
    } else if (!types.has(type)) fail(member, 'Unsupported property type ' + type + ' for ' + name);
    fields.set(name, type);
  }
  // Keep the complete set until duplicate declarations have been checked.
  for (const name of pending.keys()) {
    if (!fields.delete(name)) throw new Error(className + ' has no @property for deferred field ' + name);
  }
  return fields;
}

// A Node reference may be used only for visibility, so importing a layout
// on it is opt-in. A serialized Layout property always needs the component.
const layoutEnums = { type: 3, resizeMode: 2, startAxis: 1, verticalDirection: 1,
  horizontalDirection: 1, constraint: 2 };

export function validateLayout(layout, field) {
  function invalid() { throw new Error('Invalid cc.Layout settings for ' + field); }
  if (!layout || typeof layout !== 'object' || Array.isArray(layout)) invalid();
  for (const [key, value] of Object.entries(layout)) {
    if (Object.hasOwn(layoutEnums, key)) {
      if (!Number.isInteger(value) || value < 0 || value > layoutEnums[key]) invalid();
    } else if (['enabled', 'affectedByScale'].includes(key)) {
      if (typeof value !== 'boolean') invalid();
    } else if (['spacingX', 'spacingY', 'paddingLeft', 'paddingRight', 'paddingTop', 'paddingBottom'].includes(key)) {
      if (!Number.isFinite(value) || Math.abs(value) > 1e6) invalid();
    } else if (key === 'constraintNum') {
      if (!Number.isSafeInteger(value) || value < 1) invalid();
    } else if (key === 'cellSize') {
      if (!value || ![value.width, value.height].every(x => Number.isFinite(x) && x >= 0 && x <= 1e6) ||
          Object.keys(value).some(k => k !== 'width' && k !== 'height')) invalid();
    } else invalid();
  }
  return layout;
}

function layoutSettings(row, field) {
  const layout = {};
  for (const key of ['enabled', ...Object.keys(layoutEnums), 'constraintNum', 'spacingX', 'spacingY',
    'paddingLeft', 'paddingRight', 'paddingTop', 'paddingBottom', 'affectedByScale']) {
    const prop = key === 'type' ? '_layoutType' : '_' + key;
    if (Object.hasOwn(row, prop)) layout[key] = row[prop];
  }
  if (row._cellSize) layout.cellSize = { width: row._cellSize.width, height: row._cellSize.height };
  return validateLayout(layout, field);
}

export function scanBindings(ts, { source, uuid, objects, className, ownerComponent, deferred = {}, layoutFields = [] }) {
  if (!Array.isArray(objects) || !className || typeof className !== 'string') {
    throw new Error('Expected prefab objects and a className');
  }
  const { ids, guidBytes } = scriptIdentity(uuid);
  const fields = scanFields(ts, source, className, deferred);
  const owners = [];
  const links = new Map();
  objects.forEach((obj, index) => {
    if (ids.has(obj?.__type__)) owners.push(index);
    if (obj?.__type__ !== 'cc.Node' || !Array.isArray(obj._components)) return;
    for (const ref of obj._components) {
      const id = ref?.__id__;
      if (Number.isInteger(id)) links.set(id, links.has(id) ? null : index);
    }
  });
  if (ownerComponent === undefined && owners.length === 1) ownerComponent = owners[0];
  if (!owners.includes(ownerComponent)) {
    throw new Error('Missing, ambiguous or mismatched ownerComponent for ' + className + ' (' + uuid + ')');
  }

  function target(ref, expected, name) {
    const id = ref?.__id__;
    if (!Number.isSafeInteger(id) || id < 0 || id >= objects.length || ref.__uuid__ !== undefined ||
        objects[id]?.__type__ !== expected) {
      throw new Error(className + '.' + name + ' expected a serialized reference to ' + expected);
    }
    return id;
  }

  function componentNode(id, name) {
    const node = target(objects[id].node, 'cc.Node', name);
    if (links.get(id) !== node) {
      throw new Error(className + '.' + name + ' invalid component backlink for ' + id);
    }
    return node;
  }
  componentNode(ownerComponent, 'ownerComponent');
  const bindings = [], layoutOwners = new Set();
  if (!Array.isArray(layoutFields) || new Set(layoutFields).size !== layoutFields.length ||
      layoutFields.some(name => fields.get(name) !== 'Node')) {
    throw new Error('layoutFields must name distinct bound Node fields');
  }
  for (const [name, type] of fields) {
    const expected = types.get(type);
    const id = target(objects[ownerComponent][name], expected, name);
    const sourceNode = type === 'Node' ? id : componentNode(id, name);
    // The runtime addresses components by node and type, not by component index.
    if (type !== 'Node' && objects[sourceNode]._components.some(ref =>
      ref?.__id__ !== id && objects[ref?.__id__]?.__type__ === expected)) {
      throw new Error(className + '.' + name + ' ambiguous ' + type + ' on node ' + sourceNode);
    }
    const binding = { name, type, sourceNode };
    if (type === 'Layout' || layoutFields.includes(name)) {
      const layouts = objects[sourceNode]._components?.filter(ref => objects[ref?.__id__]?.__type__ === 'cc.Layout');
      if (layouts?.length !== 1 || layoutOwners.has(sourceNode)) {
        throw new Error('Missing or ambiguous cc.Layout for ' + className + '.' + name);
      }
      const index = target(layouts[0], 'cc.Layout', name);
      componentNode(index, name);
      layoutOwners.add(sourceNode);
      binding.layout = layoutSettings(objects[index], name);
    }
    bindings.push(binding);
  }
  return { ownerComponent, bindings, guidBytes };
}
