# Prefab 变体的 RON 与接入接口

对应 `subtask_8721b6d7`，继承与写回规则见主工作区的 `docs/designs/prefab-variants.md`。文件仍使用 `.prefab.ron` 和 `Prefab` 侧车。以下示例指向现有 `BannerUnit` 基础资产。复制为新夹具时，变体须使用自己的侧车 GUID。

```ron
(
    schema_version: 33,
    name: "Green Banner",
    base: (
        guid: Some(((99, 127, 175, 81, 5, 21, 88, 151, 141, 122, 183, 185, 108, 102, 20, 163))),
        path: "assets/prefab-instance-overrides/Prefabs/BannerUnit.prefab.ron",
    ),
    patches: [
        (source_entity_id: 11, fields: [
            (key: "sprite.color", op: Set((0.0, 1.0, 0.0, 1.0))),
            (key: "tag", op: Set("VariantGraphic")),
        ]),
        (source_entity_id: 14, fields: [
            (key: "ui_navigation.select_on_up", op: Set(Entity(11))),
        ]),
    ],
)
```

- `source_entity_id` 和 `Entity(11)` 使用基础成员 ID。组件键可写 `(key: "ui_navigation", op: Remove)`，同成员同层移除后其字段键须一并清除。`patches: []` 表示全继承。`Set` 内是该字段的原生 RON 值，组件新增的 `Set` 内是完整组件载荷。
- 夹具可用 `me_scene::prefab_variant::PrefabVariantDocument::from_ron`、`to_ron` 和 `materialize` 校验。`to_ron` 按成员 ID、字段键升序输出。构造补丁时，`PrefabVariantOp::set(&PrefabFieldValue)` 嵌入类型值，`set_patch(id, &key, None)` 清除已有键。`PrefabVariantOp::Remove` 表示显式删除对应组件或支持删除的动态字段。
- UI 经 `PrefabSourceRegistry::register(&source)` 获取 `RegisteredPrefabSource`。`template` 是直接模板，`variant` 提供已解析的 `source`、`base`、`base_template`，以及按成员分组的 `effective_keys`、`dormant_keys` 和 `orphan_keys`。已存在的同值覆盖属于 `effective_keys`，完整组件键覆盖该组件载荷。`variant_issue` 包含变体、请求的基础和结构化失败原因。实例化入口应先注册用户选择的源并检查 `template`，再用直接源引用和模板发起原有实例事务。
- 事务从最新 Registry 取原始 `document`、`source_revision` 和 `base_revision`。两份 revision 都包含资产及侧车的精确字节。场景值先逆投影回基础成员 ID，再用 `read_prefab_field` 与 `base_template` 的受控值比较。显式写回基础同值或执行变体 Revert 时清除目标键。确认前用 `materialize` 校验和预览新文档。`RegisteredPrefabVariant::replace_for_apply(project, bytes)` 在现有锁内复检直接源、基础身份和基础字节，再原子替换变体内容。Undo／Redo 可将自身预期前态分别与当前 `source_revision`、`base_revision` 对照后走同一入口。
- CLI 在作者 RON 场景加载后、发布依赖采集前调用 `me_scene::materialize_scene_variants(&mut scene, &mut registry)`。成功返回 `PrefabReconcileReport`。失败返回带源身份的 `PrefabVariantMaterializationError`，场景记录保持原值。同一 Registry 重扫后用于下一轮对账。直接输入已有 BIN 使用原冻结流程。
- 场景链接保存直接源 GUID 和路径。全新扫描中，如果直接源文件已消失且无历史缓存，仅凭场景链接只能得到通用的源缺失状态。可读取的变体、已识别的变体和基础源缺失均使用变体诊断。
