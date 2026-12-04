# subtask_b4ef79cc · Prefab 单层嵌套无头回放

- 入口位于 `crates/me-editor/src/headless_prefab_overrides.rs`，实现位于同名目录的 `nested.rs`、`nested/replay.rs` 和 `nested/faults.rs`。`editor.rs` 的已有 Inspector 揭示逻辑兼容键盘焦点产生的滚动位置。
- 从 `assets/prefab-nested-instances/` 读取四位置真值和 GUID，每个用例单独复制项目。通过生产输入路径回放保存、重开、还原、历史、确认和重扫。用稳定记录与实际 Game 帧同时检查映射、引用、覆盖键和颜色。
- JSON 记录命中控件、键盘前后焦点、两级覆盖键、诊断和文件 BLAKE3 指纹。离屏画面使用生产合成器输出，包含 360 px 和 200 px Inspector。只在 PN-03 写入、保存重开和两尺寸采样通过后发布 `healthy_project` 和 `healthy_scene`。
- PN-04 独立注入八种故障，检查循环顺序、位置、作者文件不写盘、场景物化内容与同 GUID 恢复。缺源用例恢复到合法新路径。

## 复跑

从仓库根目录执行，替换输出目录使其为全新或空目录。

```powershell
python -B scripts/generate-prefab-nested-fixture.py --check
cargo check -p me-editor --message-format=short
cargo run -q -p me-editor -- --nographics --verify-prefab-nested tmp/docs-artifacts/subtask_b4ef79cc/debug-pn --fixture assets/prefab-nested-instances
```

冻结的同候选 Editor 以相同参数运行。报告和 PNG 在输出目录，`prefab-nested-report.json` 的 `cases` 按用例记录结果，任何用例失败均退出 1。

## 本次快检

- 夹具生成器 `--check` 退出 0，四份资产及侧车、初态 G/R/Y/R、采样坐标、成员 ID、覆盖和引用均通过。
- 三个新增 Rust 文件通过 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` 语法解析，退出 0。首次包检查发现给帧文件名传入 `String`，已改为传入借用。定向复检和 Debug 回放已进入受管队列。
- 正式候选验证依赖 `task_160bd589` 的父工作区和场景 Inspector。双端 Cook／Player 和既有普通 Prefab／变体回归由 `task_7592b0ce` 在同一冻结候选验证。
