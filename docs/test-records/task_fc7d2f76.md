# task_fc7d2f76 · SW-05 离屏探针

本单接续 `74baad2` 的探针源码。340／200 px 均按换装 UE §4～5 覆盖组根和 Shared 成员 Edit／Play／Pause、Independent Rig Edit、折叠态、Stop 后的双向焦点流、导航按钮及 Stop 图标子节点的实际点击。F14 和再次 Play F0 保留组根及成员抓帧。F16 对两个 Inspector 的每行拒绝文案同时检查布局边界和离屏像素。

## 文件

- `crates/me-editor/src/headless_skinning_2d/swap.rs` 记录逐步焦点、点击、实体 ID、F16 行矩形和错误色像素。
- `crates/me-editor/src/scene_ops.rs`、`crates/me-editor/src/inspector_skin2d.rs`、`crates/me-editor/src/inspector_skin2d/swap.rs`、`crates/me-editor/src/workspace.rs` 恢复 Stop 后的焦点并将目标滚入可见范围。
- `crates/me-editor/src/inspector_skin2d/swap_view.rs` 在 Play／Pause 和存在绑定诊断的 Shared 成员显示 Inspect Library。
- `crates/me-editor/src/controls.rs`、`crates/me-editor/src/keyboard.rs`、`crates/me-editor/src/game_input.rs`、`crates/me-editor/src/headless_canvas.rs` 接通工具栏焦点与共用的实时／离屏布局。
- `scripts/verify-sprite-skinning-2d-swap.py` 提供只依赖 Editor 的两档入口。

## 本次定向检查

- `git diff --check` 退出 0。
- `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` 退出 0，7 对资产、3 组网格、6 个探针帧。夹具 SHA-256 为 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。
- 候选 `bbbd0b7` 运行 `cargo build --locked --offline --message-format=short -p me-editor --bin me-editor` 退出 0。二进制 SHA-256 为 `cd5fc316018cf1cc0f9384a589e7dfd85f5dd798c2ed52e417f5861c2b7484bb`。
- 首轮两档均退出 1，正常 Shared Edit 的 Author Part 后出现了额外的 Inspect Library 焦点。中止前每档通过 20 步焦点检查，子节点点击依次选中实体 3、2、4。首轮报告及日志位于主工作区 `tmp/docs-artifacts/task_fc7d2f76/check-1/`，报告 SHA-256 为 `c1ebd8c86d2c0faecd571ce204d4553435e63b6bb0dc75de74e75472ed0054c1`。
- 修复候选 `e4b14a82d23fd2c7204d287a4f5febe2adce305c` 运行 `cargo build -q --locked --offline --message-format=short -p me-editor --bin me-editor` 退出 0。冻结 Debug Editor 位于主工作区 `tmp/docs-artifacts/task_fc7d2f76/debug-editor-2/`，SHA-256 为 `371296330c034d7b9e795e1dd10583cbb6d2bcf0f2ab32a512a94bd0ca3df2e7`。
- 两档命令为 `python -B scripts/verify-sprite-skinning-2d-swap.py --editor-probes-only --binary-dir G:/work/github/MEgine/tmp/docs-artifacts/task_fc7d2f76/debug-editor-2 --commit e4b14a82d23fd2c7204d287a4f5febe2adce305c --output tmp/docs-artifacts/task_fc7d2f76/check-2`。脚本和两个 Editor 进程均退出 0。复跑时为 `--output` 指定新目录。

| Inspector | 焦点步骤 | 子节点点击 | F16 可见拒绝行 | `steps.jsonl` SHA-256 |
| --- | ---: | ---: | --- | --- |
| 340 px | 125 | 4 | 组根 2 行、成员 1 行 | `757f6832ef11e26f3fd848715ecf67237a7797b1cf62fefd976d3802449b2429` |
| 200 px | 125 | 4 | 组根 2 行、成员 2 行 | `66a6d8449ea1770d933cffd7d8071a76f609066b07019761347bdba95f5f7d3d` |

- 两档 Stop 恢复组根时聚焦折叠头，停留在 Sleeve 时聚焦 Author Part，点击工具栏图标子节点后保留 Play／Stop 按钮焦点。已有 tick 7、撤销位置、脏标记和再次 Play F0 的断言均通过。
- F16 每行均在 InspectorBody 和画面内，行内错误色像素数量为 66～642。对两档各自将组根或成员的一行可见性证据在内存中标记为裁切，脚本四次均报 `F16 rejection line clipped`。该负向检查退出 0。
- 按 `check-2/inspect/` 和 `check-2/inspect-narrow/` 保存帧及逐步日志。总报告位于主工作区 `tmp/docs-artifacts/task_fc7d2f76/check-2/report.json`，SHA-256 为 `19e47e2528f3f3b88b7e15e432ce6ac6935ed8fc8a217ad2b9d5a5311ba545b3`。

待批次验证为冻结 Release 候选上的 Editor／Player 验收及视觉复审。离屏探针逐行检查 F16 裁切和渲染，文案的视觉可读性由视觉复审确认。
