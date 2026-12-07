# subtask_010e7553 · Hub 置顶离屏入口与既有焦点断言

变更文件

- `crates/me-hub/src/main.rs` 接入 `--state-dir DIR --verify-hub-pinning-ui DIR`。
- `crates/me-hub/src/headless_pinning.rs` 通过正式布局、命中和输入分发执行 HPIN-06，每档使用独立工程和 Hub 状态。
- `crates/me-hub/src/headless_ui.rs` 复用既有离屏渲染和抓图设施。
- `crates/me-hub/src/headless_polish.rs` 核对 Search 后的 Pinned Only 焦点与 Pin 菜单顺序，保留既有场景和操作。

## 复跑

```powershell
cargo check -p me-hub --message-format=short
cargo run -q -p me-hub -- --state-dir tmp/docs-artifacts/subtask_010e7553/state --verify-hub-pinning-ui tmp/docs-artifacts/subtask_010e7553/output
```

使用包含 Hub 置顶布局、输入和事务实现的集成版本。命令在指定目录下建立唯一 `hpin06-*` 运行目录。输出按四档分开，内含 PNG 和 `trace.ronl`。每条轨迹记录都包含事件类型和对应数据。断言失败时记录失败画面，执行其余档位，最终返回非零。

## 验证范围

四档覆盖 1120×720 @100%、680×560 @100%、640×480 @100%、640×480 @150%（物理 960×720）。检查搜索框与开关焦点、键鼠切换、菜单与主按钮热区、缺失工程、发现工程、长中文名称及路径、窄窗详情和 Add 菜单、名称及路径命中、两类置顶空态与恢复操作、置顶重排及隐藏行的启动保护。

## 实测结果

在本任务工作树里临时合用状态分片 `96c1679` 的运行时代码和布局分片 `subtask_f7897592` 的候选源码执行 Debug 验证。候选文件 SHA-256 清单保存在证据目录。并行分片文件在验证后从本任务工作树移除。

- 首轮 `cargo check -p me-hub --message-format=short` 退出 1。初版布局分片的 `input.rs:19` 和 `input.rs:23` 出现 E0502／E0506。合用布局分片修正后的候选代码执行下述完整编译和验证。
- `cargo run -q -p me-hub -- --state-dir tmp/docs-artifacts/subtask_010e7553/state --verify-hub-pinning-ui tmp/docs-artifacts/subtask_010e7553/output` 退出 0。Debug Hub SHA-256 为 `928a32bc2f7b00ed2ded5fcd96fe4a8b9f476ea673e794f47d1dbfae06e2af97`。
- 使用同一个 Debug Hub 分别省略 `--state-dir` 和输出目录，均返回 `InvalidArgument`、退出 2。磁盘上未创建对应测试目录。
- `git diff --cached --check` 退出 0。

| 窗口与 DPI | 结果 | PNG 数 | `trace.ronl` SHA-256 前 12 位 |
| --- | --- | ---: | --- |
| 1120×720 @100% | 通过 | 8 | `32ee32527320` |
| 680×560 @100% | 通过 | 10 | `843b647e2c34` |
| 640×480 @100% | 通过 | 10 | `2862e1ad7142` |
| 640×480 @150% | 通过 | 10 | `024fdb01c95c` |

主工作区证据目录为 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_010e7553/`。38 张截图与四份轨迹位于 `output/hpin06-23d8b4d7e42f656e2cb166d8a4977aa8/`。同目录的 `hpin06-console.txt`、`invalid-args.txt`、`debug-binary-sha256.txt` 和 `integration-sha256.txt` 分别保留运行输出、参数失败、二进制指纹和候选源码指纹。

## 待批次验证

冻结 Release、原 Hub 完整离屏场景、同候选 HPIN-07 实际 Editor／Player 冷启动和视觉签收由下游批次执行。
