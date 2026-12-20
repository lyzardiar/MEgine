import assert from 'node:assert/strict';
import { test } from 'node:test';
import ts from 'typescript';
import { projectTypes } from '../compiler/type-context.mjs';

test('read-only type lookup follows callbacks, arrays and type-only edges within the given graph', () => {
  const sources = new Map([
    ['scene/unit.ts', { source: 'export class Unit { score() { return 1; } }' }],
    ['scene/effect.ts', { source: [
      'import type { Unit } from "db://assets/unit";',
      'type Effect = (list: { owner?: Unit }[]) => void;',
      'const hooks = new Map<number, Effect>();',
      'hooks.set(1, list => { const src = list[0].owner; if (src) src.score(); });',
    ].join('\n') }],
    ['unused.js', { source: 'throw new Error("never execute the game")' }],
  ]);
  const api = projectTypes(ts, sources, (request, id) => {
    assert.equal(id, 'scene/effect.ts');
    assert.equal(request, 'db://assets/unit');
    return 'scene/unit.ts';
  });
  assert.equal(api.file('unused.js'), undefined);
  assert.equal(api.file('../package.json'), undefined);
  const file = api.file('scene/effect.ts');
  const calls = [];
  function inspect(node) {
    if (ts.isPropertyAccessExpression(node)) {
      const declaration = api.checker.getSymbolAtLocation(node.name)?.valueDeclaration;
      if (declaration) calls.push([node.name.text, api.id(declaration.getSourceFile())]);
    }
    ts.forEachChild(node, inspect);
  }
  inspect(file);
  assert.deepEqual(calls, [['set', undefined], ['owner', 'scene/effect.ts'], ['score', 'scene/unit.ts']]);
});
