# Prefab 变体联验夹具

本夹具对应 `docs/designs/prefab-variants.md` §5。 `Prefabs/B.prefab.ron` 保存完整模板，V1 仅覆盖成员 11 的 `ui_image.color`，V2 仅覆盖成员 11 的 `tag`。每个实例把模板 ID 10、11、12 映射到独立的场景 ID。成员 12 的 `ui_slider.target_graphic` 始终指向本实例成员 11。

运行 `python -B scripts/generate-prefab-variants-fixture.py --check` 校验所有入库文件。用 `--stage healthy` 创建含 `meproject.ron` 的新隔离工程。 `--stage` 也接受 `missing`、`foreign-guid`、`self-cycle`、`two-cycle`、`variant-parent`、`illegal-path`、`wrong-version`，每次创建唯一目录并打印路径。所有写盘、删除、Cook 和 Build 都在这些副本运行。

## 回放约定

- `repros/pv-truth.json` 为机器真值。 `checkpoints` 指明各用例前置状态。PV-04 的四个冲突步骤独立执行，Undo 分支从成功写回后注入，Redo 分支先成功 Undo 再注入。注入后以当下文件、场景和历史状态为零变化基线。PV-05、PV-06 均从干净的 PV-04 成功 Redo 状态开始。
- PV-06 是同一活跃项目的重扫序列。先从该项目移走 B 及侧车，保留原件，再从相应隔离副本取异 GUID 的 B 和侧车放回原路径。最后放回原 GUID 侧车和颜色 R 的 B。持续观察原实例 ID、未写回覆盖和保留的物化值。 `variant_status` 和 `diagnostic` 记录规范化分类，回执同时记录实际错误码及原文。
- PV-07 每个坏链使用独立工程。放入旧发布产物或预标记输出后运行 Cook／Build，核对编辑态物化值、失败退出码和输出目录保持。非法路径去掉 GUID 提示，确保真正走路径验证。
- `colors` 和 `color_origin` 都按 `slot_order` 排列， `color_origin: null` 表示失效期以保留物化值核对。 `local_color_overrides` 是当前持有颜色键的完整槽位集合。两档使用相同的六个客户区物理像素中心，要求 DPR 1、输出比例 1。PV-08 还对同尺寸实际 Game／Player RGBA 全帧比较。
