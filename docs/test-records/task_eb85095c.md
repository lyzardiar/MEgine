# task_eb85095c Canvas 脚本布局刷新补齐

## 变更与核查

- 核对 `task_4fc622a8` 归档与 `docs/designs/canvas-script-layout-flush.md`。原始功能提交 `0863a81` 和合入提交 `abcd4a3` 已包含调用方。两棵 Git 树均缺少 `crates/me-ui-bridge/src/canvas_script_layout.rs` 以及 `lib.rs` 的模块注册。`git check-ignore -v` 未找到适用规则。缺口已存在于原始交付提交，历史没有记录该文件如何被漏入暂存区。
- 候选 `8dfb126` 补齐 `crates/me-ui-bridge/src/canvas_script_layout.rs`、`lib.rs` 与 `canvas_input.rs` 的主 Game 视图接线。临时候选复用 `CanvasFrame` 的根筛选、布局求解和坐标输出，使用已提交输入、回调内暂存文本和滚动副本。整个候选成功后才返回回调私有几何。
- `canvas.rs`、`canvas_projection.rs`、`canvas_fit_scroll.rs`、`canvas_font.rs`、`canvas_input_field.rs` 与 `me-render/src/frame_camera.rs`、`me-script/src/localization_api.rs`、`me-ui/src/{text,text_edit}.rs` 支持几何版本比较、控件文字、本地化和滚动输入。原有 SDK 签名与指针拾取入口继续使用。
- `35a94ed` 在 `crates/me-scene/src/format/legacy/v14/particle_v17.rs` 补上 V17 粒子的 `ring_buffer` 默认值。首轮检查因该依赖的 `E0063` 停止。旧数据使用与其他迁移一致的 `Disabled`。
- `37660ec` 在 `crates/me-ui-bridge/src/canvas.rs` 使用已导出的 `CanvasLayoutRects` 类型，并将 `canvas_group.rs` 的继承查询接到只读世界。首轮 CLF 编译报告了原接线的 `E0422` 与 `E0308`。
- CRA 回放使用 `37660ec` 与独立候选 `9617214`。临时源码合并 `canvas.rs` 的正式拾取发布与 `canvas_input.rs` 的主视图登记。合并预检在这两个文件产生冲突，回放副本保留共享登记与正式帧拾取快照。回放副本位于本地证据目录。
- `crates/me-ui-bridge/tests/canvas_script_coordinates.rs` 与 `tests/fixtures/canvas_script_layout_flush.rs` 使用 `despawn_no_free` 和 `spawn_at` 显式复用实体槽位，稳定覆盖相同索引下的旧代际句柄。

## 校验命令与结果

证据目录 `tmp/docs-artifacts/task_eb85095c/`。

| 校验命令 | 结果 | 证据 |
| --- | --- | --- |
| `git cat-file -e <提交>:crates/me-ui-bridge/src/canvas_script_layout.rs` 和 `git show <提交>:crates/me-ui-bridge/src/lib.rs` | 两个历史提交源文件退出 128、注册匹配退出 1。候选两项均退出 0。 | `static.log` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <候选提交的 12 个 Rust 文件>` | 12 个文件语法解析通过，退出 0。 | `static.log` |
| `git diff --check 046953c 8dfb126` | 退出 0。 | `static.log` |
| `node` 用 `new Function('return (' + source + ')')` 解析 CLF 与 CRA JS 夹具 | 2 个夹具通过，退出 0。 | `static.log` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout` 与 `git diff --check 046953c 37660ec` | 最终代码候选 14 个 Rust 文件和 CRA 合并副本的 4 个入口文件均通过语法解析，差异检查退出 0。 | `final-static.log` |
| `cargo check -p me-ui-bridge --message-format=short` | 首轮在 `particle_v17.rs:64` 编译失败，退出 101。补齐迁移默认值后复测通过，退出 0。现有虚拟列表脚本模块有未使用导入警告。 | `cargo-check-first.log`、`cargo-check.log` |
| `cargo test -q -p me-ui-bridge --test canvas_script_coordinates -- --nocapture` | 首轮编译退出 101。完成类型和只读继承接线后，复测编译报告了当前分支粒子类型中不存在的 `prewarm` 字段，退出 101。刷新本地 `me-vfx/src/config.rs` 修改时间后完成编译。前置 CSC 回放在实体复用断言失败，退出 101，CLF 0 项执行。修复夹具后提交复测。 | `clf-first.log`、`clf-cache-mismatch.log`、`clf-slot-reuse.log`、`clf.log` |
| `python -B tmp/docs-artifacts/task_eb85095c/prepare-cra.py` | 临时源码准备完成，退出 0。准备脚本提取工作区源码、清单与编译时嵌入的插值和像素对齐资产。 | `cra-input.log` |
| `cargo test -q --manifest-path tmp/docs-artifacts/task_eb85095c/cra-source/Cargo.toml -p me-ui-bridge --test canvas_raycast_all -- --nocapture` | 首轮缺少示例插件清单，退出 101。第二轮报告插值样例资产缺失及粒子 `prewarm` 字段不匹配，退出 101。补齐资产及刷新粒子类型修改时间后，第三轮在 `me-ui-bridge` 编译时报 CRA 类型和方法缺失，退出 101，CRA 0 项执行。副本源文件已含这些接口，刷新副本 `me-script/src/lib.rs` 和 `canvas_coordinates.rs` 修改时间后提交复测。 | `cra-first.log`、`cra-retry.log`、`cra-cache-mismatch.log`、`cra.log` |

`static.log` SHA-256 `3e0ded70d90e307a05ceeb229e41edb75b3f17f2d8f51f025c394785ae85e0cc`。

`final-static.log` SHA-256 `8915ff589177b844d7cfa1fae0fbf04c0c6faa4d514d12ce718a80d0ba3ccbb5`。

`cargo-check.log` SHA-256 `4c44f07d95b52134965fafe58d7f642d08d4d0853bf595917e71d2ed349f6d37`。

## 待批次验证

- Editor Play、Native Player 的无头主视图回放与实际 Web WASM 回放纳入批次验收。现有 CLF-05 夹具分别验证脚本返回 `reentrant` 与测量阶段无法再次取得守卫。完整的同测量阶段嵌套脚本回放仍需覆盖。
