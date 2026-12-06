# subtask_e8cc1163 | LineRenderer2D 双端无头验证

## 变更与验证范围

- `crates/me-editor/src/headless_line_renderer_2d.rs` 使用 Editor Play 的纯 Game 输出和 Game Frame Debugger。LR-06 的 RON 由独立无头 Editor 进程走场景打开入口。LR-05 调用 `inspector_line_renderer_2d::run_line_renderer_2d_authoring`，折点、事务深度、脏状态和 Scene PNG 沿用作者回放结果。
- `crates/me-player/src/line_renderer_2d_evidence.rs` 使用 Player 离屏 Presentation 和实际二进制场景加载器。两端各自的 `main.rs` 在进入图形事件循环前分发验证命令。
- `crates/me-ui-bridge/src/line_renderer_2d_evidence.rs` 和 `line_renderer_2d_evidence/fixtures.rs` 定义共享 256×256 夹具与探针，记录真实 WorldStream 稳定实体 ID、排序路径和图元数量。LR-06 对比变换前、保存前、重开和二进制加载的完整 RGBA8，消费归档子单的真实 MSCENE61 RON／BIN，记录旧档来源和 BLAKE3。诊断报告逐例写入，失败末尾返回非零。
- `crates/me-player/src/args.rs`、`crates/me-ui-bridge/src/lib.rs`、`crates/me-ui-bridge/Cargo.toml` 和 `Cargo.lock` 登记命令和原生 PNG 依赖。

## 本次定向检查

- `git diff --check` 退出 0。
- 对四个新增 Rust 模块逐一执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，语法解析与模块内容检查退出 0。
- `cargo check -p me-ui-bridge --message-format=short` 退出 1。当前任务分支缺少并行修改的 `me_render::LineRenderer2D`（E0432）与 `EntityRecord.line_renderer_2d`（E0609）。使用主工作区共享 target，未执行全量构建。

## 候选批次复跑

在集成候选的仓库根目录运行，使用该候选冻结的两个可执行文件。

```powershell
cargo check -p me-ui-bridge --message-format=short
cargo test -q -p me-ui-bridge --lib line_renderer_2d_fixture_geometry
me-editor --nographics --verify-line-renderer-2d tmp/docs-artifacts/line-renderer-2d/editor
me-player --nographics --verify-line-renderer-2d tmp/docs-artifacts/line-renderer-2d/player
```

每端读取 `<out>/report.json`。顶层有 `schema_version`、`host`、`status`、`command`、`cases`。按 `id` 和 `state` 配对 `target=Game` 的 LR-01～04 与 LR-06 `before-save`、`reopened`，比较报告指定的 `png` 解码后的完整 RGBA8，读取 `adapter`、`backend`、`size`、`format`、`probes`、`draws` 和 `rgba8_blake3` 定位差异。LR-06 旧档记录 `archive.path`、`archive.binary_version`、`archive.blake3` 和来源提交。LR-05 Scene 图从 Editor `scene_png` 读取，关联点表、选中索引、撤销／重做深度和脏状态。

待批次验证包括共享夹具单测、集成类型检查、双端运行退出码、LR-05 回放与 LR-07 双端逐像素比对。本次未生成双端运行报告。
