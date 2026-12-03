# 一维混合树逐步对账

规格：`docs/designs/animator-blend-tree-1d.md` 的 BT1-04～06。运行 `python scripts/verify-animator-blend-tree-1d.py <editor.json> <player.json>`；通过退出 0，首个差异或输入格式错误退出 1。自测：`python scripts/test-verify-animator-blend-tree-1d.py`。

当前输入是规范化 JSON 对象，键必须恰为 `weights`（F0～F9）、`transition`（F0～F12）、`sample`（独立 p=1，F0）、`missing`（缺轨 F4）、`interrupt`（F9～F10），每个值按步顺序为数组。每行包含 `step` 整数、`state`、`state_time`、`normalized_time`、`parameter_input`（NaN 用字符串 `NaN`）、`parameter_effective`、`children`、`transition`、`channels` 和 `events`。`children` 为有序数组，每项含 `role`（`state`、`source`、`target`）、`index`（A/B/C 对应 0/1/2）、`clip_guid`、`raw_tick`、`local_tick`、`weight` 和布尔 `dominant`。`transition` 为对象，有外层权重时 `weight` 为数字，硬切为字符串 `cut`。`channels` 中 `sprite`、`canvas` 均含 `x`、`opacity`、整数 `slice` 和 `frame_guid`。事件依派发顺序排列，每项包含 `state`、`clip_guid`、`tick`、`function`、`slot`、`parameter`。同一份规范化格式必须保留两端所有其他采证字段，双端递归逐项比较；连续数值容差 1e-5，其余精确比较。

逐端核对表中的参数、权重、主导、采样时钟、通道、事件名称与标记 tick，以及转移权重；双端还比较 GUID、事件槽和参数等字段。缺行、重复步、事件增减及超差均失败。真实入口及原始字段由上游程序确定，需将两端原始 trace 适配到此格式；本脚本目前不能独立验证 GUID 与事件槽、参数是否为夹具预期，也未核对打断冻结源及转移边界标记的独立真值，不能作为完整 BT1-06 验收结论。
