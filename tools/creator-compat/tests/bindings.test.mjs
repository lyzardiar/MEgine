import assert from 'node:assert/strict';
import { test } from 'node:test';
import ts from 'typescript';
import { scanBindings } from '../compiler/bindings.mjs';

const uuid = '7fb4411d-3f01-4872-960c-1ddb86c34f4c';
const ref = id => ({ __id__: id });
const node = (...ids) => ({ __type__: 'cc.Node', _components: ids.map(ref) });
const component = (type, owner) => ({ __type__: type, node: ref(owner) });

function fixture() {
  return {
    className: 'Example',
    uuid,
    source: `
      const { ccclass, property } = _decorator;
      @ccclass('Unrelated') class Other { @property(String) value: string; }
      @ccclass('Example')
      export class Demo {
        @property({type: Node, displayName: "根节点"}) root: Node = null;
        @_decorator.property(cc.Label) title!: Label;
        @property subtitle: RichText | null = null;
        @property() icon?: Sprite;
        @property({ 'type': sp.Skeleton }) animation = null;
        ignored: Node[] = [];
        run() { throw new Error("do not run"); }
      }
    `,
    objects: [
      { __type__: 'cc.Prefab', data: ref(1) },
      node(2),
      { ...component('7fb44EdPwFIcpYMHduGw09M', 1), root: ref(3), title: ref(4),
        subtitle: ref(5), icon: ref(6), animation: ref(7) },
      node(4, 5, 6, 7),
      component('cc.Label', 3),
      component('cc.RichText', 3),
      component('cc.Sprite', 3),
      component('sp.Skeleton', 3),
    ],
  };
}

test('maps decorated fields to their owning nodes and preserves GUID byte order', () => {
  const input = fixture();
  const before = structuredClone(input);
  assert.deepEqual(scanBindings(ts, input), {
    ownerComponent: 2,
    bindings: [
      { name: 'root', type: 'Node', sourceNode: 3 },
      { name: 'title', type: 'Label', sourceNode: 3 },
      { name: 'subtitle', type: 'RichText', sourceNode: 3 },
      { name: 'icon', type: 'Sprite', sourceNode: 3 },
      { name: 'animation', type: 'sp.Skeleton', sourceNode: 3 },
    ],
    guidBytes: [127, 180, 65, 29, 63, 1, 72, 114, 150, 12, 29, 219, 134, 195, 79, 76],
  });
  assert.deepEqual(input, before);
});

test('supports full and short script IDs, qualified decorators and inferred class names', () => {
  const input = fixture();
  input.source = '@cc._decorator.ccclass() class Example { @cc._decorator.property(Node) root; }';
  for (const id of [uuid, uuid.replaceAll('-', ''), '7ftEEdPwFIcpYMHduGw09M']) {
    input.objects[2].__type__ = id;
    assert.equal(scanBindings(ts, input).ownerComponent, 2);
  }
  input.objects[2].__type__ = 'Example';
  assert.throws(() => scanBindings(ts, input), /ownerComponent/);
  assert.throws(() => scanBindings(ts, { ...input, uuid: 'invalid' }), /UUID/);
});

test('requires a valid explicit owner when multiple components use the script', () => {
  const input = fixture();
  input.objects.push({ ...input.objects[2], __type__: uuid, node: ref(9) }, node(8));
  assert.throws(() => scanBindings(ts, input), /ambiguous.*ownerComponent/);
  assert.equal(scanBindings(ts, { ...input, ownerComponent: 8 }).ownerComponent, 8);
  for (const ownerComponent of [1, 4, '2', -1, 99, null]) {
    assert.throws(() => scanBindings(ts, { ...input, ownerComponent }), /ownerComponent/);
  }
});

test('rejects null, dangling, mismatched and asset references', () => {
  for (const invalid of [undefined, null, 4, ref(-1), ref(10), ref('4'), ref(3), ref(5),
    { __uuid__: uuid }, { __uuid__: uuid, __id__: 4 }]) {
    const input = fixture();
    input.objects[2].title = invalid;
    assert.throws(() => scanBindings(ts, input), /Example.title.*cc.Label/);
  }
  const input = fixture();
  input.objects[2].root = ref(4);
  assert.throws(() => scanBindings(ts, input), /Example.root.*cc.Node/);
});

test('validates script and field component backlinks including duplicate links and types', () => {
  for (const mutate of [
    objects => { objects[1]._components = []; },
    objects => { objects[4].node = ref(1); },
    objects => { objects[1]._components.push(ref(4)); },
    objects => { objects[3]._components.push(ref(4)); },
  ]) {
    const input = fixture();
    mutate(input.objects);
    assert.throws(() => scanBindings(ts, input), /backlink/);
  }
  const input = fixture();
  input.objects.push(component('cc.Label', 3));
  input.objects[3]._components.push(ref(8));
  assert.throws(() => scanBindings(ts, input), /ambiguous Label/);
});

test('fails clearly on malformed or ambiguous classes and unsupported field types', () => {
  const input = fixture();
  for (const source of ['class Example {}', '@ccclass("Unknown") class Example {}',
    '@ccclass("Example") class A {} @ccclass("Example") class B {}']) {
    assert.throws(() => scanBindings(ts, { ...input, source }), /exactly one @ccclass/);
  }
  for (const field of ['@property(Node) title: Label;', '@property root;', '@property(Prefab) root;',
    '@property([Node]) root: Node[];', '@property(Node) static root;', '@property(Node) __proto__;',
    '@property({ type: Node, type: Label }) root;', '@property(Node) root; @property(Node) root;',
    '@property({ ...options }) root: Node;', '@property(Node) root: ;', '@renamed(Node) root: Node;']) {
    const source = '@ccclass class Example { ' + field + ' }';
    assert.throws(() => scanBindings(ts, { ...input, source }), /Example:\d+:\d+/, field);
  }
});
