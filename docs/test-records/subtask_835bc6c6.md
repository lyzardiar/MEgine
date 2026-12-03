# Canvas Image Alpha 的 Inspector 与作者事务

任务 `subtask_835bc6c6`，覆盖 [Canvas Image 按源纹理 Alpha 命中 §1、AH-07](../designs/canvas-image-alpha-hit.md)。

## 实现与验证范围

- `crates/me-editor/src/inspector_image_fill/alpha.rs` 在 Raycast Target 下布置 Hit Shape、Alpha Threshold、锁定原因和缺图提示。窄栏使用现有 Canvas 属性分行，运行时源诊断复用 Canvas 发布的 Alpha 快照。
- `crates/me-editor/src/inspector_2d.rs`、`crates/me-editor/src/inspector_image_fill.rs` 和 `crates/me-editor/src/workspace.rs` 接入 Image 区块的诊断、字段顺序和 Tab 注册。锁定值继续显示，停用的控件退出 Tab 顺序。
- `crates/me-editor/src/inspector_image_fill_actions/alpha.rs` 和 `input.rs` 复用 Image 菜单与数字草稿。进入 Sprite Alpha 时初始化 `0.05`，Rectangle 写入 `None`。Enter 提交有限闭区间 `0..=1` 内的变化，负零标准化，Esc 和 Alpha 阈值失焦取消草稿。关闭 Raycast Target、切到 Filled 或进入 Play 时保留原值并锁定作者入口。
- `crates/me-editor/src/inspector_prefab_fields.rs` 把两个控件绑定到 `ui_image.alpha_hit_threshold` 同一覆盖键。`crates/me-editor/src/inspector_prefab.rs` 将该覆盖的恢复按钮排在阈值后，Prefab 的 Tab／Shift+Tab 可在两个控件间移动。撤销、重做及恢复覆盖通过既有 Prefab 作者事务。
- `crates/me-editor/src/headless_canvas.rs` 和 `crates/me-editor/src/headless_canvas/image_alpha_hit_authoring.rs` 提供 AH-07 原生无头入口，覆盖 200 px 停靠宽度、鼠标命中、Tab 和键盘确认、拒绝输入及锁定、缺图恢复、Prefab 恢复、Undo／Redo 与保存重开。

## 复现命令

```powershell
cargo test -q -p me-editor --bin me-editor -- headless_canvas::image_alpha_hit_authoring::actual_input --exact --ignored --nocapture
me-editor --nographics --verify-canvas-image-alpha-hit-authoring tmp/docs-artifacts/subtask_835bc6c6
```

报告写入 `tmp/docs-artifacts/subtask_835bc6c6/editor-authoring-report.json`。整合候选可调用 `verify_canvas_image_alpha_hit_authoring` 并继续验证 Cook 与 Editor Game／Player 的 AH-01～06。截图视觉走查由下游冻结候选执行。

## 本次检查

- 对暂存区的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` 语法解析，退出码 0。`git diff --cached --check` 退出码 0。
- `npm run check:arch` 退出码 0，检查 25 个 crate。记录见 `tmp/docs-artifacts/subtask_835bc6c6/check-arch.log`。
- 首轮定向 Cargo 测试退出码 101，`me-ui-bridge` 编译时引用了缺少 `UiImage.alpha_hit_threshold`、`SpriteSourceAlphaError` 和 `CpuMaskSampler::observe_sliced_quad` 的共享依赖元数据。当前检出源码具备这些接口。通过 `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/subtask_835bc6c6/verify-managed.ps1` 在同一个受管作业内刷新 `me-scene`、`me-render`、`me-ui` 和 `me-ui-bridge` 的 `src/lib.rs` 时间戳，再复跑单包命令。复跑日志为 `tmp/docs-artifacts/subtask_835bc6c6/cargo-test.log`。
- 缓存刷新后的首轮复跑进入 `me-editor` 编译，退出码 101。`crates/me-editor/src/inspector_image_fill/tests.rs` 的既有 Image Fill 布局探针仍使用原构建函数签名，现已补齐参数。定向重跑日志为 `tmp/docs-artifacts/subtask_835bc6c6/cargo-test-retry.log`。
- 定向重跑退出码 101。`crates/me-scene/src/format/legacy/v11.rs` 在编译时读到了包含 `execution_priority` 的 `me-script::ScriptSlot`，本候选的 `crates/me-script/src/model.rs` 使用该字段加入前的结构。已在同一受管脚本中加入 `me-script` 入口时间戳刷新，重跑日志为 `tmp/docs-artifacts/subtask_835bc6c6/cargo-test-dependencies.log`。
- 刷新上述依赖后，AH-07 首次进入原生无头回放。实测 Inspector 宽 200 px，Hit Shape 和 Alpha Threshold 输入各宽 184 px。鼠标命中两个菜单项、Esc 退出、键盘选择 Sprite Alpha、初值 `0.05` 与同模式零事务均通过。Prefab 对象的 Tab 随后停在 Hit Shape，回放退出 101。原报告 `editor-authoring-tab-failure.json` 的 BLAKE3 为 `1b52e93a2b87385bde42307b5ed577aa2cd89b1ea1e38108d08731c46faa4cd2`。焦点修正后定向复跑，日志为 `cargo-test-prefab-focus.log`，位于同一验证目录。
- 复用这一轮的 Debug `me_editor-6d3ac05512ad61ad.exe` 执行 `inspector_image_fill::tests:: --test-threads=1`，退出码 0，既有 Image Fill 回归 7 通过、0 失败。日志为 `tmp/docs-artifacts/subtask_835bc6c6/image-fill-regression.log`。
