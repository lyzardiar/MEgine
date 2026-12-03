# subtask_34f68d4f · Rigidbody 2D Interpolation Inspector

## 变更与复跑

- `crates/me-editor/src/physics_2d.rs`、`crates/me-editor/src/physics_2d/` 接入 `P2Interpolation`，在 Body Type 后显示保存的 `None` 或 `Interpolate`。与现有 Physics Inspector 共用枚举、Tab 顺序和场景事务。
- `crates/me-editor/src/headless_rigidbody_2d_interpolation/author.rs` 提供 `pub(super) fn run(output: &Path) -> Result<(), String>`，接口与双端入口 `28953c8` 的 `mod author;` 和 `author::run(&output)` 对齐。
- 200 px 回放从缺字段 RON 开始。覆盖键盘打开和确认、Esc、重选同值、Undo／Redo、Fixed 锁定又切回移动类型、保存重开、Play／Pause／Step 只读以及 Stop 恢复场景、脏标记、Undo／Redo 栈和原选中项。

```powershell
$env:ME_RI08_OUTPUT = Join-Path (Get-Location) 'tmp/docs-artifacts/rigidbody-2d-interpolation/subtask_34f68d4f/production'
cargo test -p me-editor --bin me-editor -q rigidbody_2d_interpolation_author_offscreen -- --ignored --nocapture
```

报告 `ri-08-authoring.json`、离屏 PNG、生成场景和终端日志写入对应的 `tmp/docs-artifacts/rigidbody-2d-interpolation/` 子目录。正式字段复跑使用任务子目录下的 `production/`。

## 快检与待批次验证

- `rustfmt --edition 2024 --emit stdout` 解析新增的 Inspector 与回放模块成功，退出码 `0`。`git diff --check` 成功，退出码 `0`。
- 首轮定向命令退出码 `101`，共享缓存中的刚体包缺少插值类型和字段，编译报 `E0432`／`E0609`。原始结果为 `ri-08-test.log`，SHA-256 `24DB64D16B318F777A02467CF8A7A818923254FAFB83D8AEFD45E8428BB31B3D`。
- 临时字段契约的定向回放退出码 `0`，1 通过、0 失败，产出 7 张离屏 PNG。`ri-08-authoring.json` BLAKE3 为 `4b3b177e42f30c22ef0386b9ce63efeac7519845fd02342b1fa43dc26f437a75`。本地临时 feature 及字段声明已移除。
- 本分支快进到归档前置 `47d43d6`，使用正式的 `RigidBody2D.interpolation: RigidBodyInterpolation2D`。冻结二进制的归档单测见同提交前置回执，完整 Cook/Player 和同提交 Release 批次由 `task_f5178fa2` 验证。
- 正式字段复跑退出码 `0`，1 通过、0 失败，298 项按筛选条件跳过。实测 Inspector 为 `200 px`，值域 `184×24 px`。Stop 恢复模式 `None`、编辑态局部与世界姿态、脏标记、Undo／Redo 各 1 条和稳定选中 ID `101`，恢复后 Redo 仍可用。`production/` 生成 7 张离屏 PNG，`ri-08-authoring.json` BLAKE3 为 `7ef5738dae8b5e0a21bdc9a0a8e4012e8a2de8ade59305c00f8fb9ab13ba4f17`，`ri-08-test.log` SHA-256 为 `8E1631AA7FD383414CF56DE3262E52B3AFC63547B9AA1EE45B5B7E378A5C3AFB`。
