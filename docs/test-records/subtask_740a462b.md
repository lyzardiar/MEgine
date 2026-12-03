# subtask_740a462b｜RuleTile 变体无头作者输入探针

- 变更路径为 `crates/me-editor/src/headless_canvas.rs`、`headless_canvas/{tilemap_verification,rule_tile,rule_tile_variant}.rs`、`headless_canvas/rule_tile/ui.rs` 和 `headless_canvas/rule_tile_variant/{author,input,observations}.rs`。探针复用 Editor 离屏窗口和 RuleTile 输入驱动，通过指针、键盘、IME、滚轮和 Dock 分隔条操作真实控件。每个用例用隔离夹具副本，回执记录资产索引发布代际、GPU 绑定代际、场景历史和块修订、实际格解析、像素、布局及命中。资产 Undo／Redo 深度按输入后的档案变化与耗尽时的无变化校验。滚轮从窗口事件同用的控制器入口路由。
- RV-02 的断言覆盖基础调序、删除、休眠、通过基础 Inspector 新建并配置 ID 31、恢复 ID 10。基础编辑器为插入和四项后续配置分别记账，探针按现有历史逐笔撤回配置，再各用一次 Undo 验证撤回插入和恢复删除。RV-03 覆盖 Palette 实际变体 GUID、Scene 取格诊断、跨接缝擦除与单次 Undo、旋转输出和同 GUID 改路径。RV-06 覆盖 880×640、200 px、创建、默认／规则槽选择定位清除、Apply／Revert、提供实际边外点、Esc 与 Tab、同值、Play／Pause、换基础、保存重开及侧车 GUID。
- 集成输入来自 `task_42f7efa2` 的夹具 `129379708d0329397afd4580d2ec8d6e9c773e8c`，格诊断来自 `subtask_fe2e5c9d` 的 `beba6fd`，Variant 控件与选择器 ID 对照 `subtask_ea6f3302`。本任务补丁限于无头模块和 CLI 注册。
- 夹具静态校对验证了 A 的规则顺序与 ID 31、V 的默认与规则切片，以及接缝和远块坐标，退出 0。夹具 `truth.json` SHA-256 为 `5641f7c752b1799d04d07ed38a2e2e61b1b996ae2b05d79680bf4aa3d8d53b0c`。四个新增 Rust 模块语法解析和暂存差异检查均退出 0。
- 单包检查 `cargo check -p me-editor --message-format=short` 已进入共享 `target/` 的受管队列。候选提交时尚未取得退出码，日志路径 `tmp/docs-artifacts/tilemap-rule-tile-variant/subtask_740a462b-check.log`。
- 待集成候选使用同一冻结 Editor，从含夹具的检出目录执行 `& '<Editor.exe>' --nographics --verify-rule-tile-variant tmp/docs-artifacts/tilemap-rule-tile-variant`。也可用 `--rule-tile-variant-project <共用夹具目录>`。失败非零，输出复跑命令；各场景的 PNG、隔离副本和逐项证据在唯一运行目录，汇总写入 `editor-authoring.json`。实际像素、命中与双端／视觉结论由对应 QA 候选批次登记。
