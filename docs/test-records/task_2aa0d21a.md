# task_2aa0d21a · 2D 关节 JU-12 归档往返

- 变更路径 `crates/me-editor/src/headless_canvas/physics_joints/archive.rs`。在打开 Main 和 BrokenRef 前分别读取各自 RON 的作者场景名，作为预期归档的名称。
- 验证范围为 `docs/designs/physics-2d-joints-ue.md` §5.2 的 JU-12 Editor 归档路径，覆盖完整 RON、当前 BIN、Editor 重开、原始 `.meta` 字节和有效／缺失关节绑定。
- 待批次验证为同候选 Editor／Player 位姿及像素对账。回归重点是场景名与文件名不一致时仍能验证完整归档。

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/physics-2d-joints/task_2aa0d21a'
New-Item -ItemType Directory -Force -Path $proof | Out-Null
cargo run --locked --message-format=short -p me-editor -- --nographics --verify-physics-2d-joints "$proof/editor" *> "$proof/editor-verify.log"
$LASTEXITCODE
```

命令退出码 `0`，Editor 后台断言通过 12 项、失败 0 项。JU-12 中，Main 与 BrokenRef 保存后分别保留 `Physics 2D Joints Main` 和 `Physics 2D Joints BrokenRef`，两份完整 RON、`MSCENE40` BIN 和 Editor 重开断言均通过，原始 `.meta` 字节一致。冻结 v6 RON、v6／v7／v18 BIN 回读与旧 `physics-2d-mvp` Editor 回归通过。

本地证据位于上述 `$proof`。`editor-verify.log` 记录命令输出，`editor/editor-ju.json` 记录逐项结果，`editor/archives.json` 记录归档回执。

| 报告 | SHA-256 |
| --- | --- |
| `editor/editor-ju.json` | `2bd9c53c003cb30acf52ec751a618d12ab527954eca48fd4d99e50644b5e2c6f` |
| `editor/archives.json` | `2f3834aa9bc8b1b32f811f2551cb737db3ee05bbaa7cc48428c8b4ede86798e8` |
