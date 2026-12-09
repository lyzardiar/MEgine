# 2D 胶囊重叠查询（task_a6f1f431）

## 变更范围

- `crates/me-physics/src/capsule_cast2d.rs` 和 `lib.rs` 公开 `PhysicsWorld2D::overlap_capsule`、`PhysicsCapsuleOverlapHit2D` 和 `ColliderSlot`。重叠查询复用 CapsuleCast2D 的胶囊构造、宽相、轴向和过滤，以零距离逐碰撞体执行窄相。返回顺序为层级序、完整实体 ID、槽位。
- `crates/me-script/src/` 和 `crates/me-scene/src/script_host.rs` 接入 `ctx.overlapCapsule2D` 和 `ME.overlapCapsule2D`。SDK 将结果声明为只读数组。槽位为 `{ kind: "single" }` 或 `{ kind: "chunk", x, y }`。无命中及无效输入返回空数组，热重载回调沿用宿主的快照读取限制。
- `assets/physics-2d-capsule-overlap/` 提供源项目与资产 sidecar。`crates/me-scene/src/capsule_overlap_2d_probe.rs` 采集回执。Editor Play 和 Cooked Player 复用原胶囊回放入口的启动和步进流程。夹具 B 放在 `y=10`，以便在同一场景回放两组查询。探针通过逐槽同步反转 chunk 登记顺序。

## 定向检查

- `Get-Content assets/physics-2d-capsule-overlap/assets/scripts/CapsuleOverlapChecks.js -Raw | node --input-type=module --check` 退出 0。
- `npm run check:asset-meta` 退出 0，检查 153 项，缺失和错误各 0。场景及脚本的 sidecar 随资产提交。
- 暂存 Rust 文件用 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 解析，退出 0。Node 用替代的原生返回值验证生产 JS 包装层的 `ctx` 与 `ME` 参数转发、空数组和深冻结，退出 0。
- `cargo test -q -p me-physics --lib capsule_cast2d:: --message-format=short` 首轮退出 101，测试夹具读取了私有固定步字段，见 `tmp/docs-artifacts/task_a6f1f431/physics-first.log`。改用公开快照后重跑退出 0。14 通过、0 失败、118 筛除，含 3 项 OCP 测试与 11 项既有 CapsuleCast2D 测试。重跑日志 `tmp/docs-artifacts/task_a6f1f431/physics.log` 的 SHA-256 为 `09a511b4bb9af0bfadccb455e17d15e544d67bf1933cab598b69bb4fd9f646d9`。
- `cargo test -q -p me-scene --lib capsule_ --message-format=short -- --nocapture` 首轮退出 101，修正 QuickJS 桥中重复包装的回调实体参数。第二轮退出 101，共享缓存中的 `me-script` 产物缺少查询接口。两轮日志分别为 `tmp/docs-artifacts/task_a6f1f431/scene-first.log` 和 `tmp/docs-artifacts/task_a6f1f431/scene-cache.log`。
- `cargo --config 'profile.dev.package.me-script.debug=1' test -q -p me-scene --lib capsule_ --message-format=short -- --nocapture` 在共享缓存中为 `me-script` 生成单独的编译指纹，退出 0。2 通过、0 失败、429 筛除，包含生产 QuickJS 宿主上的重叠和既有扫掠源场景。`tmp/docs-artifacts/task_a6f1f431/scene.log` 的 SHA-256 为 `138cb929113cc2a3d59e3a6643ed3532121baa83034bc84c97ef4f3ade7c6d89`。

### 原生 OCP 实测

| 用例 | 逐对象结果（按返回顺序） |
| --- | --- |
| OCP-01 | 两次均为 `[R,T,M]`。固定步、碰撞体数量、位姿、接触和触发事件队列无变化。 |
| OCP-02 | 全开 `[R,S,T,M]`，位 31 `[R]`，位 0 实体 `[T,M]`，仅传感器 `[S]`，全开排除 M `[R,S,T]`，零掩码和两类关闭均为 `[]`。只有 S 标为传感器。 |
| OCP-03 | 90°、450°、-270° 和垂直轴等价查询均为 `[U,T,M]`，45° 为 `[D,T,M]`，-45° 为 `[T,M]`。 |
| OCP-04 | 水平及垂直轴分别在 0° 和 33° 查询圆形，四次均为 `[S,T,M]`。 |
| OCP-05 | 正反登记的全开结果均为 `[B/Single,B/Chunk(-1,0),B/Chunk(0,-1),E/Single]`。关闭传感器为 `[B/Single,E/Single]`，全开排除 B 为 `[E/Single]`。仅两个 chunk 标为传感器。 |
| OCP-06 | 同步发布结果为 `[R,T,M]` → `[T,M]` → `[R2,T,M]`。固定步保持 0，R2 的完整实体 ID 与 R 不同。 |
| OCP-07 | 11 个无效输入分别返回 `[]`，恢复后为 `[R2,T,M]`。场景脚本使用原始 A 夹具，恢复预期为 `[R,T,M]`。 |

### QuickJS 场景实测

加载帧和固定步 1、2 分别记录 34、4、4 个样本，回执错误数为 0。OCP-01～06 的逐对象顺序与上表一致。OCP-07 覆盖 13 个无效输入，均返回 `[]`，恢复查询返回 `[R,T,M]`。回执 `tmp/docs-artifacts/task_a6f1f431/capsule-overlap-2d.json` 记录每个用例的对象名、槽位与传感器标志，SHA-256 为 `e47d364efc15111085bb4d31a16413abddf4cf0a40ccf58b883f0d4685db6ec9`。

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
