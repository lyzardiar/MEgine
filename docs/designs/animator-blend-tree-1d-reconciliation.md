# 一维混合树逐步对账

规格是 `docs/designs/animator-blend-tree-1d.md` 的 BT1-04～06。调用：

```text
python scripts/verify-animator-blend-tree-1d.py editor.json player.json --identities scripts/animator-blend-tree-1d-identities.json
```

退出码 0 表示所列检查通过；格式错误或首个差异退出 1。自测：`python scripts/test-verify-animator-blend-tree-1d.py`。身份真值取自资产子提交 `1aa901a`；候选的实际夹具如有变更，必须从资产独立审查并更新真值，禁止从待核对 trace 生成真值。GUID 一律使用小写、带连字符的 UUID；缺轨使用 `C_missing`。事件 `slot` 是片段事件槽而非脚本组件槽；此夹具为 0，参数为 null。

输入是规范化 JSON 对象，键必须恰为 `weights`（F0～F9）、`transition`（F0～F12）、`sample`（独立 p=1，F0）、`missing`（缺轨 F4）、`interrupt`（F9～F10），每个值是按步顺序排列的数组。每行包含 `step` 整数、`state`、`state_time`、`normalized_time`、`parameter_input`（NaN 用字符串 `NaN`）、`parameter_effective`、`children`、`transition`、`channels` 和 `events`。`children` 为有序数组，每项含 `role`（`state`、`source`、`target`）、`index`（A/B/C 对应 0/1/2）、`clip_guid`、`raw_tick`、`local_tick`、`weight` 和布尔 `dominant`。

`transition` 必须包含 `edge`（无边为 null，其他为 `Move->StopClip` 或 `StopClip->Move`）、布尔 `started`、`completed`、`weight`（无过渡 null、硬切 `cut`）、`frozen_source`（非打断时 null）。打断 F9、F10 的冻结源均记录 `x`、`opacity`、`slice`、`frame_guid`。`channels` 的 `sprite`、`canvas` 含 `opacity`、整数 `slice`、`frame_guid`，`canvas` 另含 `x`。事件依派发顺序排列，每项包含 `state`、`clip_guid`、`tick`、`function`、`slot`、`parameter`。同一规范化格式须保留两端其他采证字段，双端递归逐项比较。

每端单独对照规格逐步真值、身份清单、打断冻结源与过渡边界；再比较双端。Loop 状态归一化时间按参考周期回环。连续值绝对误差不大于 1e-5，帧、事件顺序、槽、参数与 GUID 精确相等。缺行、重复步、事件增减及超差失败。`sample` 的 B0 作为新状态进入事件核对。

Editor 的 `--nographics --project . --verify-animator-blend-tree-1d <原始目录>` 输出全矩阵。Player 用 `--nographics --project . --scene <夹具场景> --animator-blend-tree-1d-trace <原始目录>` 逐场景追加到该端的目录。每端各运行一次 `python scripts/normalize-animator-blend-tree-1d.py <原始目录> <规范化.json>`，再向上面的对账命令传入两份规范化文件。规范化检查原始步序并映射案例、通道、树角色和过渡标记，保留逐步附加观测。打断的 `frozen_source` 取自原始 `transition.frozen_channels` 的 Canvas 槽写入，帧身份与连续值均来源于运行时用于混合的冻结缓冲区。

使用同一固定 Release 候选做双端对账。`invalid-tree.json` 和 `legacy.json` 保留为独立的回退与兼容性证据。
