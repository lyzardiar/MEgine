# subtask_54b719e7 · RawImage 作者回放与 RI-07 事务

## 范围

- 实现路径 `crates/me-editor/src/headless_canvas/raw_image.rs`。
- 规格 `docs/designs/canvas-raw-image-round3.md` §3、RI-07。冻结候选记录 `git show 85110f4:docs/test-records/subtask_955272f2.md`。
- 输入沿用共享 `task_629eedce/fixture/source` 的 `assets/scenes/full.mscene.ron` 和 Prefab 夹具。回放将 Prefab 源、场景、纹理与对应侧车复制到输出目录，在副本场景和初始源中将路径形式的纹理引用补全为 GUID 与路径对。

## 复现与定向验证

在任务工作树执行。入口通过 `CARGO_TARGET_DIR` 复用受管共享 Debug 缓存。

```powershell
$root = 'G:/work/github/MEgine/tmp'
$fixture = "$root/docs-artifacts/task_629eedce/fixture/source"
$out = "$root/docs-artifacts/subtask_54b719e7"
& "$root/shared-release-candidates/dd83e6e/me-editor.exe" --nographics --verify-canvas-raw-image-authoring $fixture 'assets/scenes/full.mscene.ron' "$out/frozen"
cargo build -p me-editor --bin me-editor --message-format=short
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-canvas-raw-image-authoring $fixture 'assets/scenes/full.mscene.ron' "$out/authoring"
& $editor --nographics --verify-canvas-raw-image-authoring $fixture 'assets/scenes/full.mscene.ron' "$out/layout" --layout-only
```

- 冻结候选 `dd83e6e75e0274277c3a730a3c8a313e1b3085e7` 退出 `101`，定位 `RawUvX` 时报告节点缺失。可编辑节点实际为 `CanvasEdit_RawUvX`。日志 `frozen/run.log`，SHA-256 `3c7b3ca653ef4965f71ab71483af0b5629b54c14074a654a641b01de720ff343`。
- 首次 Debug 构建退出 `0`，回放退出 `-1073741571`。初始化后触发 Windows 主线程栈溢出，见 `debug/run.log`。本任务沿用现有离屏入口的 8 MiB 工作线程配置。
- 最终 Debug 构建、完整无头回放、`--layout-only` 均退出 `0`。完整回放报告 `authoring/authoring.json`，SHA-256 `fc9a47351797bc546e675659ddd2cc11eed6984dc5f1ca03264c92ec604eca6b`。独立布局报告 `layout/authoring.json`，SHA-256 `e6c7647b4991eb76b675821787c2e81373fc4fb2a441f1fc937f4ae90285fb4e`。两次报告在 360 px 与 200 px 各记录 10 个完整可见且中心点命中的控件。
- 创建、绑定、清除、UV、Tint 均通过提交、Undo、Redo 的逐值比较和历史栈深度断言。无效 UV、取消 UV 和 Tint、无变化 UV 与重复绑定、Sprite 错误类型拖放均通过零历史检查。定位、选择器过滤和 UV Tab／Shift+Tab 通过。
- 文本和二进制均通过编辑器重开，核对两个 RawImage 的纹理 GUID 与路径、UV、Tint 和 Raycast Target。Play 中改动四组值，Stop 后两个作者组件及历史均恢复。
- 修改副本 Prefab 源后重开，未覆盖实例取得全部新值。覆盖实例取得新 Tint 和 Raycast Target，保留纹理和 UV 覆盖。还原 UV 后仅移除 UV 覆盖键。Unpack 后保存重开，实例无 Prefab 链接，保留覆盖纹理 `assets/override.png` 的 GUID 与路径、新 UV `[0.125, 0.25, 0.75, 0.5]`、Tint `[0.5, 0.25, 0.75, 0.625]` 和关闭的 Raycast Target。共享夹具的两个输入场景与 Prefab 源的 SHA-256 在回放前后一致。
- `git diff --check` 与 `rustfmt --edition 2024 --emit stdout crates/me-editor/src/headless_canvas/raw_image.rs` 语法解析均退出 `0`。

## 待批次验证

- 由 QA 在集成候选上复跑 RI-07，并按批次安排其他 RawImage 用例。本任务验证范围为 RI-07 作者链。
- 运行证据保存在共享 `tmp/docs-artifacts/subtask_54b719e7/`。
