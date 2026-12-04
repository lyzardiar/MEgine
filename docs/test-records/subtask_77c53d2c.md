# subtask_77c53d2c：冻结候选第 0 帧查询回归

- 候选：`daf9c338700694b626db5b06ee9b15d9646316a5`，Release x86_64-pc-windows-msvc，未重新构建。candidate.json SHA-256：`b2e0b3af49cfee23f91b6d4b7086fdce6e8f6c630589dbb1a50601970f17c623`；Editor `813544be632ca1e13ce611e09d943f54d9a23b6f56fd29bce88a2eaebdc27a51`，Player `d2463fa690c9a343f45afd147949e1575697fb0fbb3006097941441e44b749a2`，两者及清单中五个夹具 SHA-256 均匹配。清单本身只计算指纹，未提供外部预期指纹。
- 命令：`G:/work/github/MEgine/tmp/shared-release-candidates/daf9c33/me-editor.exe --nographics --verify-physics-2d G:/work/github/MEgine/tmp/docs-artifacts/task_2736f17b/daf9c33/raycast/output`；实际退出码 0，日志末尾 `Physics 2D Editor verification passed`。
- 第 0 帧通过：`raycast_all` 默认过滤结果按顺序为箱体 1.0、地板 7.5，无传感器；排除箱体并启用传感器后单次查询命中传感器 3.25；箱体内部实心模式 toi 0、法线向上，空心模式 toi 0.5。依据冻结提交 `crates/me-editor/src/headless_canvas/physics/runtime.rs:143` 的断言及运行日志。
- 覆盖缺口：同一 `verify_queries` 未断言默认过滤器 `raycast` 最近命中、Layer 2 掩码跳过箱体，也未调用 `intersect_point`；因此这些指定回归未实测，不能由入口退出 0 推断通过。复现即上述命令并检查该函数；建议补齐断言后重新冻结候选并重测。碰撞过滤日志的 Layer 31 检查不能代替查询掩码验证。
- 其余入口日志报告创建、Inspector、碰撞过滤、重力、编辑器 Play、36/90 步仿真、退出/恢复及窄窗口检查通过；本任务未逐项审计其他组是否完整覆盖 §8.3。
- 原始证据：`G:/work/github/MEgine/tmp/docs-artifacts/task_2736f17b/daf9c33/raycast/` 的 `hash-check.json`、`exit-code.txt`、`editor-verify.log` 和 `output/`；日志 SHA-256 `677c828bdacc098c7ce42fec48f226b1ecce42b9b75414d50cb5a5e0435d2170`。字体警告不影响退出码。
