# subtask_93c48f8d · 3D 导航链接运行时

依据 `docs/designs/navmesh-link-3d.md` §1–3、§5 和 `docs/designs/navmesh-link-3d-ue.md` §3。使用平台隔离分支和主工作区的共享 `target/`。

## 变更与接口

| 路径 | 变更 |
| --- | --- |
| `crates/me-nav/src/{query,link_route,agent_math,lib}.rs` | 复用投影和贴地走廊。按量化成本、图边数和完整边键序列选择有向路径。保留 256 点内的完整通行段。 |
| `crates/me-scene/src/navigation.rs`、`crates/me-scene/src/navigation/{links,registry,agent,agent_link,link_tests}.rs` | 注册作者组件并缓存投影。脚本固定步前发布快照，执行入口停步、跨段、落地、失效回退与版本恢复。 |
| `crates/me-scene/src/script_host.rs`、`crates/me-script/src/{navigation_api,host_api}.rs`、`crates/me-script/src/host_api/staging.rs` | 从同一发布快照提供原生和 Web 查询。 |
| `crates/me-script/src/host_api.js`、`crates/me-script/src/sdk_behavior.d.ts` | 有通行段时提供只读 `linkSpans`，使用十进制字符串传输 `u64`。 |
| `crates/me-editor/src/nav_actions/viewport.rs` | 补齐现有 `NavPathResult3D` 构造字段。 |

```rust
me_scene::resolve_navmesh_link_3d(&World, Entity, Option<NavMeshLink3D>) -> Option<NavMeshLinkDiagnostic3D>
me_scene::published_navmesh_link_diagnostic_3d(&World, Entity) -> Option<NavMeshLinkDiagnostic3D>
```

## 快速检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `node --check crates/me-script/src/host_api.js` | 通过。 | `0` |
| `rustfmt --edition 2024 --emit stdout` 检查本单导航 Rust 文件 | 语法解析通过。 | `0` |
| `git diff --cached --check` | 暂存差异通过。 | `0` |
| `cargo check -p me-scene --message-format=short` | 复跑通过。首次发现快照读取函数可见性错误（`E0603`），已修复。第二次在共享缓存写入 `tracing-core` 依赖文件时遇到路径缺失（OS 错误 3）。 | `0`（前两次 `1`、`101`） |
| `cargo test -q -p me-scene --lib --message-format=short navigation::link_tests::nl3_ -- --show-output` | 12 项通过，0 项失败，457 项被筛除。首次编译读到旧的 `me-nav` 和 `me-script` 产物，且夹具的变换缺少填充字段。夹具已改用 `LocalTransform::from_trs`。 | `0`（首次 `101`） |

定向范围为 NL3-01 至 NL3-09、NL3-11 的长链点上限，以及脚本完整 ID、旧载荷和固定步发布一致性。NL3-09 实测失效步停在 X=6 m，随后退至 5 m 和 4 m。NL3-11 实测保留 256 点与 127 个完整链接段。

本地产物位于 `tmp/docs-artifacts/subtask_93c48f8d/`。本机复跑命令为 `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/subtask_93c48f8d/run-nl3.ps1`。脚本在同一受管构建时段刷新 `me-nav`、`me-script` 和 `me-scene` 的库源文件时间戳。检测到快检日志中的编译错误后复跑快检，再执行定向测试。

| 日志 | SHA-256 |
| --- | --- |
| `me-scene-check-rerun.log` | `9dda8c02dd712ae441319fe4f7f1565c20804929139e87e1bcd24f5ffcc64534` |
| `nl3-fixed-step-rerun.log` | `59c49a0cef8b1cdb8dc11d01b03ca7accdbb3d6eeee4f527a75098b16a7f9d2a` |

## 批次验证

- 归档子单首次分配 `SceneRecordId`。合入后验证 NL3-10 旧档和 NL3-11 的场景 RON／二进制往返。
- 合入编辑器子单后验证 NL3-U01 至 NL3-U07。Web、桌面和移动运行入口安排在集成批次验证。
