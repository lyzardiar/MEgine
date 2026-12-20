import assert from 'node:assert/strict';
import { test } from 'node:test';
import ts from 'typescript';
import { scanBindings, scanFields } from '../compiler/bindings.mjs';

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

test('defers only named decorated fields and validates every remaining prefab reference', () => {
  const input = fixture();
  input.source = `@ccclass class Example {
    @property({type: StageBufferList}) StageBuffers: StageBufferList = null;
    @property(HeroListComponent) HeroList!: HeroListComponent;
    @property(Prefab) reward: Prefab | null;
    @property(cc.Label) StageTitle: Label;
    @property newSign: Node;
    @property(Node) root: Node;
    @property(Label) title: Label;
  }`;
  input.objects[2].newSign = null;
  input.objects[2].StageTitle = null;
  input.objects[2].reward = { __uuid__: uuid };
  const deferred = Object.freeze({
    StageBuffers: 'StageBufferList', HeroList: 'HeroListComponent', reward: 'Prefab',
    StageTitle: 'Label', newSign: 'Node',
  });
  assert.throws(() => scanBindings(ts, input), /Unsupported property type StageBufferList/);
  assert.deepEqual([...scanFields(ts, input.source, input.className, deferred)], [['root', 'Node'], ['title', 'Label']]);
  assert.deepEqual(scanBindings(ts, { ...input, deferred }).bindings, [
    { name: 'root', type: 'Node', sourceNode: 3 },
    { name: 'title', type: 'Label', sourceNode: 3 },
  ]);
  for (const name of Object.keys(deferred)) {
    const partial = { ...deferred };
    delete partial[name];
    assert.throws(() => scanBindings(ts, { ...input, deferred: partial }), new RegExp(name));
  }
  input.objects[2].title = ref(3);
  assert.throws(() => scanBindings(ts, { ...input, deferred }), /title.*cc.Label/);
});

test('deferred fields must remain unique decorated instance fields of their declared type', () => {
  const deferred = { icon: 'Sprite' };
  const scan = field => scanFields(ts, '@ccclass class Example { ' + field + ' }', 'Example', deferred);
  assert.deepEqual([...scan('@property(Sprite) icon: Sprite;')], []);
  for (const field of ['', 'icon: Sprite;', '@property(Sprite) image: Sprite;',
    '@property(Sprite) icon: Label;', '@property(Label) icon: Label;',
    '@property(Sprite) icon; @property(Sprite) icon;', '@property(Sprite) icon; icon: Label;', '@property icon;',
    '@property(Sprite) static icon;', '@property([Sprite]) icon: Sprite[];',
    '@property(Sprite) @property(Sprite) icon;']) {
    assert.throws(() => scan(field), /icon|@property|property type/, field);
  }
  assert.throws(() => scanFields(ts, '@ccclass class Example { @property(cc.HeroList) icon; }',
    'Example', { icon: 'HeroList' }), /expected HeroList, found cc.HeroList/);
});

test('arrays require explicit deferred bindings, a single type and matching decorators', () => {
  const src = field => '@ccclass class Panel { ' + field + ' @property(Label) title: Label; }';
  const deferred = { icons: 'SpriteFrame[]' };
  const scan = field => [...scanFields(ts, src(field), 'Panel', deferred)];
  const good = '@property({ type: [SpriteFrame] }) icons: cc.SpriteFrame[] = [];';
  assert.deepEqual(scan(good), [['title', 'Label']]);
  assert.deepEqual(scan('@property([cc.SpriteFrame]) icons: Array<SpriteFrame> | null;'), [['title', 'Label']]);
  assert.throws(() => scanFields(ts, src(good), 'Panel'), /Unsupported property type/);
  for (const bad of ['@property(SpriteFrame) icons: SpriteFrame[];', '@property([Label]) icons: SpriteFrame[];',
    '@property([SpriteFrame,Label]) icons;', '@property([]) icons;', '@property([[SpriteFrame]]) icons;',
    '@property([SpriteFrame]) icons: SpriteFrame[][];', '@property([getType()]) icons: SpriteFrame[];']) {
    assert.throws(() => scan(bad), /type/);
  }
});

test('rejects invalid deferred records, names and nonliteral type declarations', () => {
  const input = fixture();
  for (const deferred of [null, false, [], 'root', new Map(), Object.create({ root: 'Node' }),
    { [Symbol('root')]: 'Node' }, { get root() { throw new Error('getter executed'); } },
    { '': 'Node' }, { 'bad-name': 'Node' }, { constructor: 'Node' }, { ['__proto__']: 'Node' },
    { root: '' }, { root: null }, { root: 1 }, { root: ['Node'] }, { root: ' Node' },
    { root: 'Node[][]' }, { root: 'Node()' }, { root: 'cc..Node' }, { root: 'prototype' }]) {
    assert.throws(() => scanBindings(ts, { ...input, deferred }), /deferred/);
  }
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
