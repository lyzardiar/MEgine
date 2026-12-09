# task_c31cd0ff 2D 相对关节旧档数值归一提示

## 变更与验证范围

- `crates/me-scene/src/format.rs`、`format/binary.rs`、`format/upgrade.rs` 和 `format/relative_joint_2d.rs` 负责读取 RON 或二进制场景，并按场景实体 ID 返回实际归一的字段。
- `crates/me-editor/src/scene_document.rs`、`physics_2d.rs` 和 `physics_2d/relative_form.rs` 将本次加载的字段清单显示在关节状态区。
- `crates/me-editor/src/scene_document/tests.rs` 经场景打开入口回放两次。覆盖旧 RON 的负 Max Force、多字段归一和有效旧档，并在 360 px、200 px Inspector 核对提示、回显、撤销记录和源文件内容。

## 复现

```powershell
New-Item -ItemType Directory -Force tmp/docs-artifacts/task_c31cd0ff | Out-Null
cargo test -q -p me-editor relative_joint_legacy_normalization_replay -- --nocapture 2>&1 |
    Tee-Object -FilePath tmp/docs-artifacts/task_c31cd0ff/replay.log
$LASTEXITCODE
```

日志在 `tmp/docs-artifacts/task_c31cd0ff/replay.log`。回放夹具由测试写入同目录下的 `replay-*`。

## 实际结果与待测

- `git diff --check` 退出码 0。
- 修改的 8 个 Rust 文件经 `rustfmt --edition 2024 --config skip_children=true --emit stdout <修改的 Rust 文件>` 解析，退出码 0。
- 定向回放已提交受管构建队列。候选提交时仍排队，无回放退出码和运行判定，队列状态见 `replay.log`。
- 二进制旧档的独立回放及完整双宽度交互套件留在 QA 批次。定向回放覆盖旧 RON 场景打开与真实 Inspector 树。
