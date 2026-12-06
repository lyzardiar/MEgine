# Canvas 本地化 200 px 缺键卡与整窗抓帧

- `crates/me-editor/src/headless_localization.rs` 将完整工作区检查接入现有本地化离屏门禁。`crates/me-editor/src/headless_localization_workspace.rs` 在独立 fixture 副本内构建 880×640 的生产停靠工作区，用 Editor 输入控制器滚动 Inspector、打开 Scene 语言菜单并点击缺键卡。
- `crates/me-editor/src/localization_ui.rs` 将 L5 修复卡放在 UI Text 内容区，按 6 px 内边距与 24 px 按钮高度分配窄栏空间。

## 定向验证

```powershell
cargo run -q -p me-editor -- --nographics --verify-localization tmp/docs-artifacts/task_ffea3e01/editor-final
```

以下路径以共享仓根为准。报告和三张整窗图均输出到 `tmp/docs-artifacts/task_ffea3e01/editor-final/`。报告 `editor_localization.json` 的 `localization_workspace` 记录 Scene 菜单和两种查表范围的几何、鼠标坐标及操作结果。

首轮命令退出 101。首个错误是编译 `num-traits` 构建脚本时找不到共享缓存中的 `libautocfg-d3a06bb08ba1b489.rlib`，离屏探针尚未执行。共享仓的原始日志为 `tmp/docs-artifacts/task_ffea3e01/editor-run.log`，SHA-256 `6cfa117ff418f5bc920a65f9b67e5cbf6dc598a3b1f7d7416887ef91fc8db9d5`。

前两轮使用同一命令，输出子目录为 `editor`。重试编译成功，无头进程退出 1。Scene 菜单、两种查表范围和修复入口实际点击均通过，两个缺键卡的按钮实测均为 176×23 px，未达到 172×24 px 的布局门禁。失败报告 `tmp/docs-artifacts/task_ffea3e01/editor/editor_localization.json` 的 SHA-256 为 `f5d811f1ae1190b8de5c60e4b1b7edfbfa95897ccd4d057473850902dd2f284b`。重试日志为 `tmp/docs-artifacts/task_ffea3e01/editor-retry.log`。

最终命令退出 **0**，`failures=[]`。报告 SHA-256 为 `9587318376b9408b68e698a9d7a5677f153efff9e781f6c6238314005dcef9f8`，`tmp/docs-artifacts/task_ffea3e01/editor-final.log` 的 SHA-256 为 `8e8fddb15ccec5548bde63aa8f2ac274d0aa483452d3360cf501d6e6c2edec8b`。

- **UE-LC-03／06 缺键卡**。200 px Inspector 中，项目顺序为 `UiQuest → Controls`，指定表只查 `Controls`。两张卡完整可见，横向溢出均为 0 px，交互节点重叠均为 0。每张卡 3 个按钮均为 172×24 px，左右留白均为 6 px。生产鼠标输入可分别打开目标表、打开拾取器并重绑已有词条、创建缺失词条并立即消除缺键。两次重绑各用一次撤销恢复 L5。
- **UE-LC-06 Scene 展开菜单**。生产鼠标输入打开 228×176 px 菜单，6 行共 12 个展示子节点均冒泡命中，2 条分隔线均为 1 px 直角线。点击语言行将预览切换到 `fr-FR`。

| 880×640 整窗抓帧 | SHA-256 |
| --- | --- |
| `editor_scene_locale_menu.png` | `fcd3104b81eaf394384e6c5741f5c545eebff65b1f16e49f9b00d9b7d69ea00f` |
| `editor_missing_project_order.png` | `c0de28639dbcbf27a5872b4f7fca6fe819503a88655f363dabea98b6887700a2` |
| `editor_missing_specified_table.png` | `994b2739a3122ecd41170ba278c66b27505aa003e4c9d67ec3fc662048a6e801` |

`git diff --cached --check` 退出 0。暂存区的 `docs/` 仅新增本任务测试记录。

## 待批次验证

正式 Release 复验复用 `task_8991cd35` 冻结的共享 Editor 候选，用同一 `--nographics --verify-localization` 参数生成报告与三张整窗图，再交 `task_95567b32` 做视觉复审。
