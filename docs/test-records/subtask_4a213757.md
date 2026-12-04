# subtask_4a213757 — SS-04 Inspector 回放预检

- 审查版本：`3922e447b4d3c6dd4b061431fa9501d6ed0f0e2b`；验收规格 `docs/designs/canvas-standard-controls.md` §7.3–7.4。新增只读预检 `scripts/ss04_preflight.py`；未修改业务代码或资产。
- 命令：`python scripts/ss04_preflight.py`；实际退出码 **1**。预期为基线提交 168320e 已合入、场景版本及魔数均为 54、Inspector 入口已纳入 Git、源图集与纹理存在。实际：前四项 FAIL，图集与纹理 PASS；当前版本为 schema 53 / MSCENE53。
- 额外核查：`git -C ../task_2db4d08c status --short` 显示 Inspector 入口 `crates/me-editor/src/inspector_canvas_sprite_swap.rs` 和相关文件仍为前置工作树中的未提交改动；该工作树 HEAD 为 `35a0493`，包含 168320e，但尚不是已提交的 Inspector 候选。不可将其当作稳定候选或复制未完成的业务改动。
- **未执行／未通过验收**：独立无头回放和断言尚未实现；有效／无效目标、Button 五态、Toggle 十态及回退、选／换／清事务与 Undo/Redo、模式及 RON/BIN 往返、未启用引用保留、预览不入场景／不触发回调／不增加事务均无运行证据。也未产生临时项目副本、候选二进制或运行报告。风险：当前预检只检查前置条件，不验证任何 Inspector 行为或持久化正确性。
- 交付后续：请先合入 168320e 及 task_2db4d08c 的完整已提交 Inspector 入口，再在集成版本上补写 `ss04` 无头回放、隔离项目副本和逐项断言，执行并登记命令、实际结果、退出码及报告路径，供 task_6f6a3e21 消费。当前无原始运行产物路径。
