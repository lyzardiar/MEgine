# task_9eed6486｜静态网格 LODGroup 规格交付记录

- 基线 `d72107a`，新增 `docs/designs/static-mesh-lod-group.md` 及本记录。核对 `docs/designs/frame-debugger.md` §2～4，并查阅 `crates/me-render/src/frame_camera.rs`、`extract.rs` 和 `passes/geometry.rs` 中的投影、静态 Draw 与阴影资格。
- PowerShell 将 Python 断言送入 `python -`，退出码 `0`。核对 LD-01～07 编号、引用、透视／正交阈值序列、Resize 视锥距离、缺失级回退和索引计数。阈值序列的预期三角数为 `120/120/48/48/48/12/12/12/0`，LOD1 索引数 `144` 对应 `48` 三角。
- 提交前执行 `git diff --cached --name-status -- docs` 与 `git diff --cached --check`。本轮是纯规格，实际渲染待同一原生 Release Editor／Player 候选验证 LD-01～07，复跑入口见规格 §5，原始产物路径为 `tmp/docs-artifacts/static-mesh-lod/`。
- 验证风险集中在两个视口的数据隔离、颜色视锥与阴影候选的独立裁决，以及冻结帧的实际索引证据。候选报告须保留逐帧选级及真实 Draw 范围。
