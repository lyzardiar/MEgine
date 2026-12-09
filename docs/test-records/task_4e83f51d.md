# task_4e83f51d · CPU 2D 粒子环形缓冲 Inspector UE

## 交付与验证范围

- 规格 `docs/designs/particle-ring-buffer-2d-ue.md`。包含 Main 排布、三态显隐、键盘、成组输入、事务、Scene 预览和全局 Play／Stop，验收为 PRB-UE-01～09。
- 对照 `docs/designs/particle-ring-buffer-2d.md` §1～5（`640abc7d0b7062cbe3a6594debc6a333ccad3324`）、`docs/designs/particles-2d-ue.md` 及现有 `crates/me-editor/src/inspector_particle_2d_ui.rs`、`crates/me-editor/src/particle_preview_ui.rs`。

## 本次检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python tmp/docs-artifacts/task_4e83f51d/check-spec.py` | 9 个连续用例编号、相对链接及锚点、Markdown 表格列数和指定覆盖项通过。独立复算 PRB-01～03 的 F7 和循环 F5／F6 的粒子 ID、年龄和替换数通过。 | `0` |
| `git diff --cached --check` | 暂存文本无空白错误。 | `0` |
| `git diff --cached --name-status -- docs` | 暂存区仅新增本任务 UE 规格与本记录。 | `0` |

本地检查脚本及日志位于 `tmp/docs-artifacts/task_4e83f51d/`。

## 待批次验证

本次为文档交付，PRB-UE-01～09 的仿真输入、运行与离屏抓帧尚未执行。待环形缓冲 Inspector 接入后，使用共享 QA 的同提交 Release Editor 候选、明确图形后端及产物 SHA-256 逐项验收。重点检查 200 px 菜单与错误提示的命中、合法区间成组提交与失焦语义、全局 Stop 对独立预览的恢复。原始证据写入同一任务产物目录。
