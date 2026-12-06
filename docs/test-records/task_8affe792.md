# task_8affe792 · 2D 表面效应器规格交付

- 变更路径 `docs/designs/physics-2d-surface-effector.md` 和本记录。规范范围为作者配置、固定步接触、单向与过滤优先级、Inspector／Scene、归档及 SFE-01～10 的独立真值。
- 基线核对 `docs/designs/physics-2d.md` §3～6、`docs/designs/physics-2d-one-way-platform.md` §2～4、`crates/me-physics/src/world2d/step.rs`、`crates/me-physics/src/components2d.rs`、`crates/me-scene/src/format.rs` 和 `crates/me-scene/src/format/binary.rs`。设计分支当前二进制魔数为 `MSCENE65`，合入时按实际基线分配下一版本。
- 快速检查通过。`git diff --check` 和 `git diff --cached --check` 退出码均为 `0`。使用 `python -` 对规格执行内联静态检查，退出码 `0`。核对 2 个文档链接、10 个连续用例编号、7 组双端轨迹用例和 8 项数值计算。数值可复核 `1.2*30/60`、`0.6*sqrt(3)/2`、`0.6/2`、`1.2*15/60`、`-3*30/60`、`6*20/60`、`1.2*(1-0.6**2)`、`-1.2*0.6*0.8`。
- 待执行 SFE-01～10。实现后按规格 §4.3 执行两个候选二进制的 `--nographics --verify-surface-effector-2d <out.json> --surface-effector-project <project-dir>`，并运行 `python scripts/verify-surface-effector-2d.py --editor <editor.json> --player <player.json>`。同一候选还需覆盖旧档、保存重开、撤销／重做、Play／Stop 和 Game／Player 无辅助线。本轮为纯文档交付，未启动编译和运行测试，不计入功能批次。
- 实现风险集中在 Rapier 接触槽位的切向符号、休眠接触失效和旧 BIN 的冻结布局。运行证据计划写入 `tmp/docs-artifacts/surface-effector-2d/`，本轮未生成运行产物。
