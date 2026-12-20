// Only callbacks explicitly requested by the import recipe may become runtime
// entry points. A button must target this exact component on this exact node.
export function scanClicks(objects, owner, buttonComponents) {
  if (!Array.isArray(buttonComponents) || new Set(buttonComponents).size !== buttonComponents.length ||
      buttonComponents.length > 256) throw new Error('Invalid or duplicate button component list');
  const receiver = objects[owner];
  const target = receiver.node.__id__;
  return buttonComponents.map(id => {
    const button = objects[id];
    const sourceNode = button?.node?.__id__;
    const links = button?.clickEvents ?? button?._clickEvents;
    const event = objects[links?.[0]?.__id__];
    if (!Number.isSafeInteger(id) || id < 0 || button?.__type__ !== 'cc.Button' ||
        button._enabled === false || !Number.isSafeInteger(sourceNode) ||
        objects[sourceNode]?.__type__ !== 'cc.Node' ||
        !objects[sourceNode]._components?.some(item => item?.__id__ === id) ||
        (button.clickEvents && button._clickEvents) || !Array.isArray(links) || links.length !== 1 ||
        event?.__type__ !== 'cc.ClickEvent' || event.target?.__id__ !== target ||
        event._componentId !== receiver.__type__ ||
        typeof event.handler !== 'string' || typeof (event.customEventData ?? '') !== 'string') {
      throw new Error('Invalid or ambiguous serialized button ' + id);
    }
    return {
      buttonComponent: id, sourceNode, handler: event.handler, handlerField: 'creatorHandler', dataField: 'creatorData',
    };
  });
}

const forbidden = new Set([...Object.getOwnPropertyNames(Object.prototype), 'prototype',
  'onLoad', 'start', 'onEnable', 'onDisable', 'onDestroy', 'update', 'lateUpdate']);

// Recheck the selected methods even after hand-editing the project settings.
// Do not grant a serialized button arbitrary access to the component prototype.
export function validateHandlers(ts, source, className, handlers) {
  if (!Array.isArray(handlers) || handlers.length > 256 || handlers.length !== new Set(handlers).size) {
    throw new Error('Invalid or duplicate click handler list');
  }
  if (!handlers.length) return;
  const file = ts.createSourceFile('component.ts', source, ts.ScriptTarget.Latest, false, ts.ScriptKind.TS);
  const declaration = file.statements.find(node => ts.isClassDeclaration(node) &&
    ts.getDecorators(node)?.some(({ expression }) => {
      const call = ts.isCallExpression(expression);
      if (!/^(?:cc\.)?(?:_decorator\.)?ccclass$/.test((call ? expression.expression : expression).getText(file))) return false;
      return ((call && expression.arguments[0]?.text) || node.name?.text) === className;
    }));
  for (const name of handlers) {
    const method = declaration?.members.find(node => ts.isMethodDeclaration(node) &&
      node.name.text === name && node.body && !node.modifiers?.some(modifier => [
        ts.SyntaxKind.StaticKeyword, ts.SyntaxKind.PrivateKeyword, ts.SyntaxKind.ProtectedKeyword,
      ].includes(modifier.kind)));
    if (typeof name !== 'string' || !/^[a-zA-Z_$][\w$]{0,127}$/.test(name) || forbidden.has(name) || !method) {
      throw new Error('Missing or invalid button method ' + className + '.' + name);
    }
  }
}

// An overlay may replace obsolete authored clickEvents in onLoad. Only bind
// the button itself. Neither the old method nor the old receiver is trusted.
export function runtimeButtonNodes(objects, owner, ids) {
  if (!Array.isArray(ids) || !ids.length || ids.length > 256 || new Set(ids).size !== ids.length) {
    throw new Error('Invalid or duplicate runtime button list');
  }
  const root = objects[owner].node.__id__;
  const visited = new Set();
  const links = new Map();
  const childOf = new Map();
  const add = (map, parent, refs) => {
    if (!Array.isArray(refs)) return;
    for (const ref of refs) {
      const id = ref?.__id__;
      if (Number.isSafeInteger(id) && id >= 0) map.set(id, map.has(id) || ref.__uuid__ !== undefined ? null : parent);
    }
  };
  objects.forEach((node, index) => {
    if (node?.__type__ !== 'cc.Node') return;
    add(links, index, node._components);
    add(childOf, index, node._children);
  });
  return ids.map(id => {
    const button = objects[id];
    const node = button?.node?.__id__;
    if (!Number.isSafeInteger(id) || id < 0 || button?.__type__ !== 'cc.Button' ||
        button._enabled === false || !Number.isSafeInteger(node) || node < 0 ||
        button.node.__uuid__ !== undefined || links.get(id) !== node ||
        objects[node]?.__type__ !== 'cc.Node' || visited.has(node) ||
        objects[node]._components.some(ref => ref?.__id__ !== id && objects[ref?.__id__]?.__type__ === 'cc.Button')) {
      throw new Error('Invalid or ambiguous runtime button ' + id);
    }
    visited.add(node);
    const seen = new Set();
    for (let child = node; child !== root;) {
      const ref = objects[child]?._parent;
      const parent = ref?.__id__;
      if (seen.has(child) || !Number.isSafeInteger(parent) || parent < 0 || ref.__uuid__ !== undefined ||
          childOf.get(child) !== parent || objects[parent]?.__type__ !== 'cc.Node') {
        throw new Error('Runtime button outside receiver subtree ' + id);
      }
      seen.add(child);
      child = parent;
    }
    return node;
  });
}
