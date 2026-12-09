# 2D 胶囊重叠查询（task_a6f1f431）

## 变更范围

- `crates/me-physics/src/capsule_cast2d.rs` 和 `lib.rs` 公开 `PhysicsWorld2D::overlap_capsule`、`PhysicsCapsuleOverlapHit2D` 和 `ColliderSlot`。重叠查询复用 CapsuleCast2D 的胶囊构造、宽相、轴向和过滤，以零距离逐碰撞体执行窄相。返回顺序为层级序、完整实体 ID、槽位。
- `crates/me-script/src/` 和 `crates/me-scene/src/script_host.rs` 接入 `ctx.overlapCapsule2D` 和 `ME.overlapCapsule2D`。SDK 将结果声明为只读数组。槽位为 `{ kind: "single" }` 或 `{ kind: "chunk", x, y }`。无命中及无效输入返回空数组，热重载回调沿用宿主的快照读取限制。
- `assets/physics-2d-capsule-overlap/` 提供源项目与资产 sidecar。`crates/me-scene/src/capsule_overlap_2d_probe.rs` 采集回执。Editor Play 和 Cooked Player 复用原胶囊回放入口的启动和步进流程。夹具 B 放在 `y=10`，以便在同一场景回放两组查询。探针通过逐槽同步反转 chunk 登记顺序。

## 定向检查

- `Get-Content assets/physics-2d-capsule-overlap/assets/scripts/CapsuleOverlapChecks.js -Raw | node --input-type=module --check` 退出 0。
- `npm run check:asset-meta` 退出 0，检查 153 项，缺失和错误各 0。场景及脚本的 sidecar 随资产提交。
- 暂存 Rust 文件用 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 解析，退出 0。Node 用替代的原生返回值验证生产 JS 包装层的 `ctx` 与 `ME` 参数转发、空数组和深冻结，退出 0。
- `cargo test -q -p me-physics --lib capsule_cast2d:: --message-format=short` 首轮退出 101，测试夹具读取了私有固定步字段，见 `tmp/docs-artifacts/task_a6f1f431/physics-first.log`。修正为读取公开快照，重跑日志为 `tmp/docs-artifacts/task_a6f1f431/physics.log`。
- `cargo test -q -p me-scene --lib capsule_ --message-format=short -- --nocapture` 首轮退出 101，修正 QuickJS 桥中重复包装的回调实体参数。首轮日志为 `tmp/docs-artifacts/task_a6f1f431/scene-first.log`，重跑日志为 `tmp/docs-artifacts/task_a6f1f431/scene.log`。

## 批次验证

使用相同候选的 Editor、Player、CLI。Cooked Player 从正式包读取二进制场景与脚本。确认每条命令退出 0，两端回执 SHA-256 相同。本次保留候选二进制构建、Cook 和双端实跑给集成批次。须验证正式启动流程对探针临时 Tilemap 几何、销毁同步和脚本日志的处理。

```powershell
$source = 'assets/physics-2d-capsule-overlap'
$out = 'tmp/docs-artifacts/task_a6f1f431'
$candidate = 'tmp/shared-release-candidates/<shortSha>'
$cooked = Join-Path $out 'cooked'
& (Join-Path $candidate 'me-editor.exe') --nographics --verify-physics-2d-capsule-overlap (Join-Path $out 'editor') --capsule-overlap-project $source
crew-build -- (Join-Path $candidate 'me-cli.exe') build $source --target windows --out $cooked
& (Join-Path $candidate 'me-player.exe') --nographics --verify-physics-2d-capsule-overlap (Join-Path $out 'player') --capsule-overlap-project $cooked
$editor = Get-FileHash (Join-Path $out 'editor/capsule-overlap-2d.json')
$player = Get-FileHash (Join-Path $out 'player/capsule-overlap-2d.json')
if ($editor.Hash -ne $player.Hash) { throw 'Capsule Overlap 2D replay mismatch' }
$editor.Hash
```
